//! SEPL tree-walking interpreter.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{ClassDef, Expr, Stmt, TaskDef};

pub use value::{SeplError, SeplModule, SeplObject, Value};
use value::{add, num};

#[cfg(feature = "bridge")]
pub mod bridge;
pub mod bytecode;
pub mod serialize;
pub mod errors;
pub mod gui_host;
pub mod stdlib;
pub mod value;

pub type Vars = HashMap<String, Value>;
pub type PResult<T> = std::result::Result<T, SeplError>;

pub struct Interpreter {
    pub globals: Rc<RefCell<Vars>>,
    pub tasks: RefCell<HashMap<String, Rc<TaskDef>>>,
    pub classes: RefCell<HashMap<String, Rc<ClassDef>>>,
    pub constants: RefCell<HashMap<String, Value>>,
    pub sepl_modules: RefCell<HashMap<String, Rc<SeplModule>>>,
    pub databases: RefCell<HashMap<String, DbHandle>>,
    pub current_db: RefCell<Option<String>>,
    pub source_lines: RefCell<Vec<String>>,
    pub task_stack: RefCell<Vec<(String, usize)>>,
    pub return_slot: RefCell<Option<Value>>,
    pub scope_depth: std::cell::Cell<usize>,
    pub stdout_fn: Box<dyn Fn(&str)>,
    pub stdin_fn: Box<dyn Fn() -> String>,
    pub source_path: RefCell<Option<String>>,
    /// Stable identity for GUI backends to bind event handlers to the
    /// interpreter that registered them.
    pub id: std::cell::Cell<usize>,
    #[cfg(feature = "bridge")]
    pub bridge: Option<Rc<bridge::Bridge>>,
}

#[derive(Clone)]
pub struct DbHandle {
    pub name: String,
    pub path: String,
    pub conn: Rc<RefCell<rusqlite::Connection>>,
}

const SKIP: &str = "__skip__";
const STOP: &str = "__stop__";
const RET: &str = "__return__";

fn rt(message: impl Into<String>, line: usize) -> SeplError {
    SeplError::runtime(message, line)
}

fn loop_signal(code: &str) -> SeplError {
    SeplError { code: code.into(), message: String::new(), line: 0, col: 0,
        correction: None, instruction: None, call_stack: Vec::new() }
}

fn db_err(e: rusqlite::Error, line: usize) -> SeplError {
    rt(format!("Database error: {}", e), line)
}

fn sql_col_type(ty: &str) -> &'static str {
    match ty {
        "text" => "TEXT",
        "integer" | "int" => "INTEGER",
        "decimal" | "float" => "REAL",
        "boolean" | "bool" => "INTEGER",
        "date" => "TEXT",
        _ => "NUMERIC",
    }
}

impl Interpreter {
    pub fn new() -> Self {
        Interpreter {
            globals: Rc::new(RefCell::new(HashMap::new())),
            tasks: RefCell::new(HashMap::new()),
            classes: RefCell::new(HashMap::new()),
            constants: RefCell::new(HashMap::new()),
            sepl_modules: RefCell::new(HashMap::new()),
            databases: RefCell::new(HashMap::new()),
            current_db: RefCell::new(None),
            source_lines: RefCell::new(Vec::new()),
            task_stack: RefCell::new(Vec::new()),
            return_slot: RefCell::new(None),
            scope_depth: std::cell::Cell::new(0),
            stdout_fn: Box::new(|s| println!("{}", s)),
            stdin_fn: Box::new(|| {
                let mut line = String::new();
                let _ = std::io::stdin().read_line(&mut line);
                line.trim_end_matches(['\n', '\r']).to_string()
            }),
            source_path: RefCell::new(None),
            id: std::cell::Cell::new(0),
            #[cfg(feature = "bridge")]
            bridge: bridge::try_init(),
        }
    }

    pub fn stdout_clone(&self) -> Rc<dyn Fn(&str)> {
        // stdout_fn is a Box<dyn Fn>; wrap it through the globals trick:
        // simplest is to call through a raw pointer-free approach: rebuild
        // from the box each call via a static-free channel.
        let ptr = &self.stdout_fn as *const Box<dyn Fn(&str)>;
        // SAFETY: the interpreter outlives all child runs in-process.
        let shared: &'static Box<dyn Fn(&str)> = unsafe { &*ptr };
        Rc::new(move |s: &str| (shared)(s))
    }

    pub fn stdin_clone(&self) -> Rc<dyn Fn() -> String> {
        let ptr = &self.stdin_fn as *const Box<dyn Fn() -> String>;
        let shared: &'static Box<dyn Fn() -> String> = unsafe { &*ptr };
        let f: Rc<dyn Fn() -> String> = Rc::new(move || (shared)());
        f
    }

    pub fn run(&self, body: &[Stmt]) -> PResult<Value> {
        let mut env: Vars = HashMap::new();
        for n in body {
            self.execute(n, &mut env)?;
        }
        Ok(Value::Nothing)
    }

    pub fn run_block(&self, body: &[Stmt], env: &mut Vars) -> PResult<Value> {
        for n in body {
            self.execute(n, env)?;
        }
        Ok(Value::Nothing)
    }

    fn name_lookup(&self, name: &str, env: &Vars, line: usize) -> PResult<Value> {
        if let Some(v) = env.get(name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.globals.borrow().get(name) {
            return Ok(v.clone());
        }
        if let Some(v) = self.constants.borrow().get(name) {
            return Ok(v.clone());
        }
        if let Some(m) = self.sepl_modules.borrow().get(name).cloned() {
            return Ok(Value::Module(m));
        }
        Err(rt(format!("The name '{}' has not been defined", name), line)
            .with_code("E2000", Some("Assign a value to the name before using it")))
    }

    fn lookup_list(&self, name: &str, env: &Vars, line: usize) -> PResult<Rc<RefCell<Vec<Value>>>> {
        match self.name_lookup(name, env, line)? {
            Value::List(l) => Ok(l),
            other => Err(rt(format!("'{}' is not a list (it is {})", name, other.to_text()), line)
                .with_code("E2020", None)),
        }
    }

    fn lookup_dict(&self, name: &str, env: &Vars, line: usize)
        -> PResult<Rc<RefCell<crate::value::DictData>>> {
        match self.name_lookup(name, env, line)? {
            Value::Dict(d) => Ok(d),
            other => Err(rt(format!("'{}' is not a dictionary (it is {})", name, other.to_text()), line)
                .with_code("E2020", None)),
        }
    }

    // ------------------------------------------------------------- execution

    pub fn execute(&self, node: &Stmt, env: &mut Vars) -> PResult<Value> {
        match node {
            Stmt::Say { value, color, color_expr, ending, line } => {
                let text = self.eval(value, env)?.to_text();
                let mut c = color.clone();
                if c.is_none() {
                    if let Some(ce) = color_expr {
                        let raw = self.eval(ce, env)?.to_text();
                        let key = raw.trim().to_ascii_lowercase();
                        if ansi_code(&key).is_none() {
                            return Err(crate::value::SeplError::runtime(
                                format!("Unknown color '{}'", raw), *line)
                                .with_code("E2100",
                                    Some("Use a color name like \"red\" or \"blue\"")));
                        }
                        c = Some(key);
                    }
                }
                let body = match &c {
                    Some(name) => match ansi_code(name) {
                        Some(code) => format!("\x1b[{}m{}\x1b[0m", code, text),
                        None => text,
                    },
                    None => text,
                };
                match ending {
                    Some(e) => {
                        let tail = self.eval(e, env)?.to_text();
                        (self.stdout_fn)(&format!("{}{}", body, tail));
                    }
                    None => (self.stdout_fn)(&body),
                }
                Ok(Value::Nothing)
            }
            Stmt::Cls(_) => {
                (self.stdout_fn)("\x1b[2J\x1b[H");
                Ok(Value::Nothing)
            }
            Stmt::Assign { target, value, line } => {
                if let Expr::Call { name, .. } = value {
                    if name == "__sepl_toolbar__" {
                        gui_host::execute_gui(self, node, env)?;
                        return Ok(Value::Nothing);
                    }
                }
                let v = self.eval(value, env)?;
                self.assign(target, v, env, *line)?;
                Ok(Value::Nothing)
            }
            Stmt::Constant { value, name, line } => {
                if self.globals.borrow().contains_key(name) {
                    return Err(rt(format!("Cannot redefine '{}'", name), *line)
                        .with_code("E2000", Some("Choose a different name")));
                }
                let v = self.eval(value, env)?;
                self.constants.borrow_mut().insert(name.clone(), v.clone());
                self.globals.borrow_mut().insert(name.clone(), v);
                Ok(Value::Nothing)
            }
            Stmt::If { branches, otherwise, .. } => {
                for (cond, body) in branches {
                    if self.eval(cond, env)?.truthy() {
                        return self.run_block(body, env);
                    }
                }
                if let Some(body) = otherwise {
                    return self.run_block(body, env);
                }
                Ok(Value::Nothing)
            }
            Stmt::RepeatTimes { count, body, line } => {
                let n = self.eval(count, env)?.as_f64()
                    .ok_or_else(|| rt("repeat expects a number of times", *line)
                        .with_code("E2020", None))?;
                for _ in 0..n.max(0.0) as i64 {
                    match self.run_block(body, env) {
                        Err(e) if e.code == SKIP => continue,
                        Err(e) if e.code == STOP => break,
                        Err(e) => return Err(e),
                        Ok(_) => {}
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::RepeatWhile { cond, body, .. } => {
                while self.eval(cond, env)?.truthy() {
                    match self.run_block(body, env) {
                        Err(e) if e.code == SKIP => continue,
                        Err(e) if e.code == STOP => break,
                        Err(e) => return Err(e),
                        Ok(_) => {}
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::RepeatUntil { cond, body, .. } => {
                while !self.eval(cond, env)?.truthy() {
                    match self.run_block(body, env) {
                        Err(e) if e.code == SKIP => continue,
                        Err(e) if e.code == STOP => break,
                        Err(e) => return Err(e),
                        Ok(_) => {}
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::ForEach { var, coll, body, .. } => {
                let items: Vec<Value> = match self.eval(coll, env)? {
                    Value::List(l) => l.borrow().clone(),
                    Value::Dict(d) => d.borrow().iter().map(|(k, _)| k.clone()).collect(),
                    other => return Err(rt(
                        format!("for each expects a list or dictionary, got {}", other.to_text()), 0)
                        .with_code("E2020", None)),
                };
                for item in items {
                    env.insert(var.clone(), item);
                    match self.run_block(body, env) {
                        Err(e) if e.code == SKIP => continue,
                        Err(e) if e.code == STOP => break,
                        Err(e) => return Err(e),
                        Ok(_) => {}
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::Skip(_) => Err(loop_signal(SKIP)),
            Stmt::StopLoop(_) => Err(loop_signal(STOP)),
            Stmt::TaskDef(t) => {
                self.tasks.borrow_mut().insert(t.name.clone(), Rc::new(t.clone()));
                Ok(Value::Nothing)
            }
            Stmt::ClassDef(c) => {
                self.classes.borrow_mut().insert(c.name.clone(), Rc::new(c.clone()));
                Ok(Value::Nothing)
            }
            Stmt::Call { expr, line } => {
                match expr {
                    Expr::Call { name, args, kwargs, module, .. } => {
                        self.call_named(name, args, kwargs, module.as_deref(), env, *line)?;
                    }
                    Expr::MethodCall { obj, attr, args, kwargs, .. } => {
                        let target = self.eval(obj, env)?;
                        self.call_method(&target, attr, args, kwargs, env, *line)?;
                    }
                    other => {
                        let _ = self.eval(other, env)?;
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::Try { body, handler_var, handler, .. } => {
                match self.run_block(body, env) {
                    Ok(_) => Ok(Value::Nothing),
                    Err(e) if is_sepl_error(&e) => {
                        if let Some(hv) = handler_var {
                            env.insert(hv.clone(), Value::Str(e.message.clone()));
                        }
                        self.run_block(handler, env)?;
                        Ok(Value::Nothing)
                    }
                    Err(e) => Err(e),
                }
            }
            Stmt::Raise { message, line } => {
                let msg = self.eval(message, env)?.to_text();
                Err(SeplError::runtime(msg, *line).with_code("E5000", None))
            }
            Stmt::UseModule { name, line } => {
                let path = format!("{}.se", name);
                let source = std::fs::read_to_string(&path).map_err(|_| {
                    rt(format!("Module file '{}' not found next to the program", path), *line)
                        .with_code("E2001", Some("The module .se file must be in the same folder"))
                })?;
                let program = sepl_ast::parse(&source).map_err(ast_err)?;
                let module = Rc::new(SeplModule {
                    name: name.clone(),
                    tasks: RefCell::new(HashMap::new()),
                    globals: RefCell::new(HashMap::new()),
                });
                let mut menv: Vars = HashMap::new();
                for stmt in &program {
                    match stmt {
                        Stmt::TaskDef(t) => {
                            module.tasks.borrow_mut().insert(t.name.clone(), Rc::new(t.clone()));
                        }
                        _ => {
                            let _ = self.execute(stmt, &mut menv);
                        }
                    }
                }
                self.sepl_modules.borrow_mut().insert(name.clone(), module);
                Ok(Value::Nothing)
            }
            Stmt::Import { module, alias, line } => {
                #[cfg(feature = "bridge")]
                {
                    let b = self.bridge.clone().ok_or_else(|| {
                        rt("Python is not available; 'import' needs Python 3.12+ installed", *line)
                            .with_code("E2001", Some("Install Python from python.org"))
                    })?;
                    let v = b.import_module(module, *line)?;
                    let name = alias.clone().unwrap_or_else(|| module.clone());
                    self.globals.borrow_mut().insert(name, v);
                    return Ok(Value::Nothing);
                }
                #[cfg(not(feature = "bridge"))]
                {
                    let _ = (module, alias);
                    Err(rt("Python modules are not available in this build", *line)
                        .with_code("E2001", Some("Build with the 'bridge' feature")))
                }
            }
            Stmt::FromImport { module, names, line } => {
                #[cfg(feature = "bridge")]
                {
                    let b = self.bridge.clone().ok_or_else(|| {
                        rt("Python is not available; 'import' needs Python 3.12+ installed", *line)
                            .with_code("E2001", Some("Install Python from python.org"))
                    })?;
                    let m = b.import_module(module, *line)?;
                    for (name, alias) in names {
                        if name == "*" {
                            for attr in b.dir_attrs(&m, *line)? {
                                let v = b.get_attr(&m, &attr, *line)?;
                                self.globals.borrow_mut().insert(attr, v);
                            }
                            continue;
                        }
                        let v = b.get_attr(&m, name, *line)?;
                        let bind = alias.clone().unwrap_or_else(|| name.clone());
                        self.globals.borrow_mut().insert(bind, v);
                    }
                    return Ok(Value::Nothing);
                }
                #[cfg(not(feature = "bridge"))]
                {
                    let _ = names;
                    Err(rt("Python modules are not available in this build", *line)
                        .with_code("E2001", Some("Build with the 'bridge' feature")))
                }
            }
            Stmt::FileWrite { value, path, append, line } => {
                let content = self.eval(value, env)?.to_text();
                let p = self.eval(path, env)?.to_text();
                let res = if *append {
                    use std::io::Write;
                    std::fs::OpenOptions::new().create(true).append(true)
                        .open(&p).and_then(|mut f| f.write_all(content.as_bytes()))
                } else {
                    std::fs::write(&p, &content)
                };
                res.map_err(|e| rt(format!("Cannot write '{}': {}", p, e), *line))?;
                Ok(Value::Nothing)
            }
            Stmt::ListAddS { value, list, line } => {
                let v = self.eval(value, env)?;
                self.lookup_list(list, env, *line)?.borrow_mut().push(v);
                Ok(Value::Nothing)
            }
            Stmt::ListRemoveS { value, list, line } => {
                let v = self.eval(value, env)?;
                let l = self.lookup_list(list, env, *line)?;
                let mut lb = l.borrow_mut();
                if let Some(i) = lb.iter().position(|x| values_eq_pub(x, &v)) {
                    lb.remove(i);
                }
                Ok(Value::Nothing)
            }
            Stmt::ListSetItemS { index, list, value, line } => {
                let idx = self.eval(index, env)?.as_f64()
                    .ok_or_else(|| rt("item index must be a number", *line)
                        .with_code("E2020", None))? as usize;
                let v = self.eval(value, env)?;
                let l = self.lookup_list(list, env, *line)?;
                let mut lb = l.borrow_mut();
                if idx == 0 || idx > lb.len() {
                    return Err(rt(format!("No item {} in the list (it has {})", idx, lb.len()), *line)
                        .with_code("E2100", Some("Indexes start at 1")));
                }
                lb[idx - 1] = v;
                Ok(Value::Nothing)
            }
            Stmt::DictSetKeyS { key, dict, value, line } => {
                let k = self.eval(key, env)?;
                let v = self.eval(value, env)?;
                let d = self.lookup_dict(dict, env, *line)?;
                d.borrow_mut().set(k, v);
                Ok(Value::Nothing)
            }
            Stmt::DictAddEntryS { key, dict, value, line } => {
                let k = self.eval(key, env)?;
                let v = self.eval(value, env)?;
                let d = self.lookup_dict(dict, env, *line)?;
                d.borrow_mut().set(k, v);
                Ok(Value::Nothing)
            }
            Stmt::RemoveKeyS { key, dict, line } => {
                let k = self.eval(key, env)?;
                let d = self.lookup_dict(dict, env, *line)?;
                d.borrow_mut().remove_key(&k);
                Ok(Value::Nothing)
            }
            Stmt::SortS { name, reverse, line } => {
                let l = self.lookup_list(name, env, *line)?;
                if *reverse {
                    l.borrow_mut().reverse();
                } else {
                    l.borrow_mut().sort_by(values_cmp);
                }
                Ok(Value::Nothing)
            }
            Stmt::ClearS { name, line } => {
                if let Ok(l) = self.lookup_list(name, env, *line) {
                    l.borrow_mut().clear();
                    return Ok(Value::Nothing);
                }
                if let Ok(d) = self.lookup_dict(name, env, *line) {
                    d.borrow_mut().clear();
                    return Ok(Value::Nothing);
                }
                Err(rt(format!("'{}' is not a list or dictionary", name), *line))
            }
            Stmt::CreateProgram { .. } => Ok(Value::Nothing),
            Stmt::OpenDatabase { name, path, line } => {
                let v = self.open_database(path, env, *line)?;
                if let Value::Db(h) = &v {
                    if !name.is_empty() {
                        self.databases.borrow_mut().insert(name.clone(), h.clone());
                        *self.current_db.borrow_mut() = Some(h.name.clone());
                        env.insert(name.clone(), v.clone());
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::CreateTable { table, db, columns, line } => {
                let conn = self.db_conn(db, *line)?;
                let cols: Vec<String> = columns.iter()
                    .map(|(name, ty, pk)| format!("{} {}{}",
                        name, sql_col_type(ty),
                        if *pk { " PRIMARY KEY" } else { "" }))
                    .collect();
                conn.borrow_mut()
                    .execute(&format!("CREATE TABLE IF NOT EXISTS {} ({})", table, cols.join(", ")), [])
                    .map_err(|e| db_err(e, *line))?;
                Ok(Value::Nothing)
            }
            Stmt::AddColumn { table, db, name, ty, primary_key, line } => {
                let conn = self.db_conn(db, *line)?;
                conn.borrow_mut()
                    .execute(&format!("ALTER TABLE {} ADD COLUMN {} {}{}",
                        table, name, sql_col_type(ty),
                        if *primary_key { " PRIMARY KEY" } else { "" }), [])
                    .map_err(|e| db_err(e, *line))?;
                Ok(Value::Nothing)
            }
            Stmt::InsertRow { table, db, fields, line } => {
                let conn = self.db_conn(db, *line)?;
                let names: Vec<String> = fields.iter().map(|(k, _)| k.clone()).collect();
                let mut values = Vec::new();
                for (_, e) in fields {
                    values.push(self.eval(e, env)?);
                }
                let placeholders: Vec<&str> = names.iter().map(|_| "?").collect();
                let sql = format!("INSERT INTO {} ({}) VALUES ({})",
                    table, names.join(", "), placeholders.join(", "));
                conn.borrow_mut().execute(&sql, params_from(&values))
                    .map_err(|e| db_err(e, *line))?;
                Ok(Value::Nothing)
            }
            Stmt::Query { db, sql, params, line } => {
                let conn = self.db_conn(db, *line)?;
                let sql_text = self.eval(sql, env)?.to_text();
                let mut values = Vec::new();
                if let Some(ps) = params {
                    for e in ps {
                        values.push(self.eval(e, env)?);
                    }
                }
                let rows = read_rows(&conn, &sql_text, &values, *line)?;
                self.globals.borrow_mut().insert("queryResult".into(), Value::list(rows));
                Ok(Value::Nothing)
            }
            Stmt::FindAll { table, db, cond, line } => {
                let conn = self.db_conn(db, *line)?;
                let rows = read_rows(&conn, &format!("SELECT * FROM {}", table), &[], *line)?;
                let rows = self.filter_rows(rows, cond.as_ref(), env, *line)?;
                self.globals.borrow_mut().insert("queryResult".into(), Value::list(rows));
                Ok(Value::Nothing)
            }
            Stmt::UpdateRow { table, field, value, line } => {
                let db_name = self.current_db.borrow().clone()
                    .ok_or_else(|| rt("No database is open", *line))?;
                let conn = self.db_conn(&db_name, *line)?;
                let v = self.eval(value, env)?;
                conn.borrow_mut()
                    .execute(&format!("UPDATE {} SET {} = ?", table, field), params_from(&[v]))
                    .map_err(|e| db_err(e, *line))?;
                Ok(Value::Nothing)
            }
            Stmt::UpdateRows { table, db, sets, line } => {
                let conn = self.db_conn(db, *line)?;
                for (f, v, cond) in sets {
                    let matches =
                        self.matching_rows(&conn, table, cond.as_ref(), env, *line)?;
                    for (rid, row_env) in matches {
                        let val = self.eval(v, &mut { row_env })?;
                        conn.borrow_mut()
                            .execute(&format!("UPDATE {} SET {} = ? WHERE rowid = ?",
                                table, f), params_from(&[val, Value::Int(rid)]))
                            .map_err(|e| db_err(e, *line))?;
                    }
                }
                Ok(Value::Nothing)
            }
            Stmt::DeleteRows { table, db, cond, line } => {
                let conn = self.db_conn(db, *line)?;
                let rowids: Vec<i64> = self
                    .matching_rows(&conn, table, cond.as_ref(), env, *line)?
                    .into_iter().map(|(rid, _)| rid).collect();
                if !rowids.is_empty() {
                    let placeholders: Vec<&str> = rowids.iter().map(|_| "?").collect();
                    let params: Vec<Value> = rowids.iter().map(|r| Value::Int(*r)).collect();
                    conn.borrow_mut()
                        .execute(&format!("DELETE FROM {} WHERE rowid IN ({})",
                            table, placeholders.join(", ")), params_from(&params))
                        .map_err(|e| db_err(e, *line))?;
                }
                Ok(Value::Nothing)
            }
            Stmt::CloseDatabase { name, line } => {
                let lower = name.to_ascii_lowercase();
                let removed = { self.databases.borrow_mut().remove(name.as_str()) };
                let removed = if removed.is_some() { removed }
                    else { self.databases.borrow_mut().remove(&lower) };
                match removed {
                    Some(_) => Ok(Value::Nothing),
                    None => {
                        if gui_host::host_installed() {
                            let synth = Stmt::CloseWindow { name: name.clone(), line: *line };
                            gui_host::execute_gui(self, &synth, env)?;
                            Ok(Value::Nothing)
                        } else {
                            Err(rt(format!("'{}' is not an open database", name), *line)
                                .with_code("E2100",
                                    Some("Open it first: open the database \"...\"")))
                        }
                    }
                }
            }
            Stmt::CreateObject { cls, var, args, kwargs, line } => {
                let cdef_rc = self.classes.borrow().get(cls).cloned().ok_or_else(|| {
                    rt(format!("Class '{}' not defined", cls), *line)
                })?;
                let mut cdef = (*cdef_rc).clone();
                // Resolve inheritance: merge parent properties/methods/constructor.
                let parent_def = cdef.parent.as_ref().and_then(|pn| {
                    self.classes.borrow().get(pn).cloned()
                });
                if let Some(parent) = &parent_def {
                    for p in &parent.properties {
                        if !cdef.properties.contains(p) {
                            cdef.properties.push(p.clone());
                        }
                    }
                    let existing: Vec<String> =
                        cdef.methods.iter().map(|m| m.name.clone()).collect();
                    for m in &parent.methods {
                        if !existing.contains(&m.name) {
                            cdef.methods.push(m.clone());
                        }
                    }
                    if cdef.constructor.is_none() {
                        cdef.constructor = parent.constructor.clone();
                    }
                }
                let methods: Vec<Rc<TaskDef>> =
                    cdef.methods.iter().cloned().map(Rc::new).collect();
                let parent = parent_def;
                let mut props: Vars = HashMap::new();
                for pname in &cdef.properties {
                    props.insert(pname.clone(), Value::Nothing);
                }
                let obj = Rc::new(SeplObject {
                    class: cdef.name.clone(),
                    properties: RefCell::new(props),
                    methods,
                    parent,
                    class_def: Rc::new(cdef.clone()),
                });
                env.insert(var.clone(), Value::Object(obj.clone()));
                if obj.class_def.constructor.is_some() && (!args.is_empty() || !kwargs.is_empty()) {
                    let ctor = Rc::new(obj.class_def.constructor.clone().unwrap());
                    let mut vals = Vec::new();
                    for a in args {
                        vals.push(self.eval(a, env)?);
                    }
                    let mut kvs = Vec::new();
                    for (k, v) in kwargs {
                        kvs.push((k.clone(), self.eval(v, env)?));
                    }
                    let mut local: Vars = obj.properties.borrow().clone();
                    for (k, v) in self.globals.borrow().iter() {
                        local.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                    self.call_task_with_locals(&ctor, &vals, &kvs, &mut local, *line)?;
                    obj.properties.replace(local);
                }
                Ok(Value::Nothing)
            }
            Stmt::RemoveTab { .. } => {
                gui_host::execute_gui(self, node, env)?;
                Ok(Value::Nothing)
            }
            Stmt::MsgBox { .. } => {
                gui_host::execute_gui(self, node, env)?;
                Ok(Value::Nothing)
            }
            // ---- GUI: runs when a GuiHost is installed; skipped otherwise ----
            Stmt::CreateWindow { .. }
            | Stmt::CreateLayout { .. }
            | Stmt::AddControl { .. }
            | Stmt::AddMenu { .. }
            | Stmt::AddMenuItem { .. }
            | Stmt::AddSubmenu { .. }
            | Stmt::MenuSeparator { .. }
            | Stmt::ClearMenu { .. }
            | Stmt::AddTool { .. }
            | Stmt::CreateStatusbar { .. }
            | Stmt::SetWindowProp { .. }
            | Stmt::SetControlProp { .. }
            | Stmt::ShowWindow { .. }
            | Stmt::CloseWindow { .. }
            | Stmt::CenterWindow { .. }
            | Stmt::AutofitWindow { .. }
            | Stmt::CancelClose(_)
            | Stmt::BindEvent { .. }
            | Stmt::EditorEditOp { .. }
            | Stmt::GoToLine { .. }
            | Stmt::EditorSelectRange { .. }
            | Stmt::RunEventLoop { .. } => {
                gui_host::execute_gui(self, node, env)?;
                Ok(Value::Nothing)
            }
        }
    }

    // ------------------------------------------------------------- evaluation

    pub fn eval(&self, node: &Expr, env: &mut Vars) -> PResult<Value> {
        match node {
            Expr::Num(n, _) => Ok(num(*n)),
            Expr::Str(s, _) => Ok(Value::Str(s.clone())),
            Expr::Bool(b, _) => Ok(Value::Bool(*b)),
            Expr::Nothing(_) => Ok(Value::Nothing),
            Expr::Ident(name, line) => self.name_lookup(name, env, *line),
            Expr::List(items, _) => {
                let mut out = Vec::new();
                for e in items {
                    out.push(self.eval(e, env)?);
                }
                Ok(Value::list(out))
            }
            Expr::Dict(items, _) => {
                let mut out = Vec::new();
                for (k, v) in items {
                    out.push((self.eval(k, env)?, self.eval(v, env)?));
                }
                Ok(Value::dict(out))
            }
            Expr::Unary { op, operand, line } => {
                let v = self.eval(operand, env)?;
                match op.as_str() {
                    "not" => Ok(Value::Bool(!v.truthy())),
                    "-" => match v {
                        Value::Int(i) => Ok(Value::Int(-i)),
                        Value::Float(f) => Ok(Value::Float(-f)),
                        other => other.as_f64().map(num).ok_or_else(|| {
                            rt("Cannot negate this value", *line).with_code("E2020", None)
                        }),
                    },
                    _ => Err(rt("Unknown unary operator", *line)),
                }
            }
            Expr::BinOp { op, left, right, line } => {
                let l = self.eval(left, env)?;
                let r = self.eval(right, env)?;
                self.binop(op, l, r, *line)
            }
            Expr::Call { name, args, kwargs, module, line } => {
                self.call_named(name, args, kwargs, module.as_deref(), env, *line)
            }
            Expr::MethodCall { obj, attr, args, kwargs, line } => {
                let target = self.eval(obj, env)?;
                self.call_method(&target, attr, args, kwargs, env, *line)
            }
            Expr::Attr { obj, attr, line } => {
                let target = self.eval(obj, env)?;
                self.get_attr(&target, attr, *line)
            }
            Expr::ItemIn { index, list, line } => {
                let idx = self.eval(index, env)?.as_f64()
                    .ok_or_else(|| rt("item index must be a number", *line)
                        .with_code("E2020", None))? as usize;
                let l = self.lookup_list(list, env, *line)?;
                let lb = l.borrow();
                if idx == 0 || idx > lb.len() {
                    return Err(rt(format!("No item {} in '{}' (it has {})", idx, list, lb.len()), *line)
                        .with_code("E2100", Some("Indexes start at 1")));
                }
                Ok(lb[idx - 1].clone())
            }
            Expr::FirstItemIn { target, line } => {
                match self.eval(target, env)? {
                    Value::List(l) => l.borrow().first().cloned().ok_or_else(|| {
                        rt("The list is empty", *line).with_code("E2100", None)
                    }),
                    other => Err(rt(format!("'item' expects a list (it is {})",
                            other.to_text()), *line).with_code("E2020", None)),
                }
            }
            Expr::LastItemIn { target, line } => {
                match self.eval(target, env)? {
                    Value::List(l) => l.borrow().last().cloned().ok_or_else(|| {
                        rt("The list is empty", *line).with_code("E2100", None)
                    }),
                    other => Err(rt(format!("'item' expects a list (it is {})",
                            other.to_text()), *line).with_code("E2020", None)),
                }
            }
            Expr::CountIn { target, line } => {
                let v = self.eval(target, env)?;
                Ok(Value::Int(match v {
                    Value::List(l) => l.borrow().len() as i64,
                    Value::Dict(d) => d.borrow().len() as i64,
                    Value::Str(s) => s.chars().count() as i64,
                    _ => return Err(rt("count expects a list, dictionary or text", *line)
                        .with_code("E2020", None)),
                }))
            }
            Expr::KeysOf { target, line } => {
                let v = self.eval(target, env)?;
                match v {
                    Value::Dict(d) => Ok(Value::list(
                        d.borrow().iter().map(|(k, _)| k.clone()).collect())),
                    _ => Err(rt("keys of expects a dictionary", *line).with_code("E2020", None)),
                }
            }
            Expr::ValuesOf { target, line } => {
                let v = self.eval(target, env)?;
                match v {
                    Value::Dict(d) => Ok(Value::list(
                        d.borrow().iter().map(|(_, v)| v.clone()).collect())),
                    _ => Err(rt("values of expects a dictionary", *line).with_code("E2020", None)),
                }
            }
            Expr::DictRead { key, dict, line } => {
                let k = self.eval(key, env)?;
                let d = self.lookup_dict(dict, env, *line)?;
                let db = d.borrow();
                for (dk, dv) in db.iter() {
                    if values_eq_pub(dk, &k) {
                        return Ok(dv.clone());
                    }
                }
                Err(rt(format!("Key {} does not exist in '{}'", k.to_text(), dict), *line)
                    .with_code("E2100", Some("Check the key exists with 'has key' first")))
            }
            Expr::FindAllExpr { table, db, cond, line } => {
                let conn = self.db_conn(db, *line)?;
                let rows = read_rows(&conn, &format!("SELECT * FROM {}", table), &[], *line)?;
                let rows = self.filter_rows(rows, cond.as_deref(), env, *line)?;
                Ok(Value::list(rows))
            }
            Expr::OpenDbExpr { path, alias, line } => {
                let v = self.open_database(path, env, *line)?;
                if let (Value::Db(h), Some(a)) = (&v, alias) {
                    self.databases.borrow_mut().insert(a.clone(), h.clone());
                }
                Ok(v)
            }
            Expr::FileRead { path, line } => {
                let p = self.eval(path, env)?.to_text();
                std::fs::read_to_string(&p).map(Value::Str).map_err(|e| {
                    crate::value::SeplError::runtime(format!("Cannot read '{}': {}", p, e), *line)
                })
            }
            Expr::Convert { value, target, line } => {
                let v = self.eval(value, env)?;
                match target.as_str() {
                    "number" => match &v {
                        Value::Int(_) | Value::Float(_) => Ok(v),
                        Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                        Value::Str(s) => {
                            let t = s.trim();
                            if let Ok(i) = t.parse::<i64>() {
                                Ok(Value::Int(i))
                            } else if let Ok(f) = t.parse::<f64>() {
                                Ok(Value::Float(f))
                            } else {
                                Err(rt(format!("Cannot convert '{}' to a number", s), *line)
                                    .with_code("E2020", Some("Use text that looks like a number")))
                            }
                        }
                        _ => Err(rt("Cannot convert this value to a number", *line)
                            .with_code("E2020", None)),
                    },
                    "text" => Ok(Value::Str(v.to_text())),
                    "boolean" => match &v {
                        Value::Bool(_) => Ok(v),
                        Value::Str(s) => Ok(Value::Bool(matches!(s.to_ascii_lowercase().as_str(),
                            "true" | "yes" | "1"))),
                        Value::Int(i) => Ok(Value::Bool(*i != 0)),
                        _ => Err(rt("Cannot convert this value to a boolean", *line)
                            .with_code("E2020", None)),
                    },
                    "decimal" => match &v {
                        Value::Float(_) => Ok(v),
                        Value::Int(i) => Ok(Value::Float(*i as f64)),
                        Value::Bool(b) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
                        Value::Str(s) => s.trim().parse::<f64>().map(Value::Float)
                            .map_err(|_| rt(format!("Cannot convert '{}' to decimal", s), *line)
                                .with_code("E2020", None)),
                        _ => Err(rt(format!("Cannot convert '{}' to decimal", v.to_text()), *line)
                            .with_code("E2020", None)),
                    },
                    "whole" => match &v {
                        Value::Int(_) => Ok(v),
                        Value::Float(f) => Ok(Value::Int(f.trunc() as i64)),
                        Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                        Value::Str(s) => {
                            if let Ok(i) = s.trim().parse::<i64>() {
                                Ok(Value::Int(i))
                            } else if let Ok(f) = s.trim().parse::<f64>() {
                                Ok(Value::Int(f.trunc() as i64))
                            } else {
                                Err(rt(format!("Cannot convert '{}' to whole", s), *line)
                                    .with_code("E2020", None))
                            }
                        }
                        _ => Err(rt(format!("Cannot convert '{}' to whole", v.to_text()), *line)
                            .with_code("E2020", None)),
                    },
                    _ => Err(rt(format!("Unknown conversion target '{}'", target), *line)),
                }
            }
            // ---- GUI expressions: live on Windows, blank elsewhere ----
            Expr::TextIn { .. } | Expr::ValueIn { .. } | Expr::SelectionIn { .. }
            | Expr::CaretIn { .. } | Expr::FileOpenDialog(_) | Expr::FileSaveDialog(_)
            | Expr::MenuLabelText(_) | Expr::FolderDialog(_) | Expr::ColorDialog(_)
            | Expr::AskDialog { .. } => {
                if gui_host::host_installed() {
                    return gui_host::eval_gui(self, node, env);
                }
                // No GUI host (e.g. headless Linux): fall back to the console.
                let (kind, line, prompt) = match node {
                    Expr::AskDialog { kind, prompt, line, .. } => {
                        (kind.clone(), *line, self.eval(prompt, env)?.to_text())
                    }
                    _ => (String::new(), 0, String::new()),
                };
                if !prompt.is_empty() {
                    (self.stdout_fn)(&prompt);
                }
                let raw = (self.stdin_fn)();
                self.globals.borrow_mut().insert("answer".into(), Value::Str(raw.clone()));
                if kind.ends_with("number") {
                    let t = raw.trim();
                    if let Ok(i) = t.parse::<i64>() {
                        Ok(Value::Int(i))
                    } else if let Ok(f) = t.parse::<f64>() {
                        Ok(Value::Float(f))
                    } else {
                        Err(rt(format!("Cannot convert '{}' to a number", raw), line)
                            .with_code("E2020", Some("Enter a valid number")))
                    }
                } else {
                    Ok(Value::Str(raw))
                }
            }
            Expr::FileExists { path, line: _ } => {
                let p = self.eval(path, env)?.to_text();
                Ok(Value::Bool(std::path::Path::new(&p).exists()))
            }
            Expr::AskConsole { prompt, line: _ } => {
                let p = self.eval(prompt, env)?.to_text();
                (self.stdout_fn)(&p);
                let raw = (self.stdin_fn)();
                self.globals.borrow_mut().insert("answer".into(), Value::Str(raw.clone()));
                Ok(Value::Str(raw))
            }
        }
    }

    pub fn binop(&self, op: &str, l: Value, r: Value, line: usize) -> PResult<Value> {
        let both_nums = l.is_number() && r.is_number();
        match op {
            "+" => Ok(add(&l, &r)),
            "-" => match (l.as_f64(), r.as_f64()) {
                (Some(a), Some(b)) => Ok(num(a - b)),
                _ => Err(rt("'-' expects numbers", line).with_code("E2020", None)),
            },
            "*" => match (l.as_f64(), r.as_f64()) {
                (Some(a), Some(b)) => Ok(num(a * b)),
                _ => Err(rt("'*' expects numbers", line).with_code("E2020", None)),
            },
            "/" => {
                let b = r.as_f64().unwrap_or(0.0);
                if b == 0.0 {
                    return Err(rt("Cannot divide a number by zero", line)
                        .with_code("E2010", Some("Check the divisor before dividing")));
                }
                let a = l.as_f64().ok_or_else(|| {
                    rt("'/' expects numbers", line).with_code("E2020", None)
                })?;
                Ok(num(a / b))
            }
            "%" => {
                let b = r.as_f64().unwrap_or(0.0);
                if b == 0.0 {
                    return Err(rt("Cannot take a remainder by zero", line)
                        .with_code("E2010", None));
                }
                let a = l.as_f64().ok_or_else(|| {
                    rt("'%' expects numbers", line).with_code("E2020", None)
                })?;
                let r = a % b;
                Ok(num(if r != 0.0 && (r < 0.0) != (b < 0.0) { r + b } else { r }))
            }
            "^" => match (l.as_f64(), r.as_f64()) {
                (Some(a), Some(b)) => Ok(num(a.powf(b))),
                _ => Err(rt("'^' expects numbers", line).with_code("E2020", None)),
            },
            "==" => Ok(Value::Bool(values_eq_pub(&l, &r))),
            "!=" => Ok(Value::Bool(!values_eq_pub(&l, &r))),
            ">" | "<" | ">=" | "<=" => {
                let cmp = if both_nums {
                    l.as_f64().unwrap().partial_cmp(&r.as_f64().unwrap())
                } else if let (Value::Str(a), Value::Str(b)) = (&l, &r) {
                    Some(a.cmp(b))
                } else {
                    None
                };
                let ord = cmp.ok_or_else(|| {
                    rt(format!("Cannot compare {} and {}", l.to_text(), r.to_text()), line)
                        .with_code("E2020", None)
                })?;
                Ok(Value::Bool(match op {
                    ">" => ord == std::cmp::Ordering::Greater,
                    "<" => ord == std::cmp::Ordering::Less,
                    ">=" => ord != std::cmp::Ordering::Less,
                    "<=" => ord != std::cmp::Ordering::Greater,
                    _ => false,
                }))
            }
            "contains" => Ok(Value::Bool(match (&l, &r) {
                (Value::Str(a), Value::Str(b)) => a.contains(b.as_str()),
                (Value::List(a), _) => a.borrow().iter().any(|x| values_eq_pub(x, &r)),
                (Value::Dict(a), _) => a.borrow().iter().any(|(k, _)| values_eq_pub(k, &r)),
                _ => false,
            })),
            "hasKey" => Ok(Value::Bool(match &l {
                Value::Dict(a) => a.borrow().iter().any(|(k, _)| values_eq_pub(k, &r)),
                _ => false,
            })),
            "and" => Ok(Value::Bool(l.truthy() && r.truthy())),
            "or" => Ok(Value::Bool(l.truthy() || r.truthy())),
            _ => Err(rt(format!("Unknown operator '{}'", op), line)),
        }
    }

    // ------------------------------------------------------------- helpers

    fn assign(&self, target: &Expr, v: Value, env: &mut Vars, line: usize) -> PResult<()> {
        match target {
            Expr::Ident(name, _) => {
                if self.constants.borrow().contains_key(name) {
                    return Err(rt(format!("Cannot reassign constant '{}'", name), line)
                        .with_code("E2000", None));
                }
                // Track database aliases
                if let Value::Db(h) = &v {
                    self.databases.borrow_mut().insert(name.clone(), h.clone());
                    *self.current_db.borrow_mut() = Some(h.name.clone());
                }
                if self.scope_depth.get() == 0 {
                    self.globals.borrow_mut().insert(name.clone(), v);
                } else if self.globals.borrow().contains_key(name) && !env.contains_key(name) {
                    self.globals.borrow_mut().insert(name.clone(), v);
                } else {
                    env.insert(name.clone(), v);
                }
                Ok(())
            }
            Expr::Attr { obj, attr, line } => {
                let t = self.eval(obj, env)?;
                match t {
                    Value::Object(o) => {
                        o.properties.borrow_mut().insert(attr.clone(), v);
                        Ok(())
                    }
                    #[cfg(feature = "bridge")]
                    Value::Py(p) => match self.bridge.as_ref() {
                        Some(b) => b.set_attr(&Value::Py(p.clone()), attr, &v, *line),
                        None => Err(rt("Python is not available", *line)
                            .with_code("E2001", Some("Install Python 3.12+ from python.org"))),
                    },
                    _ => Err(rt(format!("'{}' has no properties", t.to_text()), *line)),
                }
            }
            _ => Err(rt("Invalid assignment target", line)),
        }
    }

    fn open_database(&self, path: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
        let p = self.eval(path, env)?.to_text();
        let conn = rusqlite::Connection::open(&p)
            .map_err(|e| rt(format!("Cannot open database '{}': {}", p, e), line))?;
        let name = std::path::Path::new(&p)
            .file_stem().and_then(|s| s.to_str()).unwrap_or("db").to_string();
        let handle = DbHandle {
            name: name.clone(),
            path: p,
            conn: Rc::new(RefCell::new(conn)),
        };
        self.databases.borrow_mut().insert(name.clone(), handle.clone());
        *self.current_db.borrow_mut() = Some(name);
        Ok(Value::Db(handle))
    }

    fn db_conn(&self, db: &str, line: usize) -> PResult<Rc<RefCell<rusqlite::Connection>>> {
        self.databases.borrow().get(db).map(|h| h.conn.clone()).ok_or_else(|| {
            rt(format!("'{}' is not an open database", db), line)
                .with_code("E2100", Some("Open it first: open the database \"...\""))
        })
    }

    #[allow(dead_code)]
    fn find_all(&self, table: &str, db: &str, line: usize) -> PResult<Value> {
        let conn = self.db_conn(db, line)?;
        let rows = read_rows(&conn, &format!("SELECT * FROM {}", table), &[], line)?;
        Ok(Value::list(rows))
    }

    /// Evaluate a `where` condition against each record, with the record's
    /// fields bound as variables. Records that keep the condition are returned.
    fn filter_rows(&self, rows: Vec<Value>, cond: Option<&Expr>,
                   env: &mut Vars, _line: usize) -> PResult<Vec<Value>> {
        let cond = match cond {
            None => return Ok(rows),
            Some(c) => c,
        };
        let mut out = Vec::new();
        for row in rows {
            let mut row_env = env.clone();
            if let Value::Dict(d) = &row {
                for (k, v) in d.borrow().iter() {
                    if let Value::Str(kn) = k {
                        row_env.insert(kn.clone(), v.clone());
                    }
                }
            }
            if self.eval(cond, &mut row_env)?.truthy() {
                out.push(row);
            }
        }
        Ok(out)
    }

    /// (rowid, per-row env) pairs for the records matching a `where`
    /// condition (all records when the condition is empty). The row env
    /// carries the record's fields as variables, so `where` conditions and
    /// `set` expressions can refer to them. Used by `update` and `delete`.
    fn matching_rows(&self, conn: &Rc<RefCell<rusqlite::Connection>>, table: &str,
                     cond: Option<&Expr>, env: &mut Vars, line: usize)
                     -> PResult<Vec<(i64, Vars)>> {
        let rows = read_rows(conn, &format!("SELECT rowid AS __sepl_rowid__, * FROM {}", table), &[], line)?;
        let mut out = Vec::new();
        for row in rows {
            let rid = match &row {
                Value::Dict(d) => {
                    let db = d.borrow();
                    db.iter()
                        .find(|(k, _)| matches!(k, Value::Str(s) if s == "__sepl_rowid__"))
                        .and_then(|(_, v)| v.as_f64())
                        .map(|f| f as i64)
                }
                _ => None,
            };
            let rid = match rid {
                Some(r) => r,
                None => continue,
            };
            let mut row_env = env.clone();
            if let Value::Dict(d) = &row {
                for (k, v) in d.borrow().iter() {
                    if let Value::Str(kn) = k {
                        row_env.insert(kn.clone(), v.clone());
                    }
                }
            }
            let keep = match cond {
                None => true,
                Some(c) => self.eval(c, &mut row_env)?.truthy(),
            };
            if keep {
                out.push((rid, row_env));
            }
        }
        Ok(out)
    }

    // ------------------------------------------------------------- calls

    pub fn call_named(
        &self,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
        module: Option<&str>,
        env: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        // builtin helpers with special shapes
        match name {
            "__sepl_ask__" => {
                let prompt = if args.is_empty() {
                    String::new()
                } else {
                    self.eval(&args[0], env)?.to_text()
                };
                if !prompt.is_empty() {
                    (self.stdout_fn)(&prompt);
                }
                let answer = (self.stdin_fn)();
                return Ok(Value::Str(answer));
            }
            "__sepl_ask_number__" | "__sepl_ask_text__" => {
                let raw = (self.stdin_fn)();
                if name.ends_with("number__") {
                    let t = raw.trim();
                    let v = if let Ok(i) = t.parse::<i64>() {
                        Value::Int(i)
                    } else if let Ok(f) = t.parse::<f64>() {
                        Value::Float(f)
                    } else {
                        return Err(rt(format!("Cannot convert '{}' to a number", raw), line)
                            .with_code("E2020", Some("Enter a valid number")));
                    };
                    return Ok(v);
                }
                let v = Value::Str(raw);
                return Ok(v);
            }
            "__sepl_dict_add__" => {
                return Ok(Value::Nothing);
            }
            "__sepl_return__" => {
                let v = match args.first() {
                    Some(a) => self.eval(a, env)?,
                    None => Value::Nothing,
                };
                *self.return_slot.borrow_mut() = Some(v);
                return Err(loop_signal(RET));
            }
            "__sepl_toolbar__" => {
                return Ok(Value::Nothing);
            }
            _ => {}
        }

        // SEPL module call: module.task(...)
        if let Some(mod_name) = module {
            let m = self.sepl_modules.borrow().get(mod_name).cloned();
            if let Some(m) = m {
                return self.call_in_module(&m, name, args, kwargs, env, line);
            }
            return Err(rt(format!("Module '{}' is not loaded", mod_name), line)
                .with_code("E2001", Some("Use 'use the {} module' first")));
        }

        // stdlib
        match crate::stdlib::call(self, name, args, kwargs, env, line) {
            Ok(Some(v)) => return Ok(v),
            Ok(None) => {}
            Err(e) if e.code == "__unhandled__" => {}
            Err(e) => return Err(e),
        }

        // user task
        let task = self.tasks.borrow().get(name).cloned();
        if let Some(t) = task {
            let mut vals = Vec::new();
            for a in args {
                vals.push(self.eval(a, env)?);
            }
            let mut kvs = Vec::new();
            for (k, e) in kwargs {
                kvs.push((k.clone(), self.eval(e, env)?));
            }
            return self.call_task(&t, &vals, &kvs, env, line);
        }

        // python bridge call of a bound name
        #[cfg(feature = "bridge")]
        if let Some(_b) = &self.bridge {
            if let Some(v) = self.globals.borrow().get(name).cloned() {
            if matches!(v, Value::Py(_)) {
                let mut vals = Vec::new();
                for a in args {
                    vals.push(self.eval(a, env)?);
                }
                return self.call_py(&v, &vals, line);
            }
        }
        }

        Err(rt(format!("The task '{}' has not been defined", name), line)
            .with_code("E2001", Some("Define it with 'define a task called ...'")))
    }

    pub fn call_task(
        &self,
        task: &Rc<TaskDef>,
        args: &[Value],
        kwargs: &[(String, Value)],
        _caller_env: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        let mut local: Vars = HashMap::new();
        let mut pos = 0usize;
        for (pname, default) in &task.params {
            if pos < args.len() {
                local.insert(pname.clone(), args[pos].clone());
                pos += 1;
            } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == pname) {
                local.insert(pname.clone(), v.clone());
            } else if let Some(d) = default {
                let dv = {
                    let g = self.globals.borrow();
                    let mut genv: Vars = g.clone();
                    self.eval(d, &mut genv)?
                };
                local.insert(pname.clone(), dv);
            } else {
                return Err(rt(format!("Missing argument for parameter '{}'", pname), line));
            }
        }
        if args.len() > task.params.len() {
            return Err(rt(format!(
                "Too many arguments: expected at most {}, got {}",
                task.params.len(), args.len()), line));
        }
        self.task_stack.borrow_mut().push((task.name.clone(), line));
        self.scope_depth.set(self.scope_depth.get() + 1);
        let result = self.run_block(&task.body, &mut local);
        self.scope_depth.set(self.scope_depth.get() - 1);
        self.task_stack.borrow_mut().pop();
        match result {
            Ok(_) => {
                let taken = self.return_slot.borrow_mut().take();
                match taken {
                    Some(v) => Ok(v),
                    None => Ok(Value::Nothing),
                }
            }
            Err(e) if e.code == RET => {
                let taken = self.return_slot.borrow_mut().take();
                Ok(taken.unwrap_or(Value::Nothing))
            }
            Err(mut e) => {
                if e.call_stack.len() < 50 {
                    e.call_stack.push((task.name.clone(), line));
                }
                Err(e)
            }
        }
    }

    fn call_in_module(
        &self,
        module: &Rc<SeplModule>,
        name: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
        env: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        let task = module.tasks.borrow().get(name).cloned();
        let task = task.ok_or_else(|| {
            rt(format!("The module '{}' has no task '{}'", module.name, name), line)
                .with_code("E2001", None)
        })?;
        // evaluate args in the CALLER's env, then run in the module's globals
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.eval(a, env)?);
        }
        let mut kvs = Vec::new();
        for (k, v) in kwargs {
            kvs.push((k.clone(), self.eval(v, env)?));
        }
        let mut menv: Vars = module.globals.borrow().clone();
        let result = self.call_task_with_locals(&task, &vals, &kvs, &mut menv, line)?;
        module.globals.replace(menv);
        Ok(result)
    }

    fn call_task_with_locals(
        &self,
        task: &Rc<TaskDef>,
        args: &[Value],
        kwargs: &[(String, Value)],
        local: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        let mut pos = 0usize;
        for (pname, default) in &task.params {
            if pos < args.len() {
                local.insert(pname.clone(), args[pos].clone());
                pos += 1;
            } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == pname) {
                local.insert(pname.clone(), v.clone());
            } else if let Some(d) = default {
                let dv = {
                    let g = self.globals.borrow();
                    let mut genv: Vars = g.clone();
                    self.eval(d, &mut genv)?
                };
                local.insert(pname.clone(), dv);
            } else {
                return Err(rt(format!("Missing argument for parameter '{}'", pname), line));
            }
        }
        self.task_stack.borrow_mut().push((task.name.clone(), line));
        self.scope_depth.set(self.scope_depth.get() + 1);
        let result = self.run_block(&task.body, local);
        self.scope_depth.set(self.scope_depth.get() - 1);
        self.task_stack.borrow_mut().pop();
        match result {
            Ok(_) => Ok(self.return_slot.borrow_mut().take().unwrap_or(Value::Nothing)),
            Err(e) if e.code == RET => {
                Ok(self.return_slot.borrow_mut().take().unwrap_or(Value::Nothing))
            }
            Err(mut e) => {
                if e.call_stack.len() < 50 {
                    e.call_stack.push((task.name.clone(), line));
                }
                Err(e)
            }
        }
    }

    pub fn call_method(
        &self,
        target: &Value,
        attr: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
        env: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.eval(a, env)?);
        }
        let mut kvs = Vec::new();
        for (k, v) in kwargs {
            kvs.push((k.clone(), self.eval(v, env)?));
        }
        self.call_method_values(target, attr, &vals, &kvs, env, line)
    }

    pub(crate) fn call_method_values(
        &self,
        target: &Value,
        attr: &str,
        args: &[Value],
        kwargs: &[(String, Value)],
        env: &mut Vars,
        line: usize,
    ) -> PResult<Value> {
        match target {
            Value::Object(obj) => {
                let method = obj.methods.iter().find(|m| m.name == attr).cloned();
                let inherited = obj.parent.as_ref().and_then(|parent| {
                    parent.methods.iter().find(|m| m.name == attr).cloned()
                });
                let method = method.or_else(|| inherited.map(Rc::new));
                let method = match method {
                    Some(m) => m,
                    None => return Err(rt(
                        format!("The object has no task '{}'", attr), line)
                        .with_code("E2001", None)),
                };

                // method env: properties + locals
                let mut local: Vars = obj.properties.borrow().clone();
                for (k, v) in self.globals.borrow().iter() {
                    local.entry(k.clone()).or_insert_with(|| v.clone());
                }
                self.call_task_with_locals(&method, args, kwargs, &mut local, line)
            }
            Value::Module(m) => {
                let aexprs: Vec<Expr> = Vec::new();
                let _ = &aexprs;
                // rebuild value args as literals for call_in_module
                let mut lits = Vec::new();
                for a in args {
                    lits.push(value_literal(a));
                }
                let mut kwls = Vec::new();
                for (k, val) in kwargs {
                    kwls.push((k.clone(), value_literal(val)));
                }
                self.call_in_module(m, attr, &lits, &kwls, env, line)
            }
                .or_else(|_| {
                    Err(rt(format!("The module '{}' has no task '{}'", m.name, attr), line)
                        .with_code("E2001", None))
                }),
            #[cfg(feature = "bridge")]
            Value::Py(p) => {
                let b = self.bridge.as_ref().ok_or_else(|| {
                    rt("Python is not available", line).with_code("E2001", None)
                })?;
                b.call(&Value::Py(p.clone()), attr, args, line)
            }
            _ => Err(rt(format!("'{}' has no task '{}'", target.to_text(), attr), line)
                .with_code("E2001", None)),
        }
    }

    pub fn get_attr(&self, target: &Value, attr: &str, line: usize) -> PResult<Value> {
        match target {
            Value::Object(o) => o
                .properties
                .borrow()
                .get(attr)
                .cloned()
                .ok_or_else(|| {
                    rt(format!("The object has no property '{}'", attr), line)
                        .with_code("E2000", None)
                }),
            Value::Module(m) => m
                .globals
                .borrow()
                .get(attr)
                .cloned()
                .ok_or_else(|| {
                    rt(format!("The module '{}' has no '{}'", m.name, attr), line)
                        .with_code("E2000", None)
                }),
            Value::Dict(d) => {
                let key = Value::Str(attr.to_string());
                for (k, v) in d.borrow().iter() {
                    if values_eq_pub(k, &key) {
                        return Ok(v.clone());
                    }
                }
                if attr == "isEmpty" {
                    return Ok(Value::Bool(d.borrow().is_empty()));
                }
                if attr == "count" {
                    return Ok(Value::Int(d.borrow().len() as i64));
                }
                Err(rt(format!("The dictionary has no key '{}'", attr), line)
                    .with_code("E2000", None))
            }
            Value::List(l) => match attr {
                "count" => Ok(Value::Int(l.borrow().len() as i64)),
                "isEmpty" => Ok(Value::Bool(l.borrow().is_empty())),
                "first" => Ok(l.borrow().first().cloned().unwrap_or(Value::Nothing)),
                "last" => Ok(l.borrow().last().cloned().unwrap_or(Value::Nothing)),
                _ => Err(rt(format!("A list has no property '{}'", attr), line)
                    .with_code("E2000", Some("Use count, first, last or isEmpty"))),
            },
            #[cfg(feature = "bridge")]
            Value::Py(p) => {
                let b = self.bridge.as_ref().ok_or_else(|| {
                    rt("Python is not available", line).with_code("E2001", None)
                })?;
                b.get_attr(&Value::Py(p.clone()), attr, line)
            }
            _ => Err(rt(format!("'{}' has no properties", target.to_text()), line)
                .with_code("E2000", None)),
        }
    }

    #[cfg(feature = "bridge")]
    pub fn call_py(
        &self,
        target: &Value,
        args: &[Value],
        line: usize,
    ) -> PResult<Value> {
        if let Value::Py(p) = target {
            let b = self.bridge.as_ref().ok_or_else(|| {
                rt("Python is not available", line).with_code("E2001", None)
            })?;
            b.call_value(&Value::Py(p.clone()), args, line)
        } else {
            unreachable!()
        }
    }
}

pub(crate) fn value_literal(v: &Value) -> Expr {
    match v {
        Value::Int(i) => Expr::Num(*i as f64, 0),
        Value::Float(f) => Expr::Num(*f, 0),
        Value::Str(s) => Expr::Str(s.clone(), 0),
        Value::Bool(b) => Expr::Bool(*b, 0),
        Value::List(l) => Expr::List(
            l.borrow().iter().map(value_literal).collect(), 0),
        Value::Dict(d) => Expr::Dict(
            d.borrow().iter().map(|(k, v)| (value_literal(k), value_literal(v))).collect(), 0),
        _ => Expr::Nothing(0),
    }
}

pub fn is_sepl_error(e: &SeplError) -> bool {
    e.code.starts_with('E') && e.code.len() >= 5
}

pub fn values_eq_pub(a: &Value, b: &Value) -> bool {
    value::values_eq(a, b)
}

pub(crate) fn values_cmp(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
        _ => a.to_text().cmp(&b.to_text()),
    }
}

fn ansi_code(color: &str) -> Option<&str> {
    match color {
        "black" => Some("30"),
        "red" => Some("31"),
        "green" => Some("32"),
        "yellow" => Some("33"),
        "blue" => Some("34"),
        "magenta" => Some("35"),
        "cyan" => Some("36"),
        "white" => Some("37"),
        "gray" | "brightblack" => Some("90"),
        "brightred" => Some("91"),
        "brightgreen" => Some("92"),
        "brightyellow" => Some("93"),
        "brightblue" => Some("94"),
        "brightmagenta" => Some("95"),
        "brightcyan" => Some("96"),
        "brightwhite" => Some("97"),
        _ => None,
    }
}

fn sqlite_value(v: &Value) -> rusqlite::types::Value {
    match v {
        Value::Int(i) => rusqlite::types::Value::Integer(*i),
        Value::Float(f) => rusqlite::types::Value::Real(*f),
        Value::Str(s) => rusqlite::types::Value::Text(s.clone()),
        Value::Bool(b) => rusqlite::types::Value::Integer(if *b { 1 } else { 0 }),
        _ => rusqlite::types::Value::Null,
    }
}

fn params_from(values: &[Value]) -> impl rusqlite::Params + '_ {
    let owned: Vec<rusqlite::types::Value> = values.iter().map(sqlite_value).collect();
    rusqlite::params_from_iter(owned)
}

fn read_rows(
    conn: &Rc<RefCell<rusqlite::Connection>>,
    sql: &str,
    values: &[Value],
    line: usize,
) -> PResult<Vec<Value>> {
    let guard = conn.borrow_mut();
    let mut stmt = guard.prepare(sql).map_err(|e| db_err(e, line))?;
    let col_names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mut rows = stmt.query(params_from(values)).map_err(|e| db_err(e, line))?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(|e| db_err(e, line))? {
        let mut drow = Vec::new();
        for (i, name) in col_names.iter().enumerate() {
            let v: Value = match row.get_ref(i).map_err(|e| db_err(e, line))? {
                rusqlite::types::ValueRef::Null => Value::Nothing,
                rusqlite::types::ValueRef::Integer(i) => Value::Int(i),
                rusqlite::types::ValueRef::Real(f) => Value::Float(f),
                rusqlite::types::ValueRef::Text(t) => {
                    Value::Str(String::from_utf8_lossy(t).to_string())
                }
                rusqlite::types::ValueRef::Blob(_) => Value::Nothing,
            };
            drow.push((Value::Str(name.clone()), v));
        }
        out.push(Value::dict(drow));
    }
    Ok(out)
}

pub fn ast_err(e: sepl_ast::SeplError) -> SeplError {
    match e {
        sepl_ast::SeplError::Parse { message, line, col, correction } => {
            let mut se = SeplError::runtime(message, line);
            se.code = "E1000".into();
            se.col = col;
            se.correction = correction;
            se
        }
    }
}

thread_local! {
    /// Interpreters of programs launched via runProgram/runBytecode whose GUI
    /// windows may outlive the call; a GUI backend dispatches their event
    /// handlers through this registry.
    static ALIVE_INTERPRETERS: RefCell<Vec<Rc<Interpreter>>> = const { RefCell::new(Vec::new()) };
    static ID_COUNTER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Keep a nested program's interpreter alive while its GUI windows exist.
pub fn keep_interpreter_alive(interp: Rc<Interpreter>) {
    ALIVE_INTERPRETERS.with(|a| a.borrow_mut().push(interp));
}

/// Drop every kept-alive interpreter except the given ids; a GUI backend calls
/// this after a window tree closes.
pub fn release_interpreters_except(keep: &[usize]) {
    ALIVE_INTERPRETERS.with(|a| {
        a.borrow_mut().retain(|i| {
            let id = i.id.get();
            id != 0 && keep.contains(&id)
        })
    });
}

/// Stable identity for an interpreter (assigned on first use).
pub fn interpreter_id(interp: &Interpreter) -> usize {
    let existing = interp.id.get();
    if existing != 0 {
        return existing;
    }
    let n = ID_COUNTER.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    interp.id.set(n);
    n
}

/// Look up a kept-alive interpreter by id (GUI event dispatch).
pub fn interpreter_by_id(id: usize) -> Option<Rc<Interpreter>> {
    ALIVE_INTERPRETERS.with(|a| {
        a.borrow().iter().find(|i| i.id.get() == id).cloned()
    })
}
