//! Runtime values for the SEPL console runtime.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::rc::Rc;

use crate::ast::{ClassDef, TaskDef};

#[derive(Clone)]
pub enum Value {
    Nothing,
    Bool(bool),
    Int(i128),
    Float(f64),
    Text(String),
    List(Rc<RefCell<Vec<Value>>>),
    Dict(Rc<RefCell<Dict>>),
    Object(Rc<RefCell<ObjInstance>>),
    Task(Rc<TaskDef>),
    Class(Rc<ClassDef>),
    Module(Rc<SeplModule>),
}

pub struct SeplModule {
    pub name: String,
    pub tasks: BTreeMap<String, Rc<TaskDef>>,
    pub values: BTreeMap<String, Value>,
}

pub struct ObjInstance {
    pub class: Rc<ClassDef>,
    pub props: BTreeMap<String, Value>,
}

/// Insertion-ordered dictionary.
pub struct Dict {
    pub entries: Vec<(Value, Value)>,
}

impl Dict {
    pub fn new() -> Self {
        Dict { entries: Vec::new() }
    }
    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.entries.iter().find(|(k, _)| values_eq(k, key)).map(|(_, v)| v)
    }
    pub fn set(&mut self, key: Value, value: Value) {
        for (k, v) in self.entries.iter_mut() {
            if values_eq(k, &key) {
                *v = value;
                return;
            }
        }
        self.entries.push((key, value));
    }
    pub fn remove(&mut self, key: &Value) -> bool {
        let before = self.entries.len();
        self.entries.retain(|(k, _)| !values_eq(k, key));
        self.entries.len() != before
    }
}

pub fn values_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Nothing, Value::Nothing) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) | (Value::Float(y), Value::Int(x)) => {
            (*x as f64) == *y
        }
        (Value::Text(x), Value::Text(y)) => x == y,
        (Value::List(x), Value::List(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.len() == yb.len() && xb.iter().zip(yb.iter()).all(|(i, j)| values_eq(i, j))
        }
        (Value::Dict(x), Value::Dict(y)) => {
            let xb = x.borrow();
            let yb = y.borrow();
            xb.entries.len() == yb.entries.len()
                && xb.entries.iter().all(|(k, v)| {
                    yb.get(k).map(|ov| values_eq(v, ov)).unwrap_or(false)
                })
        }
        (Value::Object(x), Value::Object(y)) => Rc::ptr_eq(x, y),
        (Value::Task(x), Value::Task(y)) => x.name == y.name,
        (Value::Class(x), Value::Class(y)) => x.name == y.name,
        (Value::Module(x), Value::Module(y)) => x.name == y.name,
        _ => false,
    }
}

fn dict_key_str(k: &Value) -> String {
    match k {
        Value::Text(s) => s.clone(),
        other => to_text(other),
    }
}

/// Python-style truthiness.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Nothing => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(f) => *f != 0.0,
        Value::Text(s) => !s.is_empty(),
        Value::List(l) => !l.borrow().is_empty(),
        Value::Dict(d) => !d.borrow().entries.is_empty(),
        _ => true,
    }
}

/// SEPL text conversion (Python str() with SEPL spellings for bool/nothing).
pub fn to_text(v: &Value) -> String {
    match v {
        Value::Nothing => "nothing".into(),
        Value::Bool(true) => "true".into(),
        Value::Bool(false) => "false".into(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => float_repr(*f),
        Value::Text(s) => s.clone(),
        Value::List(l) => {
            let items: Vec<String> = l.borrow().iter().map(repr_item).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Dict(d) => {
            let items: Vec<String> = d
                .borrow()
                .entries
                .iter()
                .map(|(k, v)| format!("{}: {}", repr_item(k), repr_item(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        Value::Object(o) => {
            let ob = o.borrow();
            format!("<{} object>", ob.class.name)
        }
        Value::Task(t) => format!("<task {}>", t.name),
        Value::Class(c) => format!("<class {}>", c.name),
        Value::Module(m) => format!("<module {}>", m.name),
    }
}

/// A string inside a container renders Python-style with single quotes.
fn repr_item(v: &Value) -> String {
    match v {
        Value::Text(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        Value::List(l) => {
            let items: Vec<String> = l.borrow().iter().map(repr_item).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Dict(d) => {
            let items: Vec<String> = d
                .borrow()
                .entries
                .iter()
                .map(|(k, v)| format!("{}: {}", repr_item(k), repr_item(v)))
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        other => to_text(other),
    }
}

/// Python-like float repr: whole floats get a ".0", large/small magnitudes
/// use exponent form like Python's repr.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let abs = f.abs();
    if abs != 0.0 && (abs >= 1e16 || abs < 1e-4) {
        let s = format!("{:e}", f);
        // Rust: "3.333e2" -> Python: "3.333e+02"
        if let Some(epos) = s.find('e') {
            let (mantissa, exp) = s.split_at(epos);
            let exp_num: i32 = exp[1..].parse().unwrap_or(0);
            return format!("{}e{}{:02}", mantissa, if exp_num < 0 { "-" } else { "+" }, exp_num.abs());
        }
        return s;
    }
    if f.fract() == 0.0 {
        format!("{:.1}", f)
    } else {
        format!("{}", f)
    }
}

/// The name sepl's typeOf() reports.
pub fn type_name(v: &Value) -> String {
    match v {
        Value::Nothing => "nothing".into(),
        Value::Bool(_) => "boolean".into(),
        Value::Int(_) | Value::Float(_) => "number".into(),
        Value::Text(_) => "text".into(),
        Value::List(_) => "list".into(),
        Value::Dict(_) => "dictionary".into(),
        Value::Object(_) => "object".into(),
        Value::Task(_) => "task".into(),
        Value::Class(_) => "class".into(),
        Value::Module(_) => "module".into(),
    }
}

pub fn dict_key_value(k: &Value) -> Value {
    match k {
        Value::Text(_) => k.clone(),
        other => Value::Text(dict_key_str(other)),
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", to_text(self))
    }
}
