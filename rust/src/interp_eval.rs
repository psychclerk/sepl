//! Expression evaluation, calls, classes, modules and the file-backed
//! database for the SEPL console runtime.

use crate::ast::*;
use crate::ast::RequestInfo;
use crate::builtins;
use crate::interp::{compare_values, Database, Env, Interp, SeplError, Table};
use crate::value::{truthy, to_text, type_name, values_eq, Dict, ObjInstance, SeplModule, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::rc::Rc;

trait AtErr<T> {
    fn at_err(self, line: usize) -> Result<T, SeplError>;
}

impl<T> AtErr<T> for Result<T, SeplError> {
    fn at_err(self, line: usize) -> Result<T, SeplError> {
        self.map_err(|e| e.at(line))
    }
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

impl Interp {
    pub fn eval(&mut self, expr: &Expr, env: Env) -> Result<Value, SeplError> {
        match expr {
            Expr::Int(i) => Ok(Value::Int(*i)),
            Expr::Float(f) => Ok(Value::Float(*f)),
            Expr::Str(s) => Ok(Value::Text(s.clone())),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Nothing => Ok(Value::Nothing),
            Expr::List(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for it in items {
                    vals.push(self.eval(it, env.clone())?);
                }
                Ok(Value::List(Rc::new(RefCell::new(vals))))
            }
            Expr::Dict(items) => {
                let mut d = Dict::new();
                for (k, v) in items {
                    let kv = self.eval(k, env.clone())?;
                    let vv = self.eval(v, env.clone())?;
                    d.set(crate::value::dict_key_value(&kv), vv);
                }
                Ok(Value::Dict(Rc::new(RefCell::new(d))))
            }
            Expr::Ident(name) => match Interp::env_get_pub(&env, name) {
                Some(v) => Ok(v),
                None => Err(SeplError::runtime(format!("'{}' is not defined", name))
                    .with_correction("Give the variable a value first")),
            },
            Expr::BinOp(op, l, r, line) => {
                if op == "and" {
                    let lv = self.eval(l, env.clone())?;
                    return if truthy(&lv) {
                        self.eval(r, env)
                    } else {
                        Ok(lv)
                    };
                }
                if op == "or" {
                    let lv = self.eval(l, env.clone())?;
                    return if truthy(&lv) {
                        Ok(lv)
                    } else {
                        self.eval(r, env)
                    };
                }
                let lv = self.eval(l, env.clone()).at_err(*line)?;
                let rv = self.eval(r, env.clone()).at_err(*line)?;
                self.binop(op, &lv, &rv, *line)
            }
            Expr::UnaryOp(op, operand, line) => {
                let v = self.eval(operand, env.clone()).at_err(*line)?;
                if op == "not" {
                    return Ok(Value::Bool(!truthy(&v)));
                }
                match v {
                    Value::Int(i) => Ok(Value::Int(-i)),
                    Value::Float(f) => Ok(Value::Float(-f)),
                    other => Err(SeplError::runtime(format!(
                        "Cannot negate {}",
                        type_name(&other)
                    )).at_err(*line)),
                }
            }
            Expr::Call { name, args, kwargs, line } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a, env.clone()).at_err(*line)?);
                }
                self.call_function(name, vals, kwargs, env, *line)
            }
            Expr::MethodCall { obj, name, args, kwargs, line } => {
                let target = self.eval(obj, env.clone()).at_err(*line)?;
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a, env.clone()).at_err(*line)?);
                }
                self.call_method(&target, name, vals, kwargs, env, *line)
            }
            Expr::Attr { obj, name, line } => {
                let target = self.eval(obj, env.clone()).at_err(*line)?;
                self.attr(&target, name, &env, *line)
            }
            Expr::Index { obj, index, line } => {
                let target = self.eval(obj, env.clone()).at_err(*line)?;
                let idx = self.eval(index, env.clone()).at_err(*line)?;
                match &target {
                    Value::List(l) => {
                        let i = num_of(&idx).map_err(|e| e.at_err(*line))? as i128;
                        let lb = l.borrow();
                        let i = if i < 0 { lb.len() as i128 + i } else { i - 1 };
                        if i < 0 || i >= lb.len() as i128 {
                            return Err(SeplError::runtime(format!(
                                "Item {} is outside the list (it has {} items)",
                                i + 1,
                                lb.len()
                            )).at_err(*line));
                        }
                        Ok(lb[i as usize].clone())
                    }
                    Value::Dict(d) => match d.borrow().get(&idx) {
                        Some(v) => Ok(v.clone()),
                        None => Err(SeplError::runtime(format!(
                            "The dictionary has no key '{}'",
                            to_text(&idx)
                        )).at_err(*line)),
                    },
                    Value::Text(s) => {
                        let i = num_of(&idx).map_err(|e| e.at_err(*line))? as i128 - 1;
                        let chars: Vec<char> = s.chars().collect();
                        if i < 0 || i >= chars.len() as i128 {
                            return Err(SeplError::runtime("That character position is outside the text")
                                .at_err(*line));
                        }
                        Ok(Value::Text(chars[i as usize].to_string()))
                    }
                    other => Err(SeplError::runtime(format!(
                        "Cannot index {}",
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::Convert { value, target, line } => {
                let v = self.eval(value, env.clone()).at_err(*line)?;
                convert_value(&v, target).at_err(*line)
            }
            Expr::FileRead { path, line } => {
                let p = self.eval(path, env.clone()).at_err(*line)?;
                std::fs::read_to_string(to_text(&p))
                    .map(|s| Value::Text(s))
                    .map_err(|_| SeplError::runtime(format!(
                        "Cannot read the file '{}'",
                        to_text(&p)
                    )).at_err(*line))
            }
            Expr::FileExists { path, line } => {
                let p = match path.as_ref() {
                    Expr::Str(s) if s.is_empty() => None,
                    other => Some(self.eval(other, env.clone()).at_err(*line)?),
                };
                let exists = match p {
                    Some(p) => std::path::Path::new(&to_text(&p)).exists(),
                    None => false,
                };
                Ok(Value::Bool(exists))
            }
            Expr::DictGet { key, dict, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let d = Interp::env_get_pub(&env, dict).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line)
                })?;
                match &d {
                    Value::Dict(dv) => match dv.borrow().get(&crate::value::dict_key_value(&k)) {
                        Some(v) => Ok(v.clone()),
                        None => Err(SeplError::runtime(format!(
                            "The dictionary '{}' has no key '{}'",
                            dict,
                            to_text(&k)
                        )).at_err(*line)),
                    },
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a dictionary",
                        dict,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::DictContains { key, dict, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let d = Interp::env_get_pub(&env, dict).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line)
                })?;
                // sepl.py convention: contains reads the same on text
                // (a substring), lists (a member) and dictionaries (a key)
                match &d {
                    Value::Dict(dv) => Ok(Value::Bool(
                        dv.borrow().get(&crate::value::dict_key_value(&k)).is_some(),
                    )),
                    Value::Text(s) => Ok(Value::Bool(s.contains(&to_text(&k)))),
                    Value::List(l) => Ok(Value::Bool(
                        l.borrow().iter().any(|i| values_eq(i, &k)),
                    )),
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a dictionary",
                        dict,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::DictHasKey { key, dict, line } => {
                let k = self.eval(key, env.clone()).at_err(*line)?;
                let d = Interp::env_get_pub(&env, dict).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", dict)).at_err(*line)
                })?;
                match &d {
                    Value::Dict(dv) => Ok(Value::Bool(
                        dv.borrow().get(&crate::value::dict_key_value(&k)).is_some(),
                    )),
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a dictionary",
                        dict,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::ListAccess { list, index, line } => {
                let idx = self.eval(index, env.clone()).at_err(*line)?;
                let l = Interp::env_get_pub(&env, list).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", list)).at_err(*line)
                })?;
                match &l {
                    Value::List(lv) => {
                        let i = num_of(&idx).map_err(|e| e.at_err(*line))? as i128;
                        let lb = lv.borrow();
                        let i = if i < 0 { lb.len() as i128 + i } else { i - 1 };
                        if i < 0 || i >= lb.len() as i128 {
                            return Err(SeplError::runtime(format!(
                                "Item {} is outside the list (it has {} items)",
                                i + 1,
                                lb.len()
                            )).at_err(*line));
                        }
                        Ok(lb[i as usize].clone())
                    }
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a list",
                        list,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::ListFirst { target, line } => {
                let v = self.eval(target, env.clone()).at_err(*line)?;
                match &v {
                    Value::List(l) => {
                        let lb = l.borrow();
                        lb.first().cloned().ok_or_else(|| {
                            SeplError::runtime("first item of an empty list").at_err(*line)
                        })
                    }
                    other => Err(SeplError::runtime(format!(
                        "first needs a list, not {}",
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::ListLast { target, line } => {
                let v = self.eval(target, env.clone()).at_err(*line)?;
                match &v {
                    Value::List(l) => {
                        let lb = l.borrow();
                        lb.last().cloned().ok_or_else(|| {
                            SeplError::runtime("last item of an empty list").at_err(*line)
                        })
                    }
                    other => Err(SeplError::runtime(format!(
                        "last needs a list, not {}",
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::ListCount { target, line } => {
                let v = self.eval(target, env.clone()).at_err(*line)?;
                Ok(Value::Int(match &v {
                    Value::List(l) => l.borrow().len() as i128,
                    Value::Text(s) => s.chars().count() as i128,
                    Value::Dict(d) => d.borrow().entries.len() as i128,
                    other => {
                        return Err(SeplError::runtime(format!(
                            "number of items needs a list or dictionary, not {}",
                            type_name(other)
                        )).at_err(*line))
                    }
                }))
            }
            Expr::DictKeys { var, line } => {
                let d = Interp::env_get_pub(&env, var).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", var)).at_err(*line)
                })?;
                match &d {
                    Value::Dict(dv) => {
                        let keys: Vec<Value> =
                            dv.borrow().entries.iter().map(|(k, _)| k.clone()).collect();
                        Ok(Value::List(Rc::new(RefCell::new(keys))))
                    }
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a dictionary",
                        var,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::DictValues { var, line } => {
                let d = Interp::env_get_pub(&env, var).ok_or_else(|| {
                    SeplError::runtime(format!("'{}' is not defined", var)).at_err(*line)
                })?;
                match &d {
                    Value::Dict(dv) => {
                        let vals: Vec<Value> =
                            dv.borrow().entries.iter().map(|(_, v)| v.clone()).collect();
                        Ok(Value::List(Rc::new(RefCell::new(vals))))
                    }
                    other => Err(SeplError::runtime(format!(
                        "'{}' is a {}, not a dictionary",
                        var,
                        type_name(other)
                    )).at_err(*line)),
                }
            }
            Expr::TextIn { control, line } => Err(SeplError::runtime(format!(
                "'{}' is not a widget; the console runtime has no GUI",
                control
            )).at_err(*line)),
            Expr::ValueIn { control, line } | Expr::SelectionIn { control, line } => {
                Err(SeplError::runtime(format!(
                    "'{}' is not a widget; the console runtime has no GUI",
                    control
                )).at_err(*line))
            }
            Expr::OpenDatabase { path, line } => {
                let p = self.eval(path, env.clone()).at_err(*line)?;
                let path_str = to_text(&p);
                let _db = self.load_db(&path_str).at_err(*line)?;
                Ok(Value::Text(format!("<database {}>", path_str)))
            }
            Expr::FindAll { table, db, where_, line } => {
                let rows = self.db_find_all(table, db, where_.as_ref(), env.clone()).at_err(*line)?;
                Ok(rows)
            }
            Expr::QueryDb { db, sql, params, line } => {
                let sql_v = self.eval(sql, env.clone()).at_err(*line)?;
                let params_v = self.eval(params, env.clone()).at_err(*line)?;
                let rows = self.db_query(db, &to_text(&sql_v), &params_v).at_err(*line)?;
                self.query_result = rows.clone();
                Interp::env_set_pub(&self.globals, "queryResult", rows);
                Ok(Value::Nothing)
            }
            Expr::RequestValue { source, key, line } => {
                let v = match key {
                    Some(k) => self.eval(k, env.clone()).at_err(*line)?,
                    None => Value::Nothing,
                };
                Ok(self.req_lookup(source, &to_text(&v)))
            }
            Expr::RequestInfo { which, line: _ } => {
                if matches!(which, RequestInfo::FormGenuine) {
                    let posted = self
                        .request
                        .as_ref()
                        .and_then(|r| {
                            r.post
                                .iter()
                                .find(|(k, _)| k == "seplcsrf")
                                .map(|(_, v)| v.clone())
                        })
                        .unwrap_or_default();
                    let expected = crate::web::sessions::csrf_read(
                        &self.base_dir,
                        self.session_id.as_deref(),
                    );
                    return Ok(Value::Bool(
                        expected.is_empty() || posted == expected,
                    ));
                }
                match which {
                    RequestInfo::PathPieces => {
                        let items: Vec<Value> = self
                            .request
                            .as_ref()
                            .map(|r| {
                                r.pieces
                                    .iter()
                                    .map(|p| Value::Text(p.clone()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        return Ok(Value::List(Rc::new(RefCell::new(items))));
                    }
                    _ => {}
                }
                let text = match which {
                    RequestInfo::Path => self
                        .request
                        .as_ref()
                        .map(|r| r.path.clone())
                        .unwrap_or_default(),
                    RequestInfo::Method => self
                        .request
                        .as_ref()
                        .map(|r| r.method.clone())
                        .unwrap_or_default(),
                    RequestInfo::SessionId => self.session_id.clone().unwrap_or_default(),
                    RequestInfo::RawBody => self
                        .request
                        .as_ref()
                        .map(|r| r.raw_body.clone())
                        .unwrap_or_default(),
                    RequestInfo::Visitor => self
                        .request
                        .as_ref()
                        .map(|r| r.remote.clone())
                        .unwrap_or_default(),
                    RequestInfo::ErrorMessage => self.error_message.clone(),
                    RequestInfo::ErrorLine => self.error_line.to_string(),
                    RequestInfo::PageContent => self.page_content.clone(),
                    RequestInfo::PathPieces => String::new(),
                    RequestInfo::FormGenuine => String::new(),
                };
                Ok(Value::Text(text))
            }
            Expr::AskDialog { kind, prompt, choices: _, line } => {
                let prompt_text = match prompt {
                    Some(p) => to_text(&self.eval(p, env.clone()).at_err(*line)?),
                    None => String::new(),
                };
                ask_console(kind, &prompt_text).at_err(*line)
            }
        }
    }

    fn binop(&self, op: &str, l: &Value, r: &Value, line: usize) -> Result<Value, SeplError> {
        let both_int = matches!((l, r), (Value::Int(_), Value::Int(_)));
        match op {
            "+" => match (l, r) {
                (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a + b)),
                (Value::Float(_), _) | (_, Value::Float(_)) => {
                    Ok(Value::Float(num_of(l)? + num_of(r)?))
                }
                (Value::Text(a), b) => Ok(Value::Text(format!("{}{}", a, to_text(b)))),
                (a, Value::Text(b)) => Ok(Value::Text(format!("{}{}", to_text(a), b))),
                (Value::List(a), Value::List(b)) => {
                    let mut items = a.borrow().clone();
                    items.extend(b.borrow().iter().cloned());
                    Ok(Value::List(Rc::new(RefCell::new(items))))
                }
                _ => Err(SeplError::runtime(format!(
                    "Cannot add {} and {}",
                    type_name(l),
                    type_name(r)
                )).at(line)),
            },
            "-" => match (l, r) {
                (Value::Text(_), _) | (_, Value::Text(_)) => Err(SeplError::runtime(
                    "Cannot subtract text; convert it first with tointeger() or tofloat()",
                ).at(line)),
                _ => {
                    if both_int {
                        Ok(Value::Int(int_of(l)? - int_of(r)?))
                    } else {
                        Ok(Value::Float(num_of(l)? - num_of(r)?))
                    }
                }
            },
            "*" => match (l, r) {
                (Value::Int(a), Value::Int(b)) => Ok(Value::Int(a * b)),
                (Value::Text(a), b) | (b, Value::Text(a)) => match b {
                    Value::Int(n) => Ok(Value::Text(a.repeat((*n).max(0) as usize))),
                    _ => Err(SeplError::runtime(
                        "Text can only be repeated by a whole number",
                    ).at(line)),
                },
                _ => Ok(Value::Float(num_of(l)? * num_of(r)?)),
            },
            "/" => {
                let rn = num_of(r).map_err(|er| er.at(line))?;
                if rn == 0.0 {
                    return Err(SeplError::runtime("Division by zero").at(line));
                }
                Ok(Value::Float(num_of(l).map_err(|er| er.at(line))? / rn))
            }
            "%" => {
                let (a, b) = (num_of(l).map_err(|er| er.at(line))?, num_of(r).map_err(|er| er.at(line))?);
                if b == 0.0 {
                    return Err(SeplError::runtime("Remainder by zero").at(line));
                }
                let m = a - b * (a / b).floor();
                if both_int {
                    Ok(Value::Int(m as i128))
                } else {
                    Ok(Value::Float(m))
                }
            }
            "^" => {
                let a = num_of(l).map_err(|er| er.at(line))?;
                let b = num_of(r).map_err(|er| er.at(line))?;
                if both_int && b >= 0.0 && b <= 62.0 && b.fract() == 0.0 {
                    Ok(Value::Int(a.powi(b as i32) as i128))
                } else {
                    Ok(Value::Float(a.powf(b)))
                }
            }
            "==" => Ok(Value::Bool(values_eq(l, r))),
            "!=" => Ok(Value::Bool(!values_eq(l, r))),
            ">" | "<" | ">=" | "<=" => {
                let ord = compare_values(l, r).map_err(|e| e.at(line))?;
                Ok(Value::Bool(match op {
                    ">" => ord == std::cmp::Ordering::Greater,
                    "<" => ord == std::cmp::Ordering::Less,
                    ">=" => ord != std::cmp::Ordering::Less,
                    "<=" => ord != std::cmp::Ordering::Greater,
                    _ => false,
                }))
            }
            "contains" => match l {
                Value::Text(s) => Ok(Value::Bool(s.contains(&to_text(r)))),
                Value::List(lst) => Ok(Value::Bool(
                    lst.borrow().iter().any(|i| values_eq(i, r)),
                )),
                Value::Dict(d) => Ok(Value::Bool(
                    d.borrow().get(&crate::value::dict_key_value(r)).is_some(),
                )),
                other => Err(SeplError::runtime(format!(
                    "Cannot use contains on {}",
                    type_name(other)
                )).at(line)),
            },
            other => Err(SeplError::runtime(format!(
                "Unknown operator '{}'",
                other
            )).at(line)),
        }
    }

    fn class_chain(&self, cd: &Rc<ClassDef>, env: &Env) -> Vec<Rc<ClassDef>> {
        let mut chain = vec![cd.clone()];
        let mut cur = cd.clone();
        while let Some(pname) = &cur.parent {
            match Interp::env_get_pub(env, pname) {
                Some(Value::Class(p)) => {
                    chain.push(p.clone());
                    cur = p;
                }
                _ => break,
            }
        }
        chain
    }

    pub fn attr(&self, target: &Value, name: &str, env: &Env, line: usize) -> Result<Value, SeplError> {
        match target {
            Value::Module(m) => {
                if let Some(v) = m.values.get(name) {
                    return Ok(v.clone());
                }
                if let Some(t) = m.tasks.get(name) {
                    return Ok(Value::Task(t.clone()));
                }
                // python module members handled through MethodCall
                Ok(Value::Text(format!("{}.{}", m.name, name)))
            }
            Value::Object(o) => {
                {
                    let ob = o.borrow();
                    if let Some(v) = ob.props.get(name) {
                        return Ok(v.clone());
                    }
                }
                let cd = o.borrow().class.clone();
                for c in self.class_chain(&cd, &env) {
                    for td in &c.methods {
                        if td.name == name {
                            return Ok(Value::Task(Rc::new(td.clone())));
                        }
                    }
                }
                Err(SeplError::runtime(format!(
                    "The {} object has no property called '{}'",
                    cd.name, name
                )).at(line))
            }
            Value::Class(c) => {
                for td in &c.methods {
                    if td.name == name {
                        return Ok(Value::Task(Rc::new(td.clone())));
                    }
                }
                Err(SeplError::runtime(format!(
                    "The class {} has no task called '{}'",
                    c.name, name
                )).at(line))
            }
            Value::List(l) => match name {
                "count" => Ok(Value::Int(l.borrow().len() as i128)),
                "first" => {
                    let lb = l.borrow();
                    lb.first().cloned().ok_or_else(|| {
                        SeplError::runtime("first of an empty list").at(line)
                    })
                }
                "last" => {
                    let lb = l.borrow();
                    lb.last().cloned().ok_or_else(|| {
                        SeplError::runtime("last of an empty list").at(line)
                    })
                }
                "isEmpty" => Ok(Value::Bool(l.borrow().is_empty())),
                other => Err(SeplError::runtime(format!(
                    "A list has no property called '{}'",
                    other
                )).at(line)),
            },
            Value::Dict(d) => match d.borrow().get(&Value::Text(name.to_string())) {
                Some(v) => Ok(v.clone()),
                None => Err(SeplError::runtime(format!(
                    "The dictionary has no key '{}'",
                    name
                )).at(line)),
            },
            Value::Text(_) if name == "isoformat" => Ok(target.clone()),
            other => Err(SeplError::runtime(format!(
                "Cannot read a property from {}",
                type_name(other)
            )).at(line)),
        }
    }

    pub fn call_function(
        &mut self,
        name: &str,
        args: Vec<Value>,
        kwargs: &[(String, Expr)],
        env: Env,
        line: usize,
    ) -> Result<Value, SeplError> {
        // kwargs evaluated here
        let mut kw_vals: Vec<(String, Value)> = Vec::new();
        for (k, e) in kwargs {
            let v = self.eval(e, env.clone()).at_err(line)?;
            kw_vals.push((k.clone(), v));
        }
        // user task?
        if let Some(v) = Interp::env_get_pub(&env, name) {
            match &v {
                Value::Task(td) => return self.call_task(td, args, kw_vals, env, line),
                Value::Module(m) => {
                    if let Some(dot) = m.name.find('.') {
                        let base = m.name[..dot].to_string();
                        let member = m.name[dot + 1..].to_string();
                        return builtins::call_python_member(&base, &member, &args)
                            .map_err(|e| e.at(line));
                    }
                }
                Value::Class(cd) => {
                    let obj = self.instantiate(cd, args, kw_vals.clone(), env.clone(), line)?;
                    return Ok(Value::Object(obj));
                }
                _ => {}
            }
        }
        // python from-import modules are stored as single-member modules
        builtins::call_builtin(self, name, &args).map_err(|e| e.at(line))
    }

    pub fn call_method(
        &mut self,
        target: &Value,
        name: &str,
        args: Vec<Value>,
        kwargs: &[(String, Expr)],
        env: Env,
        line: usize,
    ) -> Result<Value, SeplError> {
        let mut kw_vals: Vec<(String, Value)> = Vec::new();
        for (k, e) in kwargs {
            let v = self.eval(e, env.clone()).at_err(line)?;
            kw_vals.push((k.clone(), v));
        }
        match target {
            Value::Module(m) => {
                if let Some(t) = m.tasks.get(name) {
                    if !t.body.is_empty() || !t.params.is_empty() {
                        return self.call_task(t, args, kw_vals, env, line);
                    }
                }
                let module_name = m.name.clone();
                if module_name.contains('.') {
                    let base = module_name.split('.').next().unwrap_or(&module_name).to_string();
                    return builtins::call_python_member(&base, name, &args).map_err(|e| e.at(line));
                }
                builtins::call_python_member(&module_name, name, &args).map_err(|e| e.at(line))
            }
            Value::Object(o) => {
                let cd: Rc<ClassDef> = o.borrow().class.clone();
                let chain = self.class_chain(&cd, &env);
                let mut found: Option<Rc<TaskDef>> = None;
                for c in &chain {
                    for td in &c.methods {
                        if td.name == name {
                            found = Some(Rc::new(td.clone()));
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                match found {
                    Some(td) => {
                        let method_env: Env = Rc::new(RefCell::new(crate::interp::Environment {
                            vars: HashMap::new(),
                            parent: Some(self.globals.clone()),
                        }));
                        for (pk, pv) in &o.borrow().props {
                            method_env.borrow_mut().vars.insert(pk.clone(), pv.clone());
                        }
                        method_env.borrow_mut().vars.insert("self".into(), target.clone());
                        self.call_task_env(&td, args, kw_vals, method_env, line)
                    }
                    None => Err(SeplError::runtime(format!(
                        "The {} object has no task called '{}'",
                        cd.name, name
                    )).at(line)),
                }
            }
            Value::Text(s) => {
                if name == "isoformat" {
                    return Ok(Value::Text(s.clone()));
                }
                Err(SeplError::runtime(format!(
                    "Text has no task called '{}'",
                    name
                )).at(line))
            }
            other => Err(SeplError::runtime(format!(
                "Cannot call '{}' on {}",
                name,
                type_name(other)
            )).at(line)),
        }
    }

    pub fn call_task(
        &mut self,
        td: &Rc<TaskDef>,
        args: Vec<Value>,
        kwargs: Vec<(String, Value)>,
        _env: Env,
        line: usize,
    ) -> Result<Value, SeplError> {
        let task_env: Env = Rc::new(RefCell::new(crate::interp::Environment {
            vars: HashMap::new(),
            parent: Some(self.globals.clone()),
        }));
        self.call_task_env(td, args, kwargs, task_env, line)
    }

    fn call_task_env(
        &mut self,
        td: &Rc<TaskDef>,
        args: Vec<Value>,
        kwargs: Vec<(String, Value)>,
        task_env: Env,
        line: usize,
    ) -> Result<Value, SeplError> {
        for (i, p) in td.params.iter().enumerate() {
            let mut val = args.get(i).cloned();
            if val.is_none() {
                for (kn, kv) in &kwargs {
                    if kn == &p.name {
                        val = Some(kv.clone());
                        break;
                    }
                }
            }
            if val.is_none() {
                if let Some(d) = &p.default {
                    val = Some(self.eval(d, self.globals.clone()).at_err(line)?);
                }
            }
            match val {
                Some(v) => {
                    task_env.borrow_mut().vars.insert(p.name.clone(), v);
                }
                None => {
                    return Err(SeplError::runtime(format!(
                        "The task '{}' needs a value for '{}'",
                        td.name, p.name
                    )).at(line))
                }
            }
        }
        match self.exec_block(&td.body, &task_env)? {
            Flow::Return(v) => Ok(v),
            _ => Ok(Value::Nothing),
        }
    }

    pub fn instantiate(
        &mut self,
        cd: &Rc<ClassDef>,
        args: Vec<Value>,
        kwargs: Vec<(String, Value)>,
        env: Env,
        line: usize,
    ) -> Result<Rc<RefCell<ObjInstance>>, SeplError> {
        let mut props = BTreeMap::new();
        let mut all_props: Vec<String> = Vec::new();
        let mut ctor: Option<(Vec<Param>, Vec<Stmt>)> = None;
        let mut class_stack = vec![cd.clone()];
        let mut cur = cd.clone();
        while let Some(pname) = &cur.parent {
            match Interp::env_get_pub(&env, pname) {
                Some(Value::Class(p)) => {
                    class_stack.push(p.clone());
                    cur = p;
                }
                _ => break,
            }
        }
        for c in class_stack.iter().rev() {
            for p in &c.properties {
                all_props.push(p.clone());
            }
            if c.constructor.is_some() {
                ctor = c.constructor.clone();
            }
        }
        for p in all_props {
            props.insert(p, Value::Nothing);
        }
        let obj = Rc::new(RefCell::new(ObjInstance {
            class: cd.clone(),
            props,
        }));
        if let Some((params, body)) = ctor {
            let ctor_env: Env = Rc::new(RefCell::new(crate::interp::Environment {
                vars: HashMap::new(),
                parent: Some(self.globals.clone()),
            }));
            for (k, v) in &obj.borrow().props {
                ctor_env.borrow_mut().vars.insert(k.clone(), v.clone());
            }
            for (i, p) in params.iter().enumerate() {
                let mut val = args.get(i).cloned();
                if val.is_none() {
                    for (kn, kv) in &kwargs {
                        if kn == &p.name {
                            val = Some(kv.clone());
                            break;
                        }
                    }
                }
                if let Some(v) = val {
                    ctor_env.borrow_mut().vars.insert(p.name.clone(), v);
                }
            }
            for stmt in &body {
                match stmt {
                    Stmt::Assign { name, value, line: sl } => {
                        let v = self.eval(value, ctor_env.clone()).at_err(*sl)?;
                        ctor_env.borrow_mut().vars.insert(name.clone(), v);
                    }
                    Stmt::Say { value, color, color_expr: _, ending, line: sl } => {
                        let v = self.eval(value, ctor_env.clone()).at_err(*sl)?;
                        let text = to_text(&v);
                        crate::interp::say_out(&text, color.as_deref(), &mut Vec::new(), ending.is_none(), &ctor_env, self, *sl)?;
                    }
                    other => {
                        self.exec(other, ctor_env.clone()).at_err(line)?;
                    }
                }
            }
            let declared: Vec<String> = obj.borrow().props.keys().cloned().collect();
            let env_vars = ctor_env.borrow();
            for name in declared {
                if let Some(v) = env_vars.vars.get(&name) {
                    obj.borrow_mut().props.insert(name, v.clone());
                }
            }
        }
        Ok(obj)
    }

    // ---- modules -----------------------------------------------------------

    pub fn load_module(&mut self, name: &str) -> Result<(), SeplError> {
        if self.modules.contains_key(name) {
            return Ok(());
        }
        let path = self.script_dir.join(format!("{}.se", name));
        let src = std::fs::read_to_string(&path).map_err(|_| {
            SeplError::runtime(format!(
                "Cannot find the module file '{}'",
                path.display()
            ))
            .with_correction("Put the module's .se file next to the program")
        })?;
        let stmts = crate::parser::parse_source(&src).map_err(|pe| SeplError { msg: pe.msg, line: pe.line, correction: pe.correction })?;
        let mut tasks: BTreeMap<String, Rc<TaskDef>> = BTreeMap::new();
        for s in &stmts {
            if let Stmt::Task(td) = s {
                tasks.insert(td.name.clone(), Rc::new(td.clone()));
            }
        }
        let module = Rc::new(SeplModule {
            name: name.to_string(),
            tasks,
            values: BTreeMap::new(),
        });
        self.modules.insert(name.to_string(), module.clone());
        Interp::env_set_pub(&self.globals, name, Value::Module(module));
        Ok(())
    }

    // ---- file-backed databases ----------------------------------------------

    pub fn load_db(&mut self, path: &str) -> Result<(), SeplError> {
        if self.databases.contains_key(path) {
            return Ok(());
        }
        let mut tables: HashMap<String, Table> = HashMap::new();
        let real_path = if PathBuf::from(path).is_relative() {
            self.base_dir.join(path)
        } else {
            PathBuf::from(path)
        };
        if let Ok(text) = std::fs::read_to_string(&real_path) {
            let mut cur: Option<String> = None;
            for line in text.lines() {
                if let Some(tname) = line.strip_prefix("TABLE ") {
                    cur = Some(tname.to_string());
                    tables.insert(tname.to_string(), Table {
                        columns: Vec::new(),
                        rows: Vec::new(),
                    });
                } else if let Some(cols) = line.strip_prefix("COLUMNS ") {
                    if let Some(tname) = &cur {
                        if let Some(t) = tables.get_mut(tname) {
                            for spec in cols.split(',') {
                                let parts: Vec<&str> = spec.split(':').collect();
                                if parts.len() >= 2 {
                                    t.columns.push((
                                        parts[0].to_string(),
                                        parts[1].to_string(),
                                        parts.get(2).map(|p| *p == "1").unwrap_or(false),
                                    ));
                                }
                            }
                        }
                    }
                } else if let Some(row) = line.strip_prefix("ROW ") {
                    if let Some(tname) = &cur {
                        let col_names: Vec<String> = tables
                            .get(tname)
                            .map(|t| t.columns.iter().map(|(n, _, _)| n.clone()).collect())
                            .unwrap_or_default();
                        let cells: Vec<&str> = row.split('\u{1}').collect();
                        if let Some(t) = tables.get_mut(tname) {
                            let mut r = BTreeMap::new();
                            for (i, cn) in col_names.iter().enumerate() {
                                r.insert(cn.clone(), cells.get(i).map(|c| db_decode(c)).unwrap_or(Value::Nothing));
                            }
                            t.rows.push(r);
                        }
                    }
                }
            }
        }
        let db = Rc::new(RefCell::new(Database {
            path: PathBuf::from(path),
            tables,
            current: false,
        }));
        self.databases.insert(path.to_string(), db);
        self.current_db = Some(path.to_string());
        Ok(())
    }

    pub(crate) fn save_db(&self, db: &Rc<RefCell<Database>>) -> Result<(), SeplError> {
        let b = db.borrow();
        let real_path = if b.path.is_relative() {
            self.base_dir.join(&b.path)
        } else {
            b.path.clone()
        };
        let mut out = String::from("SEPLDB1\n");
        for (tname, table) in &b.tables {
            out.push_str(&format!("TABLE {}\n", tname));
            let cols: Vec<String> = table
                .columns
                .iter()
                .map(|(n, t, pk)| format!("{}:{}:{}", n, t, if *pk { 1 } else { 0 }))
                .collect();
            out.push_str(&format!("COLUMNS {}\n", cols.join(",")));
            for row in &table.rows {
                let cells: Vec<String> = table
                    .columns
                    .iter()
                    .map(|(n, _, _)| {
                        row.get(n)
                            .map(db_encode)
                            .unwrap_or_else(|| "~".to_string())
                    })
                    .collect();
                out.push_str(&format!("ROW {}\n", cells.join("\u{1}")));
            }
        }
        let tmp = real_path.with_extension("db.tmp");
        std::fs::write(&tmp, out)
            .map_err(|_| SeplError::runtime(format!("Cannot save the database file '{}'", real_path.display())))?;
        std::fs::rename(&tmp, &real_path)
            .map_err(|_| SeplError::runtime(format!("Cannot save the database file '{}'", real_path.display())))
    }

    pub fn db_create_table(
        &mut self,
        table: &str,
        db: &str,
        columns: &[(String, String, bool)],
    ) -> Result<(), SeplError> {
        let dbc = self.get_db(db)?;
        let mut b = dbc.borrow_mut();
        let cols: Vec<(String, String, bool)> = columns
            .iter()
            .map(|(n, ty, pk)| (n.clone(), ty.clone(), *pk))
            .collect();
        match b.tables.get_mut(table) {
            Some(existing) => {
                if existing.columns.is_empty() {
                    existing.columns = cols;
                }
            }
            None => {
                b.tables.insert(
                    table.to_string(),
                    Table { columns: cols, rows: Vec::new() },
                );
            }
        }
        drop(b);
        self.save_db(&dbc)
    }

    pub fn get_db(&mut self, db: &str) -> Result<Rc<RefCell<Database>>, SeplError> {
        if self.databases.contains_key(db) {
            return Ok(self.databases.get(db).unwrap().clone());
        }
        let resolved = match Self::env_get(&self.globals, db) {
            Some(Value::Text(t)) if t.starts_with("<database ") && t.ends_with('>') => {
                t["<database ".len()..t.len() - 1].to_string()
            }
            _ => db.to_string(),
        };
        if !self.databases.contains_key(&resolved) {
            self.load_db(&resolved)?;
        }
        let d = self.databases.get(&resolved).unwrap().clone();
        self.databases.insert(db.to_string(), d);
        Ok(self.databases.get(db).unwrap().clone())
    }

    pub fn db_insert(
        &mut self,
        table: &str,
        db: &str,
        fields: &[(String, Expr)],
        env: Env,
    ) -> Result<(), SeplError> {
        let dbc = self.get_db(db)?;
        let mut row: BTreeMap<String, Value> = BTreeMap::new();
        for (k, e) in fields {
            let v = self.eval(e, env.clone())?;
            row.insert(k.clone(), v);
        }
        let mut b = dbc.borrow_mut();
        let t = b.tables.get_mut(table).ok_or_else(|| {
            SeplError::runtime(format!("The database has no table called '{}'", table))
        })?;
        t.rows.push(row);
        drop(b);
        self.save_db(&dbc)
    }

    pub fn db_find_all(
        &mut self,
        table: &str,
        db: &str,
        where_: Option<&(String, String, Box<Expr>)>,
        env: Env,
    ) -> Result<Value, SeplError> {
        let dbc = self.get_db(db)?;
        let b = dbc.borrow();
        let t = b.tables.get(table).ok_or_else(|| {
            SeplError::runtime(format!("The database has no table called '{}'", table))
        })?;
        let mut result: Vec<Value> = Vec::new();
        for row in &t.rows {
            if let Some((col, op, rexpr)) = where_ {
                let rv = self.eval(rexpr, env.clone())?;
                let cell = row.get(col).cloned().unwrap_or(Value::Nothing);
                let ok = match op.as_str() {
                    "==" => values_eq(&cell, &rv),
                    "!=" => !values_eq(&cell, &rv),
                    ">" => compare_values(&cell, &rv).map(|o| o == std::cmp::Ordering::Greater).unwrap_or(false),
                    "<" => compare_values(&cell, &rv).map(|o| o == std::cmp::Ordering::Less).unwrap_or(false),
                    ">=" => compare_values(&cell, &rv).map(|o| o != std::cmp::Ordering::Less).unwrap_or(false),
                    "<=" => compare_values(&cell, &rv).map(|o| o != std::cmp::Ordering::Greater).unwrap_or(false),
                    _ => false,
                };
                if !ok {
                    continue;
                }
            }
            let mut d = Dict::new();
            for (cn, _, _) in &t.columns {
                if let Some(v) = row.get(cn) {
                    d.set(Value::Text(cn.clone()), v.clone());
                }
            }
            result.push(Value::Dict(Rc::new(RefCell::new(d))));
        }
        Ok(Value::List(Rc::new(RefCell::new(result))))
    }

    pub fn db_query(&mut self, db: &str, sql: &str, params: &Value) -> Result<Value, SeplError> {
        let sql = sql.trim().trim_end_matches(';');
        let up = sql.to_uppercase();
        if !up.starts_with("SELECT") {
            return Err(SeplError::runtime(format!(
                "The console runtime's mini SQL only supports SELECT (got: {})",
                truncate(sql, 40)
            )));
        }
        let from_pos = up.find(" FROM ").ok_or_else(|| {
            SeplError::runtime("The SELECT needs a FROM table").with_correction(
                "Try: query db with \"SELECT * FROM table\" parameters []",
            )
        })?;
        let rest = &sql[from_pos + 6..];
        let rest_up = &up[from_pos + 6..];
        let where_pos = rest_up.find(" WHERE ");
        let (table_part, where_part) = match where_pos {
            Some(wp) => (&rest[..wp], Some(&rest[wp + 7..])),
            None => (rest, None),
        };
        let table = table_part.trim().trim_matches(|c| c == '"' || c == '`');
        let params_list: Vec<Value> = match params {
            Value::List(l) => l.borrow().clone(),
            _ => vec![],
        };
        let mut param_idx = 0usize;
        let (wcol, wop, wval) = match where_part {
            Some(w) => {
                let w = w.trim();
                let mut tokens = w.split_whitespace();
                let col = tokens.next().unwrap_or("").to_string();
                let op = tokens.next().unwrap_or("=").to_string();
                let ph = tokens.next().unwrap_or("");
                if ph != "?" {
                    return Err(SeplError::runtime(
                        "The console runtime's WHERE clauses compare a column to a ? parameter",
                    ));
                }
                let v = params_list.get(param_idx).cloned().unwrap_or(Value::Nothing);
                param_idx += 1;
                (col, normalize_op(&op), v)
            }
            None => (String::new(), String::new(), Value::Nothing),
        };
        if param_idx < params_list.len() {
            return Err(SeplError::runtime(format!(
                "The query uses {} parameter(s) but {} were given",
                param_idx,
                params_list.len()
            )));
        }
        let dbc = self.get_db(db)?;
        let b = dbc.borrow();
        let t = b.tables.get(table).ok_or_else(|| {
            SeplError::runtime(format!("The database has no table called '{}'", table))
        })?;
        let mut result: Vec<Value> = Vec::new();
        for row in &t.rows {
            if !where_part.is_none() {
                let cell = row.get(&wcol).cloned().unwrap_or(Value::Nothing);
                let ok = match wop.as_str() {
                    "=" => values_eq(&cell, &wval),
                    "!=" => !values_eq(&cell, &wval),
                    ">" => compare_values(&cell, &wval).map(|o| o == std::cmp::Ordering::Greater).unwrap_or(false),
                    "<" => compare_values(&cell, &wval).map(|o| o == std::cmp::Ordering::Less).unwrap_or(false),
                    ">=" => compare_values(&cell, &wval).map(|o| o != std::cmp::Ordering::Less).unwrap_or(false),
                    "<=" => compare_values(&cell, &wval).map(|o| o != std::cmp::Ordering::Greater).unwrap_or(false),
                    _ => false,
                };
                if !ok {
                    continue;
                }
            }
            let mut d = Dict::new();
            for (cn, _, _) in &t.columns {
                if let Some(v) = row.get(cn) {
                    d.set(Value::Text(cn.clone()), v.clone());
                }
            }
            result.push(Value::Dict(Rc::new(RefCell::new(d))));
        }
        Ok(Value::List(Rc::new(RefCell::new(result))))
    }

    pub fn db_delete(
        &mut self,
        table: &str,
        db: &str,
        where_: &Option<(String, String, Expr)>,
        env: Env,
    ) -> Result<(), SeplError> {
        let dbc = self.get_db(db)?;
        let rv = match where_ {
            Some((_, _, rexpr)) => Some(self.eval(rexpr, env.clone())?),
            None => None,
        };
        let keep_predicate = |row: &BTreeMap<String, Value>| -> bool {
            match (&rv, where_) {
                (Some(rv), Some((col, op, _))) => {
                    let cell = row.get(col).cloned().unwrap_or(Value::Nothing);
                    match op.as_str() {
                        "==" => !values_eq(&cell, rv),
                        "!=" => values_eq(&cell, rv),
                        _ => true,
                    }
                }
                _ => false,
            }
        };
        {
            let mut b = dbc.borrow_mut();
            if let Some(t) = b.tables.get_mut(table) {
                t.rows.retain(keep_predicate);
            }
        }
        self.save_db(&dbc)
    }

    pub fn db_update(
        &mut self,
        table: &str,
        db: &str,
        sets: &[(String, Expr)],
        where_: &Option<(String, String, Expr)>,
        env: Env,
    ) -> Result<(), SeplError> {
        let dbc = self.get_db(db)?;
        let row_env: Env = Rc::new(RefCell::new(crate::interp::Environment {
            vars: HashMap::new(),
            parent: Some(env.clone()),
        }));
        let updates: Vec<(usize, Vec<(String, Value)>)> = {
            let mut b = dbc.borrow_mut();
            let t = b.tables.get_mut(table).ok_or_else(|| {
                SeplError::runtime(format!("The database has no table called '{}'", table))
            })?;
            let mut updates: Vec<(usize, Vec<(String, Value)>)> = Vec::new();
            for (ri, row) in t.rows.iter_mut().enumerate() {
                if let Some((col, op, rexpr)) = where_ {
                    let rv = self.eval(rexpr, env.clone())?;
                    let cell = row.get(col).cloned().unwrap_or(Value::Nothing);
                    let ok = match op.as_str() {
                        "==" => values_eq(&cell, &rv),
                        "!=" => !values_eq(&cell, &rv),
                        _ => false,
                    };
                    if !ok {
                        continue;
                    }
                }
                {
                    let mut renv = row_env.borrow_mut();
                    renv.vars.clear();
                    for (k, v) in row.iter() {
                        renv.vars.insert(k.clone(), v.clone());
                    }
                }
                let mut row_sets = Vec::new();
                for (k, e) in sets {
                    let v = self.eval(e, row_env.clone())?;
                    row_sets.push((k.clone(), v));
                }
                updates.push((ri, row_sets));
            }
            updates.into_iter().collect()
        };
        {
            let mut b = dbc.borrow_mut();
            let t = b.tables.get_mut(table).unwrap();
            for (ri, row_sets) in updates {
                if let Some(row) = t.rows.get_mut(ri) {
                    for (k, v) in row_sets {
                        row.insert(k, v);
                    }
                }
            }
        }
        self.save_db(&dbc)
    }
}

fn normalize_op(op: &str) -> String {
    match op {
        "<>" => "!=".into(),
        "=" => "=".into(),
        other => other.to_string(),
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let t: String = s.chars().take(n).collect();
        format!("{}...", t)
    }
}

fn db_encode(v: &Value) -> String {
    match v {
        Value::Text(s) => format!("t:{}", s.replace('\u{1}', " ")),
        Value::Int(i) => format!("i:{}", i),
        Value::Float(f) => format!("f:{}", f),
        Value::Bool(b) => format!("b:{}", b),
        Value::Nothing => "~".into(),
        other => format!("t:{}", to_text(other)),
    }
}

fn db_decode(s: &str) -> Value {
    if s == "~" {
        return Value::Nothing;
    }
    if let Some(rest) = s.strip_prefix("t:") {
        return Value::Text(rest.to_string());
    }
    if let Some(rest) = s.strip_prefix("i:") {
        if let Ok(i) = rest.parse::<i128>() {
            return Value::Int(i);
        }
    }
    if let Some(rest) = s.strip_prefix("f:") {
        if let Ok(f) = rest.parse::<f64>() {
            return Value::Float(f);
        }
    }
    if let Some(rest) = s.strip_prefix("b:") {
        return Value::Bool(rest == "true");
    }
    Value::Text(s.to_string())
}

fn ask_console(kind: &AskKind, prompt: &str) -> Result<Value, SeplError> {
    use std::io::{BufRead, Write};
    print!("{} ", prompt);
    let _ = std::io::stdout().flush();
    let line = {
        let stdin = std::io::stdin();
        let mut s = String::new();
        let n = stdin
            .lock()
            .read_line(&mut s)
            .map_err(|_| SeplError::runtime("Cannot read from the keyboard"))?;
        if n == 0 {
            return Err(SeplError::runtime("No answer was given (input ended)"));
        }
        s.trim().to_string()
    };
    Ok(match kind {
        AskKind::Question | AskKind::ForText | AskKind::ForLongText | AskKind::ForPassword => {
            Value::Text(line)
        }
        AskKind::ForNumber => {
            let n: f64 = line.parse().map_err(|_| {
                SeplError::runtime(format!("'{}' is not a number", line))
                    .with_correction("Type a number like 12 or 3.5")
            })?;
            if n.fract() == 0.0 && line.chars().all(|c| c.is_ascii_digit() || c == '-') {
                Value::Int(n as i128)
            } else {
                Value::Float(n)
            }
        }
        AskKind::OkCancel => {
            Value::Text(if line.eq_ignore_ascii_case("ok") { "ok".into() } else { "cancel".into() })
        }
        AskKind::YesNoCancel => Value::Text(
            if line.eq_ignore_ascii_case("yes") {
                "yes".into()
            } else if line.eq_ignore_ascii_case("no") {
                "no".into()
            } else {
                "cancel".into()
            },
        ),
        AskKind::RetryCancel => {
            Value::Text(if line.eq_ignore_ascii_case("retry") { "retry".into() } else { "cancel".into() })
        }
        AskKind::FromChoices => Value::Text(line),
    })
}

// re-export the lexer Token for the TokAsText impl
use crate::interp::Flow;

fn int_of(v: &Value) -> Result<i128, SeplError> {
    match v {
        Value::Int(i) => Ok(*i),
        Value::Float(f) => Ok(f.trunc() as i128),
        other => Err(SeplError::runtime(format!(
            "Expected a whole number, got {}",
            type_name(other)
        ))),
    }
}

fn convert_value(v: &Value, target: &str) -> Result<Value, SeplError> {
    match target {
        "number" => match v {
            Value::Text(s) => {
                let t = s.trim();
                if t.contains('.') {
                    t.parse::<f64>()
                        .map(Value::Float)
                        .map_err(|_| SeplError::runtime(format!("Cannot convert '{}' to number", s)))
                } else {
                    t.parse::<i128>()
                        .map(Value::Int)
                        .map_err(|_| SeplError::runtime(format!("Cannot convert '{}' to number", s)))
                }
            }
            other => Ok(other.clone()),
        },
        "text" => Ok(Value::Text(to_text(v))),
        "decimal" | "float" => match v {
            Value::Float(_) => Ok(v.clone()),
            Value::Int(ref i) => Ok(Value::Float(*i as f64)),
            Value::Text(s) => s
                .trim()
                .parse::<f64>()
                .map(Value::Float)
                .map_err(|_| SeplError::runtime(format!("Cannot convert '{}' to decimal", s))),
            Value::Bool(b) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
            other => Err(SeplError::runtime(format!(
                "Cannot convert {} to decimal",
                type_name(other)
            ))),
        },
        "whole" | "integer" => match v {
            Value::Int(_) => Ok(v.clone()),
            Value::Float(f) => Ok(Value::Int(f.trunc() as i128)),
            Value::Text(s) => s
                .trim()
                .parse::<f64>()
                .map(|f| Value::Int(f.trunc() as i128))
                .map_err(|_| SeplError::runtime(format!("Cannot convert '{}' to whole", s))),
            Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
            other => Err(SeplError::runtime(format!(
                "Cannot convert {} to whole",
                type_name(other)
            ))),
        },
        "boolean" => match v {
            Value::Bool(_) => Ok(v.clone()),
            Value::Text(s) => match s.to_lowercase().as_str() {
                "true" | "yes" | "1" => Ok(Value::Bool(true)),
                "false" | "no" | "0" => Ok(Value::Bool(false)),
                _ => Err(SeplError::runtime(format!(
                    "Cannot convert '{}' to boolean",
                    s
                ))),
            },
            Value::Int(i) => Ok(Value::Bool(*i != 0)),
            Value::Float(f) => Ok(Value::Bool(*f != 0.0)),
            Value::Nothing => Ok(Value::Bool(false)),
            other => Ok(Value::Bool(truthy(other))),
        },
        "json" => Ok(Value::Text(crate::value::json_encode(v))),
        "fromjson" => {
            crate::value::json_decode(&to_text(v)).map_err(|e| {
                SeplError::runtime(format!("Cannot read the JSON: {}", e))
            })
        }
        other => Err(SeplError::runtime(format!(
            "SEPL cannot convert to '{}'",
            other
        ))),
    }
}
