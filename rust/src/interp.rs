//! The SEPL console interpreter: environments, control flow, tasks,
//! classes, modules, file-backed databases and the mini SQL dialect.

use crate::ast::*;
use crate::builtins;
use crate::web::sessions;
use crate::value::{truthy, to_text, type_name, values_eq, Dict, SeplModule, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct SeplError {
    pub msg: String,
    pub line: usize,
    pub correction: String,
}

impl SeplError {
    pub fn runtime(msg: impl Into<String>) -> Self {
        SeplError { msg: msg.into(), line: 0, correction: String::new() }
    }
    pub fn with_correction(mut self, c: impl Into<String>) -> Self {
        self.correction = c.into();
        self
    }
    pub fn at(mut self, line: usize) -> Self {
        if self.line == 0 {
            self.line = line;
        }
        self
    }
    /// Same as `.at(line)` for call sites written on the error value itself.
    pub fn at_err(self, line: usize) -> Self {
        self.at(line)
    }
}

pub struct Environment {
    pub vars: HashMap<String, Value>,
    pub parent: Option<Rc<RefCell<Environment>>>,
}

pub fn say_out(
    text: &str,
    color: Option<&str>,
    _buf: &mut Vec<String>,
    newline: bool,
    _env: &Env,
    _interp: &mut Interp,
    _line: usize,
) -> Result<(), SeplError> {
    let end = if newline { "\n" } else { "" };
    match color.and_then(ansi_color_name) {
        Some(code) => print!("\x1b[{}m{}\x1b[0m{}", code, text, end),
        None => print!("{}{}", text, end),
    }
    let _ = std::io::Write::flush(&mut std::io::stdout());
    Ok(())
}

fn ansi_color_name(name: &str) -> Option<u8> {
    builtins::ansi_color(name)
}

pub type Env = Rc<RefCell<Environment>>;

pub struct Database {
    pub path: PathBuf,
    pub tables: HashMap<String, Table>,
#[allow(dead_code)]
    pub current: bool,
}

pub struct Table {
    pub columns: Vec<(String, String, bool)>,
    pub rows: Vec<BTreeMap<String, Value>>,
}

pub struct PageState {
    pub title: String,
    pub body: String,
    pub redirect: Option<String>,
    pub done: bool,
    pub form_open: bool,
    pub content_type: Option<String>,
    pub status: Option<u16>,
    pub extra_headers: Vec<(String, String)>,
    pub file_out: Option<(Vec<u8>, String)>,
    pub layout: Option<String>,
    pub theme: Option<String>,
    pub appbar: String,
    pub userchip: String,
    pub sidebar: String,
    pub in_sidebar: bool,
    pub stat_index: usize,
}

#[derive(Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub post: Vec<(String, String)>,
    pub cookies: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
    pub files: Vec<(String, String, Vec<u8>)>,
    pub pieces: Vec<String>,
    pub remote: String,
    pub raw_body: String,
}

pub struct Interp {
    pub globals: Env,
    pub modules: HashMap<String, Rc<SeplModule>>,
    pub databases: HashMap<String, Rc<RefCell<Database>>>,
    pub current_db: Option<String>,
    pub script_dir: PathBuf,
    pub base_dir: PathBuf,
    pub query_result: Value,
    pub exit_code: Option<i32>,
    pub page: Option<PageState>,
    pub request: Option<Request>,
    pub session_id: Option<String>,
    pub session_changed: bool,
    pub include_depth: usize,
    pub session_ttl: u64,
    pub error_message: String,
    pub error_line: usize,
    pub page_content: String,
}

pub enum Flow {
    Normal,
    Skip,
    Stop,
    Return(Value),
}

impl Interp {
    pub fn new(script_dir: PathBuf) -> Self {
        Interp {
            globals: Rc::new(RefCell::new(Environment { vars: HashMap::new(), parent: None })),
            modules: HashMap::new(),
            databases: HashMap::new(),
            current_db: None,
            script_dir,
            base_dir: PathBuf::from("."),
            query_result: Value::Nothing,
            exit_code: None,
            page: None,
            request: None,
            session_id: None,
            session_changed: false,
            include_depth: 0,
            session_ttl: 86400,
            error_message: String::new(),
            error_line: 0,
            page_content: String::new(),
        }
    }

    /// Turn on web-page mode for this request.
    pub fn begin_page(&mut self, req: Request) {
        self.session_id = sessions::session_from(&req);
        self.page = Some(PageState {
            title: String::new(),
            body: String::new(),
            redirect: None,
            done: false,
            form_open: false,
            content_type: None,
            status: None,
            extra_headers: Vec::new(),
            file_out: None,
            layout: None,
            theme: None,
            appbar: String::new(),
            userchip: String::new(),
            sidebar: String::new(),
            in_sidebar: false,
            stat_index: 0,
        });
        self.request = Some(req);
    }

    fn put_body(&mut self, html: String) {
        if let Some(p) = self.page.as_mut() {
            if p.in_sidebar {
                p.sidebar.push_str(&html);
                p.sidebar.push('\n');
            } else {
                p.body.push_str(&html);
                p.body.push('\n');
            }
        }
    }

    pub fn req_lookup(&mut self, source: &RequestSource, key: &str) -> Value {
        let req = match &self.request {
            Some(r) => r.clone(),
            None => return Value::Text(String::new()),
        };
        match source {
            RequestSource::Session => {
                return sessions::session_get(&self.base_dir, self.session_id.as_deref(), key)
            }
            RequestSource::Flash => {
                return sessions::flash_get(&self.base_dir, self.session_id.as_deref(), key)
            }
            RequestSource::Uploaded => {
                return self.save_uploaded(&req, key);
            }
            RequestSource::Setting => {
                return Value::Text(std::env::var(key).unwrap_or_default());
            }
            _ => {}
        }
        let pairs: &Vec<(String, String)> = match source {
            RequestSource::Query => &req.query,
            RequestSource::Posted => &req.post,
            RequestSource::Cookie => &req.cookies,
            RequestSource::Header => &req.headers,
            RequestSource::UploadedName => &vec![],
            _ => unreachable!(),
        };
        if matches!(source, RequestSource::UploadedName) {
            return Value::Text(
                req.files
                    .iter()
                    .find(|(f, _, _)| f == key)
                    .map(|(_, n, _)| n.clone())
                    .unwrap_or_default(),
            );
        }
        Value::Text(
            pairs
                .iter()
                .find(|(k, _)| {
                    if matches!(source, RequestSource::Header) {
                        k.eq_ignore_ascii_case(key)
                    } else {
                        k == key
                    }
                })
                .map(|(_, v)| v.clone())
                .unwrap_or_default(),
        )
    }

    /// Save an uploaded file into `uploads/` next to the pages and return
    /// the path it landed at (as the page can reference it, e.g. in an img).
    fn save_uploaded(&mut self, req: &Request, field: &str) -> Value {
        let (_, filename, data) = match req.files.iter().find(|(f, _, _)| f == field) {
            Some(x) => x.clone(),
            None => return Value::Text(String::new()),
        };
        let dir = self.base_dir.join("uploads");
        let _ = std::fs::create_dir_all(&dir);
        let safe: String = filename
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.is_empty() { "upload.bin".to_string() } else { safe };
        let mut name = safe.clone();
        let mut n = 1usize;
        while dir.join(&name).exists() {
            match safe.rsplit_once('.') {
                Some((stem, ext)) if !stem.is_empty() => {
                    name = format!("{}-{}.{}", stem, n, ext);
                }
                _ => {
                    name = format!("{}-{}", safe, n);
                }
            }
            n += 1;
        }
        let full = dir.join(&name);
        if std::fs::write(&full, data).is_err() {
            return Value::Text(String::new());
        }
        Value::Text(format!("uploads/{}", name))
    }

    pub fn run(&mut self, stmts: &[Stmt]) -> Result<(), SeplError> {
        for s in stmts {
            let flow = self.exec(s, self.globals.clone())?;
            if self.exit_code.is_some() {
                break;
            }
            if self.page.as_ref().map(|p| p.done).unwrap_or(false) {
                break;
            }
            if matches!(flow, Flow::Stop) {
                break;
            }
        }
        Ok(())
    }

    pub fn env_get_pub(env: &Env, name: &str) -> Option<Value> {
        Self::env_get(env, name)
    }

    pub fn env_set_pub(env: &Env, name: &str, value: Value) {
        Self::env_set(env, name, value);
    }

    pub(crate) fn env_get(env: &Env, name: &str) -> Option<Value> {
        let mut cur = Some(env.clone());
        while let Some(e) = cur {
            if let Some(v) = e.borrow().vars.get(name) {
                return Some(v.clone());
            }
            cur = e.borrow().parent.clone();
        }
        None
    }

    fn env_set(env: &Env, name: &str, value: Value) {
        let mut cur = Some(env.clone());
        while let Some(e) = cur {
            if e.borrow().vars.contains_key(name) {
                e.borrow_mut().vars.insert(name.to_string(), value);
                return;
            }
            let parent = e.borrow().parent.clone();
            cur = parent;
        }
        env.borrow_mut().vars.insert(name.to_string(), value);
    }

    pub fn exec_block(&mut self, body: &[Stmt], env: &Env) -> Result<Flow, SeplError> {
        for s in body {
            match self.exec(s, env.clone())? {
                Flow::Normal => {}
                other => return Ok(other),
            }
            if self.exit_code.is_some() {
                return Ok(Flow::Stop);
            }
        }
        Ok(Flow::Normal)
    }

    pub fn exec(&mut self, stmt: &Stmt, env: Env) -> Result<Flow, SeplError> {
        match stmt {
            Stmt::Program(name, _) => {
                Self::env_set(&env, "__program__", Value::Text(name.clone()));
                Ok(Flow::Normal)
            }
            Stmt::Assign { name, value, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                Self::env_set(&env, name, v);
                Ok(Flow::Normal)
            }
            Stmt::AttrAssign { obj, prop, value, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let target = Self::env_get(&env, obj)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", obj)).at_err(*line))?;
                match target {
                    Value::Object(o) => {
                        o.borrow_mut().props.insert(prop.clone(), v);
                    }
                    Value::Dict(d) => {
                        d.borrow_mut().set(Value::Text(prop.clone()), v);
                    }
                    other => {
                        return Err(SeplError::runtime(format!(
                            "Cannot set a property on {}",
                            type_name(&other)
                        )).at_err(*line))
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Say { value, color, color_expr, ending, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let mut text = to_text(&v);
                let ansi: Option<u8> = if let Some(c) = color {
                    color_code(c)
                } else if let Some(ce) = color_expr {
                    let cv = self.eval(ce, env.clone()).at_err(*line)?;
                    let name = to_text(&cv);
                    Some(color_code(&name).ok_or_else(|| {
                        SeplError::runtime(format!("'{}' is not a color name", name)).at_err(*line)
                    })?)
                } else {
                    None
                };
                if self.page.is_some() {
                    self.put_body(format!("<p>{}</p>", crate::web::html_escape(&text)));
                    return Ok(Flow::Normal);
                }
                let end = match ending {
                    Some(e) => to_text(&self.eval(e, env.clone()).at_err(*line)?),
                    None => "\n".to_string(),
                };
                match ansi {
                    Some(code) => print!("\x1b[{}m{}\x1b[0m{}", code, text, end),
                    None => {
                        text.push_str(&end);
                        print!("{}", text);
                    }
                }
                let _ = std::io::stdout().flush();
                Ok(Flow::Normal)
            }
            Stmt::Cls(_) => {
                print!("\x1b[2J\x1b[H");
                let _ = std::io::stdout().flush();
                Ok(Flow::Normal)
            }
            Stmt::If { branches, otherwise, .. } => {
                for (cond, body) in branches {
                    let c = self.eval(cond, env.clone()).at_err(0)?;
                    if truthy(&c) {
                        return self.exec_block(body, &env);
                    }
                }
                if let Some(ob) = otherwise {
                    return self.exec_block(ob, &env);
                }
                Ok(Flow::Normal)
            }
            Stmt::RepeatTimes { count, body, line } => {
                let n = self.eval(count, env.clone()).at_err(*line)?;
                let n = match n {
                    Value::Int(i) => i,
                    Value::Float(f) => f as i128,
                    other => {
                        return Err(SeplError::runtime(format!(
                            "'repeat' needs a number of times, not {}",
                            type_name(&other)
                        )).at_err(*line))
                    }
                };
                for _ in 0..n.max(0) {
                    match self.exec_block(body, &env)? {
                        Flow::Normal => {}
                        Flow::Skip => continue,
                        Flow::Stop => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::RepeatWhile { cond, body, .. } => {
                loop {
                    let c = self.eval(cond, env.clone())?;
                    if !truthy(&c) {
                        break;
                    }
                    match self.exec_block(body, &env)? {
                        Flow::Normal => {}
                        Flow::Skip => continue,
                        Flow::Stop => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::RepeatUntil { cond, body, .. } => {
                loop {
                    match self.exec_block(body, &env)? {
                        Flow::Normal => {}
                        Flow::Skip => {}
                        Flow::Stop => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                    let c = self.eval(cond, env.clone())?;
                    if truthy(&c) {
                        break;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::ForEach { var, coll, body, line } => {
                let c = self.eval(coll, env.clone()).at_err(*line)?;
                let items: Vec<Value> = match &c {
                    Value::List(l) => l.borrow().clone(),
                    Value::Text(s) => {
                        s.chars().map(|ch| Value::Text(ch.to_string())).collect()
                    }
                    Value::Dict(d) => d.borrow().entries.iter().map(|(k, _)| k.clone()).collect(),
                    other => {
                        return Err(SeplError::runtime(format!(
                            "for each needs a list, text or dictionary, not {}",
                            type_name(&other)
                        )).at_err(*line))
                    }
                };
                for item in items {
                    Self::env_set(&env, var, item);
                    match self.exec_block(body, &env)? {
                        Flow::Normal => {}
                        Flow::Skip => continue,
                        Flow::Stop => break,
                        Flow::Return(v) => return Ok(Flow::Return(v)),
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Skip(_) => Ok(Flow::Skip),
            Stmt::StopLoop(_) => Ok(Flow::Stop),
            Stmt::Task(td) => {
                Self::env_set(&env, &td.name, Value::Task(Rc::new(td.clone())));
                Ok(Flow::Normal)
            }
            Stmt::Class(cd) => {
                Self::env_set(&env, &cd.name, Value::Class(Rc::new(cd.clone())));
                Ok(Flow::Normal)
            }
            Stmt::Return { value, line } => {
                let v = match value {
                    Some(e) => self.eval(e, env.clone()).at_err(*line)?,
                    None => Value::Nothing,
                };
                Ok(Flow::Return(v))
            }
            Stmt::CallExprStmt { expr, line } => {
                self.eval(expr, env.clone()).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::ListCreate { name, .. } => {
                Self::env_set(&env, name, Value::List(Rc::new(RefCell::new(Vec::new()))));
                Ok(Flow::Normal)
            }
            Stmt::DictCreate { name, .. } => {
                Self::env_set(&env, name, Value::Dict(Rc::new(RefCell::new(Dict::new()))));
                Ok(Flow::Normal)
            }
            Stmt::ListAdd { value, target, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let lst = Self::env_get(&env, target).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line)
                })?;
                match lst {
                    Value::List(l) => {
                        l.borrow_mut().push(v);
                        Ok(Flow::Normal)
                    }
                    other => Err(SeplError::runtime(format!(
                        "Cannot add to {}",
                        type_name(&other)
                    )).at_err(*line)),
                }
            }
            Stmt::ListInsert { value, target, pos, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let lst = Self::env_get(&env, target)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line))?;
                if let Value::List(l) = lst {
                    let idx = match pos {
                        Some(p) => {
                            let pv = self.eval(&p, env.clone()).at_err(*line)?;
                            num_of(&pv).map_err(|e| e.at_err(*line))? as usize
                        }
                        None => 0,
                    };
                    let idx = idx.min(l.borrow().len());
                    l.borrow_mut().insert(idx, v);
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!(
                        "insert() needs a list named '{}'",
                        target
                    )).at_err(*line))
                }
            }
            Stmt::ListSetItem { list, index, value, line } => {
                let idx = self.eval(index, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let lst = Self::env_get(&env, list)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", list)).at_err(*line))?;
                if let Value::List(l) = lst {
                    let i = num_of(&idx).map_err(|e| e.at_err(*line))? as i128 - 1;
                    let len = l.borrow().len() as i128;
                    if i < 0 || i >= len {
                        return Err(SeplError::runtime(format!(
                            "Item {} is outside the list (it has {} items)",
                            i + 1,
                            len
                        )).at_err(*line));
                    }
                    l.borrow_mut()[i as usize] = v;
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a list", list)).at_err(*line))
                }
            }
            Stmt::ListRemove { value, index, target, line } => {
                let lst = Self::env_get(&env, target)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line))?;
                if let Value::List(l) = lst {
                    if let Some(v) = value {
                        let v = self.eval(v, env.clone()).at_err(*line)?;
                        let mut found = false;
                        l.borrow_mut().retain(|item| {
                            if !found && values_eq(item, &v) {
                                found = true;
                                false
                            } else {
                                true
                            }
                        });
                        if !found {
                            return Err(SeplError::runtime(format!(
                                "'{}' does not contain that item",
                                target
                            )).at_err(*line));
                        }
                    } else if let Some(ix) = index {
                        let i = self.eval(ix, env.clone()).at_err(*line)?;
                        let i = num_of(&i).map_err(|e| e.at_err(*line))? as i128 - 1;
                        let len = l.borrow().len() as i128;
                        if i < 0 || i >= len {
                            return Err(SeplError::runtime(format!(
                                "Row {} is outside the list (it has {} items)",
                                i + 1,
                                len
                            )).at_err(*line));
                        }
                        l.borrow_mut().remove(i as usize);
                    }
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a list", target)).at_err(*line))
                }
            }
            Stmt::ListClear { target, line } => {
                let lst = Self::env_get(&env, target)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line))?;
                if let Value::List(l) = lst {
                    l.borrow_mut().clear();
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a list", target)).at_err(*line))
                }
            }
            Stmt::ListSort { target, by_column, line } => {
                let lst = Self::env_get(&env, target)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line))?;
                let col = match by_column {
                    Some(c) => {
                        let cv = self.eval(c, env.clone()).at_err(*line)?;
                        Some(num_of(&cv).map_err(|e| e.at_err(*line))? as i128 - 1)
                    }
                    None => None,
                };
                if let Value::List(l) = lst {
                    let mut items = l.borrow().clone();
                    match col {
                        Some(ci) => items.sort_by(|a, b| match (a, b) {
                            (Value::Dict(da), Value::Dict(db)) => {
                                let av = da
                                    .borrow()
                                    .entries
                                    .get(ci as usize)
                                    .map(|(_, v)| v.clone())
                                    .unwrap_or(Value::Nothing);
                                let bv = db
                                    .borrow()
                                    .entries
                                    .get(ci as usize)
                                    .map(|(_, v)| v.clone())
                                    .unwrap_or(Value::Nothing);
                                compare_values(&av, &bv).unwrap_or(std::cmp::Ordering::Equal)
                            }
                            _ => std::cmp::Ordering::Equal,
                        }),
                        None => items.sort_by(|a, b| {
                            compare_values(a, b).unwrap_or(std::cmp::Ordering::Equal)
                        }),
                    }
                    *l.borrow_mut() = items;
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a list", target)).at_err(*line))
                }
            }
            Stmt::ListReverse { target, line } => {
                let lst = Self::env_get(&env, target)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", target)).at_err(*line))?;
                if let Value::List(l) = lst {
                    l.borrow_mut().reverse();
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a list", target)).at_err(*line))
                }
            }
            Stmt::DictSet { key, dict, value, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let d = Self::env_get(&env, dict)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line))?;
                if let Value::Dict(dv) = d {
                    dv.borrow_mut().set(crate::value::dict_key_value(&k), v);
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a dictionary", dict)).at_err(*line))
                }
            }
            Stmt::DictAddEntry { key, value, dict, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let d = Self::env_get(&env, dict)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line))?;
                if let Value::Dict(dv) = d {
                    dv.borrow_mut().set(crate::value::dict_key_value(&k), v);
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a dictionary", dict)).at_err(*line))
                }
            }
            Stmt::DictRemove { key, dict, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let d = Self::env_get(&env, dict)
                    .ok_or_else(|| SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line))?;
                if let Value::Dict(dv) = d {
                    dv.borrow_mut().remove(&crate::value::dict_key_value(&k));
                    Ok(Flow::Normal)
                } else {
                    Err(SeplError::runtime(format!("'{}' is not a dictionary", dict)).at_err(*line))
                }
            }
            Stmt::FileWrite { value, path, append, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let p = self.eval(path, env.clone()).at_err(*line)?;
                let p = PathBuf::from(to_text(&p));
                let content = to_text(&v);
                let result = if *append {
                    use std::fs::OpenOptions;
                    OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&p)
                        .and_then(|mut f| f.write_all(content.as_bytes()))
                } else {
                    std::fs::write(&p, content)
                };
                result
                    .map_err(|_| SeplError::runtime(format!("Cannot write the file '{}'", p.display())).at_err(*line))?;
                Ok(Flow::Normal)
            }
            Stmt::UseModule { name, line } => {
                self.load_module(name).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::ImportModule { name, alias, line } => {
                let m = builtins::python_module(name)
                    .map_err(|e| e.at_err(*line))?;
                let key = alias.clone().unwrap_or_else(|| name.clone());
                self.modules.insert(key.clone(), match &m {
                    Value::Module(mm) => mm.clone(),
                    _ => unreachable!(),
                });
                Self::env_set(&env, &key, m);
                Ok(Flow::Normal)
            }
            Stmt::FromImport { module, names, star, line } => {
                let m = builtins::python_module(module).map_err(|e| e.at_err(*line))?;
                if let Value::Module(mm) = &m {
                    if *star {
                        for (fname, fval) in &mm.values {
                            Self::env_set(&env, fname, fval.clone());
                        }
                        for fname in mm.tasks.keys() {
                            Self::env_set(
                                &env,
                                fname,
                                Value::Module(Rc::new(SeplModule {
                                    name: format!("{}.{}", mm.name, fname),
                                    tasks: {
                                        let mut t = BTreeMap::new();
                                        t.insert(
                                            fname.clone(),
                                            mm.tasks.get(fname).unwrap().clone(),
                                        );
                                        t
                                    },
                                    values: BTreeMap::new(),
                                })),
                            );
                        }
                    } else {
                        for (n, alias) in names {
                            let known = mm.tasks.contains_key(n)
                                || mm.values.contains_key(n)
                                || n == &mm.name;
                            if !known {
                                return Err(SeplError::runtime(format!(
                                    "The module '{}' does not have '{}'",
                                    module, n
                                )).at_err(*line));
                            }
                            let key = alias.clone().unwrap_or_else(|| n.clone());
                            if n == &mm.name {
                                Self::env_set(&env, &key, Value::Module(mm.clone()));
                                continue;
                            }
                            Self::env_set(
                                &env,
                                &key,
                                Value::Module(Rc::new(SeplModule {
                                    name: format!("{}.{}", mm.name, n),
                                    tasks: {
                                        let mut t = BTreeMap::new();
                                        if let Some(td) = mm.tasks.get(n) {
                                            t.insert(n.clone(), td.clone());
                                        }
                                        t
                                    },
                                    values: {
                                        let mut v = BTreeMap::new();
                                        if let Some(val) = mm.values.get(n) {
                                            v.insert(n.clone(), val.clone());
                                        }
                                        v
                                    },
                                })),
                            );
                        }
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::Try { body, handler_var, handler, line } => {
                let snapshot_env = env.clone();
                match self.exec_block(body, &env) {
                    Ok(_) => Ok(Flow::Normal),
                    Err(e) => {
                        let e = e.at_err(*line);
                        if let Some(var) = handler_var {
                            snapshot_env
                                .borrow_mut()
                                .vars
                                .insert(var.clone(), Value::Text(e.msg.clone()));
                        }
                        if handler.is_empty() {
                            return Ok(Flow::Normal);
                        }
                        self.exec_block(handler, &snapshot_env)
                    }
                }
            }
            Stmt::Raise { message, line } => {
                let m = self.eval(message, env.clone()).at_err(*line)?;
                Err(SeplError::runtime(to_text(&m)).at_err(*line))
            }
            Stmt::ObjectCreate { class, name, args, kwargs, line } => {
                let mut kw_vals: Vec<(String, Value)> = Vec::new();
                for (k, e) in kwargs {
                    let v = self.eval(e, env.clone()).at_err(*line)?;
                    kw_vals.push((k.clone(), v));
                }
                let mut arg_vals: Vec<Value> = Vec::with_capacity(args.len());
                for a in args {
                    arg_vals.push(self.eval(a, env.clone()).at_err(*line)?);
                }
                let cval = self.eval(&Expr::Ident(class.clone()), env.clone()).at_err(*line)?;
                let cd = match cval {
                    Value::Class(c) => c,
                    other => {
                        return Err(SeplError::runtime(format!(
                            "'{}' is not a class (it is a {})",
                            class,
                            type_name(&other)
                        )).at_err(*line))
                    }
                };
                let obj = self.instantiate(&cd, arg_vals, kw_vals, env.clone(), *line)?;
                Self::env_set(&env, name, Value::Object(obj));
                Ok(Flow::Normal)
            }
            Stmt::CreateTable { table, db, columns, line } => {
                self.db_create_table(table, db, columns).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::InsertRecord { table, db, fields, line } => {
                self.db_insert(table, db, fields, env.clone()).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::DeleteRecords { table, db, where_, line } => {
                self.db_delete(table, db, where_, env.clone()).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::UpdateRecords { table, db, sets, where_, line } => {
                self.db_update(table, db, sets, where_, env.clone()).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::AddColumn { table, db, name, ctype, line } => {
                let dbc = self.get_db(db).at_err(*line)?;
                {
                    let mut b = dbc.borrow_mut();
                    let t = b.tables.get_mut(table).ok_or_else(|| {
                        SeplError::runtime(format!(
                            "The database has no table called '{}'",
                            table
                        ))
                        .at_err(*line)
                    })?;
                    t.columns.push((name.clone(), ctype.clone(), false));
                    for row in t.rows.iter_mut() {
                        row.entry(name.clone()).or_insert(Value::Nothing);
                    }
                }
                self.save_db(&dbc).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::CloseDatabase { name, line } => {
                if let Some(db) = self.databases.remove(name) {
                    self.save_db(&db).at_err(*line)?;
                }
                Ok(Flow::Normal)
            }
            Stmt::PageTitle { value, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.title = to_text(&v);
                }
                Ok(Flow::Normal)
            }
            Stmt::PutPage { what, value, key, label, items, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime(
                        "page statements need the web runtime",
                    )
                    .with_correction("Run the program with: sepl --fcgi [port] pages/")
                    .at_err(*line));
                }
                let get = |i: &mut Self, e: &Option<Expr>| -> Result<String, SeplError> {
                    match e {
                        Some(e) => Ok(to_text(&i.eval(e, env.clone()).at_err(*line)?)),
                        None => Ok(String::new()),
                    }
                };
                let get_items =
                    |i: &mut Self, e: &Option<Expr>| -> Result<Vec<Value>, SeplError> {
                        match e {
                            Some(e) => {
                                let v = i.eval(e, env.clone()).at_err(*line)?;
                                match v {
                                    Value::List(l) => Ok(l.borrow().clone()),
                                    other => Err(SeplError::runtime(format!(
                                        "put a {} with needs a list, not {}",
                                        what,
                                        type_name(&other)
                                    ))
                                    .at_err(*line)),
                                }
                            }
                            None => Ok(vec![]),
                        }
                    };
                let esc = crate::web::html_escape;
                match what.as_str() {
                    "paragraph" => {
                        let text = get(self, value)?;
                        self.put_body(format!("<p>{}</p>", esc(&text)));
                    }
                    "heading" => {
                        let text = get(self, value)?;
                        let lvl = key.clone().unwrap_or_else(|| "2".into());
                        let lvl = match lvl.parse::<u8>() {
                            Ok(n) if (1..=6).contains(&n) => n,
                            _ => 2,
                        };
                        self.put_body(format!("<h{0}>{1}</h{0}>", lvl, esc(&text)));
                    }
                    "link" => {
                        let url = get(self, value)?;
                        let label = get(self, label)?;
                        let text = if label.is_empty() { url.clone() } else { label };
                        let here = self
                            .request
                            .as_ref()
                            .map(|r| r.path.clone())
                            .unwrap_or_default();
                        let active = self
                            .page
                            .as_ref()
                            .map(|p| p.in_sidebar)
                            .unwrap_or(false)
                            && url == here;
                        let class = if active { " class=\"active\"" } else { "" };
                        self.put_body(format!(
                            "<a href=\"{}\"{}>{}</a>",
                            esc(&url),
                            class,
                            esc(&text)
                        ));
                    }
                    "image" => {
                        let src = get(self, value)?;
                        let alt = get(self, label)?;
                        self.put_body(format!(
                            "<img src=\"{}\" alt=\"{}\">",
                            esc(&src),
                            esc(&alt)
                        ));
                    }
                    "list" => {
                        let entries = get_items(self, items)?;
                        let mut html = String::from("<ul>");
                        for it in &entries {
                            html.push_str(&format!("<li>{}</li>", esc(&to_text(it))));
                        }
                        html.push_str("</ul>");
                        self.put_body(html);
                    }
                    "table" => {
                        let rows = get_items(self, items)?;
                        let mut html = String::from("<table>");
                        for (ri, row) in rows.iter().enumerate() {
                            let cells: Vec<Value> = match row {
                                Value::List(l) => l.borrow().clone(),
                                other => vec![other.clone()],
                            };
                            html.push_str("<tr>");
                            for cell in &cells {
                                if ri == 0 {
                                    html.push_str(&format!("<th>{}</th>", table_cell(cell)));
                                } else {
                                    html.push_str(&format!("<td>{}</td>", table_cell(cell)));
                                }
                            }
                            html.push_str("</tr>");
                        }
                        html.push_str("</table>");
                        self.put_body(html);
                    }
                    "textbox" | "password" | "textarea" => {
                        let name = key.clone().unwrap_or_default();
                        let label = get(self, label)?;
                        let default_value = match items {
                            Some(e) => get(self, &Some(e.clone()))?,
                            None => String::new(),
                        };
                        let field_type = if what == "password" { "password" } else { "text" };
                        let control = if what == "textarea" {
                            format!(
                                "<textarea id=\"f-{0}\" name=\"{0}\">{1}</textarea>",
                                esc(&name),
                                esc(&default_value)
                            )
                        } else {
                            format!(
                                "<input type=\"{1}\" id=\"f-{0}\" name=\"{0}\" value=\"{2}\">",
                                esc(&name),
                                field_type,
                                esc(&default_value)
                            )
                        };
                        let html = if label.is_empty() {
                            format!("<div class=\"field\">{}</div>", control)
                        } else {
                            format!(
                                "<div class=\"field\"><label for=\"f-{0}\">{1}</label>{2}</div>",
                                esc(&name),
                                esc(&label),
                                control
                            )
                        };
                        self.put_body(html);
                    }
                    "datepicker" => {
                        let name = key.clone().unwrap_or_default();
                        let label = get(self, label)?;
                        let default_value = match items {
                            Some(e) => get(self, &Some(e.clone()))?,
                            None => String::new(),
                        };
                        let control = format!(
                            "<input type=\"date\" id=\"f-{0}\" name=\"{0}\" value=\"{1}\">",
                            esc(&name),
                            esc(&default_value)
                        );
                        let html = if label.is_empty() {
                            format!("<div class=\"field\">{}</div>", control)
                        } else {
                            format!(
                                "<div class=\"field\"><label for=\"f-{0}\">{1}</label>{2}</div>",
                                esc(&name),
                                esc(&label),
                                control
                            )
                        };
                        self.put_body(html);
                    }
                    "dropdown" => {
                        let name = key.clone().unwrap_or_default();
                        let entries = get_items(self, items)?;
                        let mut html = format!("<select id=\"f-{0}\" name=\"{0}\">", esc(&name));
                        for it in &entries {
                            html.push_str(&format!(
                                "<option>{}</option>",
                                esc(&to_text(it))
                            ));
                        }
                        html.push_str("</select>");
                        self.put_body(format!("<div class=\"field\">{}</div>", html));
                    }
                    "checkbox" => {
                        let name = key.clone().unwrap_or_default();
                        let label = get(self, label)?;
                        self.put_body(format!(
                            "<div class=\"field check\"><input type=\"checkbox\" id=\"f-{0}\" name=\"{0}\" value=\"1\"><label for=\"f-{0}\">{1}</label></div>",
                            esc(&name),
                            esc(&label)
                        ));
                    }
                    "submit" => {
                        let label = get(self, label)?;
                        let text = if label.is_empty() { "Go".to_string() } else { label };
                        self.put_body(format!(
                            "<div class=\"field\"><button type=\"submit\">{}</button></div>",
                            esc(&text)
                        ));
                    }
                    "submit-danger" | "submit-plain" => {
                        let label = get(self, label)?;
                        let text = if label.is_empty() { "Go".to_string() } else { label };
                        let class = if what == "submit-danger" { "btn-danger" } else { "btn-plain" };
                        self.put_body(format!(
                            "<div class=\"field\"><button type=\"submit\" class=\"{}\">{}</button></div>",
                            class,
                            esc(&text)
                        ));
                    }
                    "linkbtn" => {
                        let url = get(self, value)?;
                        let text = get(self, label)?;
                        self.put_body(format!(
                            "<a class=\"btn-link\" href=\"{}\">{}</a>",
                            esc(&url),
                            esc(&text)
                        ));
                    }
                    "badge" => {
                        let text = get(self, value)?;
                        let color = match items {
                            Some(e) => get(self, &Some(e.clone()))?,
                            None => String::new(),
                        };
                        let class = match color.as_str() {
                            "green" | "success" => "badge green",
                            "red" | "danger" => "badge red",
                            "amber" | "warning" => "badge amber",
                            "blue" | "info" => "badge blue",
                            _ => "badge",
                        };
                        self.put_body(format!("<span class=\"{}\">{}</span>", class, esc(&text)));
                    }
                    "progress" => {
                        let pct = get(self, value)?;
                        let n: f64 = pct.trim().parse().unwrap_or(0.0);
                        let clamped = n.clamp(0.0, 100.0);
                        let label = get(self, label)?;
                        let head = if label.is_empty() {
                            String::new()
                        } else {
                            format!("<div class=\"progress-label\">{}</div>", esc(&label))
                        };
                        self.put_body(format!(
                            "{}<div class=\"progress\"><div class=\"progress-fill\" style=\"width:{:.0}%\"></div></div>",
                            head, clamped
                        ));
                    }
                    "barchart" => {
                        let entries = get_items(self, items)?;
                        let mut nums: Vec<(String, f64)> = Vec::new();
                        for e in &entries {
                            let mut name = String::new();
                            let mut n = 0.0;
                            if let Value::Dict(d) = e {
                                let dict = d.borrow();
                                if let Some((_, v)) = dict
                                    .entries
                                    .iter()
                                    .find(|(k, _)| matches!(k, Value::Text(t) if t == "label"))
                                {
                                    name = to_text(v);
                                }
                                if let Some((_, v)) = dict
                                    .entries
                                    .iter()
                                    .find(|(k, _)| matches!(k, Value::Text(t) if t == "value"))
                                {
                                    n = match v {
                                        Value::Int(i) => *i as f64,
                                        Value::Float(f) => *f,
                                        other => to_text(other).trim().parse().unwrap_or(0.0),
                                    };
                                }
                            } else {
                                name = to_text(e);
                            }
                            nums.push((name, n));
                        }
                        let max = nums.iter().map(|(_, v)| *v).fold(0.0, f64::max);
                        let bars: Vec<String> = nums
                            .iter()
                            .map(|(name, v)| {
                                let h = if max > 0.0 { v / max * 100.0 } else { 0.0 };
                                format!(
                                    "<div class=\"bar-col\"><div class=\"bar-val\">{}</div><div class=\"bar\" style=\"height:{:.0}%\"></div><div class=\"bar-name\">{}</div></div>",
                                    esc(&format!("{}", v)),
                                    h,
                                    esc(name)
                                )
                            })
                            .collect();
                        self.put_body(format!("<div class=\"bars\">{}</div>", bars.join("")));
                    }
                    "emptystate" => {
                        let text = get(self, value)?;
                        self.put_body(format!(
                            "<div class=\"empty-state\"><div class=\"empty-icon\">◇</div><div>{}</div></div>",
                            esc(&text)
                        ));
                    }
                    "avatar" => {
                        let name = get(self, value)?;
                        let initials: String = name
                            .split_whitespace()
                            .filter_map(|w| w.chars().next())
                            .take(2)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .flat_map(|c| c.to_uppercase())
                            .collect();
                        let shown = if initials.is_empty() { "?".to_string() } else { initials };
                        self.put_body(format!(
                            "<span class=\"avatar\" title=\"{}\">{}</span>",
                            esc(&name),
                            esc(&shown)
                        ));
                    }
                    "pager" => {
                        let page = get(self, value)?;
                        let pages = get(self, label)?;
                        let url = match items {
                            Some(e) => get(self, &Some(e.clone()))?,
                            None => "?page=".to_string(),
                        };
                        let n: i64 = page.trim().parse().unwrap_or(1);
                        let total: i64 = pages.trim().parse().unwrap_or(1);
                        let link = |p: i64, text: &str, active: bool| {
                            if active {
                                format!("<span class=\"pg on\">{}</span>", text)
                            } else {
                                format!("<a class=\"pg\" href=\"{}{}\">{}</a>", esc(&url), p, esc(text))
                            }
                        };
                        let mut parts: Vec<String> = Vec::new();
                        if n > 1 {
                            parts.push(format!("<a class=\"pg\" href=\"{}{}\">‹</a>", esc(&url), n - 1));
                        }
                        let from = (n - 2).max(1);
                        let to = (n + 2).min(total);
                        if from > 1 {
                            parts.push(link(1, "1", false));
                            if from > 2 {
                                parts.push("<span class=\"pg gap\">…</span>".to_string());
                            }
                        }
                        for p in from..=to {
                            parts.push(link(p, &p.to_string(), p == n));
                        }
                        if to < total {
                            if to < total - 1 {
                                parts.push("<span class=\"pg gap\">…</span>".to_string());
                            }
                            parts.push(link(total, &total.to_string(), false));
                        }
                        if n < total {
                            parts.push(format!("<a class=\"pg\" href=\"{}{}\">›</a>", esc(&url), n + 1));
                        }
                        self.put_body(format!("<div class=\"pager\">{}</div>", parts.join("")));
                    }
                    "kvlist" => {
                        let source = match items {
                            Some(e) => self.eval(e, env.clone()).at_err(*line)?,
                            None => Value::Nothing,
                        };
                        let pairs: Vec<(Value, Value)> = match source {
                            Value::Dict(d) => d.borrow().entries.clone(),
                            Value::List(l) => l
                                .borrow()
                                .iter()
                                .filter_map(|it| match it {
                                    Value::Dict(d) => Some(d.borrow().entries.clone()),
                                    _ => None,
                                })
                                .flatten()
                                .collect(),
                            _ => Vec::new(),
                        };
                        let mut html = String::from("<dl class=\"kv\">");
                        for (k, v) in &pairs {
                            html.push_str(&format!(
                                "<dt>{}</dt><dd>{}</dd>",
                                esc(&to_text(k)),
                                esc(&to_text(v))
                            ));
                        }
                        html.push_str("</dl>");
                        self.put_body(html);
                    }
                    "filebox" => {
                        let name = key.clone().unwrap_or_default();
                        let label = get(self, label)?;
                        let control = format!(
                            "<input type=\"file\" id=\"f-{0}\" name=\"{0}\">",
                            esc(&name)
                        );
                        let html = if label.is_empty() {
                            format!("<div class=\"field\">{}</div>", control)
                        } else {
                            format!(
                                "<div class=\"field\"><label for=\"f-{0}\">{1}</label>{2}</div>",
                                esc(&name),
                                esc(&label),
                                control
                            )
                        };
                        self.put_body(html);
                    }
                    "raw" => {
                        let text = get(self, value)?;
                        if let Some(p) = self.page.as_mut() {
                            p.body.push_str(&text);
                            p.body.push('\n');
                        }
                    }
                    "emptyline" => {
                        self.put_body("<br>".to_string());
                    }
                    "appbar" => {
                        let text = get(self, value)?;
                        if let Some(p) = self.page.as_mut() {
                            p.appbar = text;
                        }
                    }
                    "userchip" => {
                        let text = get(self, value)?;
                        if let Some(p) = self.page.as_mut() {
                            p.userchip = text;
                        }
                    }
                    "subtitle" => {
                        let text = get(self, value)?;
                        self.put_body(format!("<p class=\"subtitle\">{}</p>", esc(&text)));
                    }
                    "stat" => {
                        let num = get(self, value)?;
                        let label = get(self, label)?;
                        let idx = self
                            .page
                            .as_ref()
                            .map(|p| p.stat_index)
                            .unwrap_or(0);
                        if let Some(p) = self.page.as_mut() {
                            p.stat_index += 1;
                        }
                        self.put_body(format!(
                            "<div class=\"stat stat-c{}\"><div class=\"stat-num\">{}</div><div class=\"stat-label\">{}</div></div>",
                            idx % 4,
                            esc(&num),
                            esc(&label)
                        ));
                    }
                    "breadcrumb" => {
                        let entries = get_items(self, items)?;
                        let parts: Vec<String> = entries
                            .iter()
                            .map(|e| format!("<span>{}</span>", esc(&to_text(e))))
                            .collect();
                        self.put_body(format!(
                            "<div class=\"crumbs\">{}</div>",
                            parts.join("<span class=\"sep\">›</span>")
                        ));
                    }
                    "notice" | "warning" | "errorbox" => {
                        let text = get(self, value)?;
                        let class = match what.as_str() {
                            "warning" => "warning",
                            "errorbox" => "error",
                            _ => "notice",
                        };
                        self.put_body(format!(
                            "<div class=\"{}\">{}</div>",
                            class,
                            esc(&text)
                        ));
                    }
                    other => {
                        return Err(SeplError::runtime(format!(
                            "SEPL cannot put a '{}' on the page",
                            other
                        ))
                        .at_err(*line))
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::StartForm { line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("page statements need the web runtime")
                        .at_err(*line));
                }
                let action = self
                    .request
                    .as_ref()
                    .map(|r| r.path.clone())
                    .unwrap_or_default();
                // every form carries the session's security token
                let base = self.base_dir.clone();
                let req = self.request.clone();
                let token = sessions::csrf_token(
                    &base,
                    &mut self.session_id,
                    req.as_ref(),
                    &mut self.session_changed,
                );
                {
                    let p = self.page.as_mut().unwrap();
                    p.form_open = true;
                    p.body
                        .push_str(&format!("<form method=\"post\" action=\"{}\" enctype=\"multipart/form-data\">\n", crate::web::html_escape(&action)));
                    p.body.push_str(&format!(
                        "<input type=\"hidden\" name=\"seplcsrf\" value=\"{}\">\n",
                        crate::web::html_escape(&token)
                    ));
                }
                Ok(Flow::Normal)
            }
            Stmt::EndForm { .. } => {
                if let Some(p) = self.page.as_mut() {
                    if p.form_open {
                        p.body.push_str("</form>\n");
                        p.form_open = false;
                    }
                }
                Ok(Flow::Normal)
            }
            Stmt::GoTo { url, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("'go to' needs the web runtime")
                        .at_err(*line));
                }
                let u = self.eval(url, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.redirect = Some(to_text(&u));
                    p.done = true;
                }
                Ok(Flow::Stop)
            }
            Stmt::SetSession { key, value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("the session needs the web runtime")
                        .at_err(*line));
                }
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let base = self.base_dir.clone();
                let req = self.request.clone();
                sessions::session_set(
                    &base,
                    &mut self.session_id,
                    req.as_ref(),
                    &mut self.session_changed,
                    self.session_ttl,
                    &to_text(&k),
                    &to_text(&v),
                );
                Ok(Flow::Normal)
            }
            Stmt::SetFlash { key, value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("the flash needs the web runtime")
                        .at_err(*line));
                }
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let base = self.base_dir.clone();
                let req = self.request.clone();
                sessions::flash_set(
                    &base,
                    &mut self.session_id,
                    req.as_ref(),
                    &mut self.session_changed,
                    self.session_ttl,
                    &to_text(&k),
                    &to_text(&v),
                );
                Ok(Flow::Normal)
            }
            Stmt::DestroySession { line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("the session needs the web runtime")
                        .at_err(*line));
                }
                let base = self.base_dir.clone();
                let current = self.session_id.clone();
                let req = self.request.clone();
                sessions::session_destroy(
                    &base,
                    current.as_deref(),
                    req.as_ref(),
                    &mut self.session_id,
                );
                self.session_changed = true;
                Ok(Flow::Normal)
            }
            Stmt::RenewSession { line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("the session needs the web runtime")
                        .at_err(*line));
                }
                let base = self.base_dir.clone();
                let req = self.request.clone();
                sessions::session_renew(
                    &base,
                    &mut self.session_id,
                    req.as_ref(),
                    &mut self.session_changed,
                );
                Ok(Flow::Normal)
            }
            Stmt::StartSidebar { line: _ } => {
                if let Some(p) = self.page.as_mut() {
                    p.in_sidebar = true;
                }
                Ok(Flow::Normal)
            }
            Stmt::EndSidebar { line: _ } => {
                if let Some(p) = self.page.as_mut() {
                    p.in_sidebar = false;
                }
                Ok(Flow::Normal)
            }
            Stmt::StartCard { title, line } => {
                let t = match title {
                    Some(e) => self.eval(e, env.clone()).at_err(*line)?,
                    None => Value::Text(String::new()),
                };
                let head = {
                    let text = to_text(&t);
                    if text.is_empty() {
                        String::new()
                    } else {
                        format!("<h3>{}</h3>", crate::web::html_escape(&text))
                    }
                };
                self.put_body(format!("<div class=\"card\">{}\n", head));
                Ok(Flow::Normal)
            }
            Stmt::EndCard { line: _ } => {
                if let Some(p) = self.page.as_mut() {
                    p.body.push_str("</div>\n");
                }
                Ok(Flow::Normal)
            }
            Stmt::RequireSignin { redirect, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime(
                        "require a signed-in visitor needs the web runtime",
                    )
                    .at_err(*line));
                }
                let base = self.base_dir.clone();
                let req = self.request.clone();
                let who = sessions::session_get(
                    &base,
                    self.session_id.as_deref(),
                    "user",
                );
                if matches!(who, Value::Text(t) if !t.is_empty()) {
                    Ok(Flow::Normal)
                } else {
                    let target = match redirect {
                        Some(e) => to_text(&self.eval(e, env.clone()).at_err(*line)?),
                        None => "/signin.se".to_string(),
                    };
                    let mut changed = self.session_changed;
                    sessions::flash_set(
                        &base,
                        &mut self.session_id,
                        req.as_ref(),
                        &mut changed,
                        self.session_ttl,
                        "warning",
                        "Please sign in first.",
                    );
                    self.session_changed = changed;
                    if let Some(p) = self.page.as_mut() {
                        p.redirect = Some(target);
                        p.done = true;
                    }
                    Ok(Flow::Stop)
                }
            }
            Stmt::PutPageContent { line: _ } => {
                self.put_body(self.page_content.clone());
                Ok(Flow::Normal)
            }
            Stmt::IncludePage { file, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime(
                        "put the page needs the web runtime",
                    )
                    .with_correction("Run the program with: sepl --fcgi [port] pages/")
                    .at_err(*line));
                }
                let f = self.eval(file, env.clone()).at_err(*line)?;
                let name = to_text(&f);
                let path = if std::path::Path::new(&name).is_absolute() {
                    PathBuf::from(&name)
                } else {
                    self.base_dir.join(&name)
                };
                if !path.starts_with(&self.base_dir) {
                    return Err(SeplError::runtime(format!(
                        "put the page cannot read '{}'",
                        name
                    ))
                    .at_err(*line));
                }
                if self.include_depth >= 20 {
                    return Err(SeplError::runtime(
                        "pages include each other too deeply",
                    )
                    .at_err(*line));
                }
                let src = std::fs::read_to_string(&path).map_err(|_| {
                    SeplError::runtime(format!("Cannot read the page '{}'", name))
                        .at_err(*line)
                })?;
                let stmts = crate::parser::parse_source(&src)
                    .map_err(|pe| SeplError { msg: pe.msg, line: pe.line, correction: pe.correction })?;
                self.include_depth += 1;
                let result = (|| -> Result<(), SeplError> {
                    for s in &stmts {
                        self.exec(s, env.clone())?;
                        if self.page.as_ref().map(|p| p.done).unwrap_or(false) {
                            break;
                        }
                    }
                    Ok(())
                })();
                self.include_depth -= 1;
                result?;
                Ok(Flow::Normal)
            }
            Stmt::SetTheme { value, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.theme = Some(to_text(&v).to_lowercase());
                }
                Ok(Flow::Normal)
            }
            Stmt::SetHeader { name, value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("set the header needs the web runtime")
                        .at_err(*line));
                }
                let n = self.eval(name, env.clone()).at_err(*line)?;
                let v = self.eval(value, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.extra_headers.push((to_text(&n), to_text(&v)));
                }
                Ok(Flow::Normal)
            }
            Stmt::SetLayout { value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("set the layout needs the web runtime")
                        .at_err(*line));
                }
                let v = self.eval(value, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.layout = Some(to_text(&v));
                }
                Ok(Flow::Normal)
            }
            Stmt::ResponseType { value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime(
                        "set the response type needs the web runtime",
                    )
                    .at_err(*line));
                }
                let v = self.eval(value, env.clone()).at_err(*line)?;
                if let Some(p) = self.page.as_mut() {
                    p.content_type = Some(to_text(&v));
                }
                Ok(Flow::Normal)
            }
            Stmt::ResponseCode { value, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime(
                        "set the response code needs the web runtime",
                    )
                    .at_err(*line));
                }
                let v = self.eval(value, env.clone()).at_err(*line)?;
                let code = num_of(&v).map_err(|e| e.at_err(*line))? as u16;
                if let Some(p) = self.page.as_mut() {
                    p.status = Some(code);
                }
                Ok(Flow::Normal)
            }
            Stmt::SendFile { path, line } => {
                if self.page.is_none() {
                    return Err(SeplError::runtime("send the file needs the web runtime")
                        .at_err(*line));
                }
                let pv = self.eval(path, env.clone()).at_err(*line)?;
                let name = to_text(&pv);
                let full = if std::path::Path::new(&name).is_absolute() {
                    PathBuf::from(&name)
                } else {
                    self.base_dir.join(&name)
                };
                if !full.starts_with(&self.base_dir) {
                    return Err(SeplError::runtime(format!(
                        "send the file cannot read '{}'",
                        name
                    ))
                    .at_err(*line));
                }
                let data = std::fs::read(&full).map_err(|_| {
                    SeplError::runtime(format!("Cannot read the file '{}'", name))
                        .at_err(*line)
                })?;
                let filename = full
                    .file_name()
                    .map(|f| f.to_string_lossy().to_string())
                    .unwrap_or_else(|| "download".into());
                if let Some(p) = self.page.as_mut() {
                    p.file_out = Some((data, filename));
                    p.done = true;
                }
                Ok(Flow::Stop)
            }
            Stmt::SessionLife { seconds, line } => {
                let v = self.eval(seconds, env.clone()).at_err(*line)?;
                let s = num_of(&v).map_err(|e| e.at_err(*line))?;
                self.session_ttl = (s.max(1.0)) as u64;
                let base = self.base_dir.clone();
                let req = self.request.clone();
                let mut sid = self.session_id.clone();
                if sid.is_none() {
                    sessions::session_set(
                        &base,
                        &mut sid,
                        req.as_ref(),
                        &mut self.session_changed,
                        self.session_ttl,
                        "__booted",
                        "1",
                    );
                    sessions::session_set_ttl(&base, sid.as_deref(), self.session_ttl);
                    self.session_id = sid;
                } else {
                    sessions::session_set_ttl(&base, sid.as_deref(), self.session_ttl);
                }
                Ok(Flow::Normal)
            }
            Stmt::Gui { what, line, .. } => Err(SeplError::runtime(format!(
                "'{}' needs a screen; this runtime cannot show a desktop GUI",
                gui_what(what)
            ))
            .with_correction("Run this program with the desktop or web runtime")
            .at_err(*line)),
            Stmt::RunEventLoop { line, .. } => Err(SeplError::runtime(
                "'run the event loop' needs a screen; the console runtime cannot show a GUI",
            )
            .with_correction("Run this program with the desktop or web runtime")
            .at_err(*line)),
            Stmt::CopyToClipboard { value, line } => {
                let _ = self.eval(value, env.clone()).at_err(*line)?;
                Ok(Flow::Normal)
            }
            Stmt::Exit { code, line } => {
                let c = match code {
                    Some(e) => {
                        let v = self.eval(e, env.clone()).at_err(*line)?;
                        num_of(&v).map_err(|er| er.at_err(*line))? as i32
                    }
                    None => 0,
                };
                self.exit_code = Some(c);
                Ok(Flow::Stop)
            }
        }
    }
}

fn gui_what(what: &str) -> String {
    match what {
        "window" => "create a window".to_string(),
        w if w.starts_with("ctl:") => format!("add a {}", &w[4..]),
        "setProp" | "setIts" | "setWinProp" => "set a widget property".to_string(),
        other => other.to_string(),
    }
}

fn color_code(name: &str) -> Option<u8> {
    builtins::ansi_color(name)
}

fn num_of(v: &Value) -> Result<f64, SeplError> {
    match v {
        Value::Int(i) => Ok(*i as f64),
        Value::Float(f) => Ok(*f),
        other => Err(SeplError::runtime(format!(
            "Expected a number, got {}",
            type_name(other)
        ))),
    }
}

pub fn compare_values(a: &Value, b: &Value) -> Result<std::cmp::Ordering, SeplError> {
    use std::cmp::Ordering;
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(x.cmp(y)),
        (Value::Text(x), Value::Text(y)) => Ok(x.cmp(y)),
        (Value::Bool(x), Value::Bool(y)) => Ok(x.cmp(y)),
        _ => {
            let an = num_of(a).ok();
            let bn = num_of(b).ok();
            match (an, bn) {
                (Some(x), Some(y)) => Ok(x.partial_cmp(&y).unwrap_or(Ordering::Equal)),
                _ => Err(SeplError::runtime(format!(
                    "Cannot compare {} with {}",
                    type_name(a),
                    type_name(b)
                ))),
            }
        }
    }
}

pub trait AtErr<T> {
    fn at_err(self, line: usize) -> Result<T, SeplError>;
}

impl<T> AtErr<T> for Result<T, SeplError> {
    fn at_err(self, line: usize) -> Result<T, SeplError> {
        self.map_err(|e| e.at(line))
    }
}

/// Render one table cell: a dict with "text"/"href"/"class" becomes a
/// link (a row button), anything else is escaped plain text.
fn table_cell(v: &Value) -> String {
    match v {
        Value::Dict(d) => {
            let text = d
                .borrow()
                .entries
                .iter()
                .find(|(k, _)| matches!(k, Value::Text(t) if t == "text"))
                .map(|(_, val)| to_text(val))
                .unwrap_or_default();
            let href = d
                .borrow()
                .entries
                .iter()
                .find(|(k, _)| matches!(k, Value::Text(t) if t == "href"))
                .map(|(_, val)| to_text(val));
            let class = d
                .borrow()
                .entries
                .iter()
                .find(|(k, _)| matches!(k, Value::Text(t) if t == "class"))
                .map(|(_, val)| to_text(val));
            match (href, class) {
                (Some(h), Some(cl)) => format!(
                    "<a class=\"{}\" href=\"{}\">{}</a>",
                    crate::web::html_escape(&cl),
                    crate::web::html_escape(&h),
                    crate::web::html_escape(&text)
                ),
                (Some(h), None) => format!(
                    "<a href=\"{}\">{}</a>",
                    crate::web::html_escape(&h),
                    crate::web::html_escape(&text)
                ),
                _ => crate::web::html_escape(&text),
            }
        }
        Value::List(items) => items
            .borrow()
            .iter()
            .map(table_cell)
            .collect::<Vec<_>>()
            .join(" "),
        other => crate::web::html_escape(&to_text(other)),
    }
}
