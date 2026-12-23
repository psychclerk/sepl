//! SEPL values, objects, modules and errors.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use sepl_ast::{ClassDef, TaskDef};

#[derive(Clone)]
pub enum Value {
    Nothing,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Rc<RefCell<Vec<Value>>>),
    Dict(Rc<RefCell<Vec<(Value, Value)>>>),
    Object(Rc<SeplObject>),
    Module(Rc<SeplModule>),
    Db(crate::DbHandle),
    #[cfg(feature = "bridge")]
    Py(crate::bridge::PyObject),
}

pub struct SeplObject {
    pub class: String,
    pub properties: RefCell<HashMap<String, Value>>,
    pub methods: Vec<Rc<TaskDef>>,
    pub parent: Option<Rc<ClassDef>>,
    pub class_def: Rc<ClassDef>,
}

pub struct SeplModule {
    pub name: String,
    pub tasks: RefCell<HashMap<String, Rc<TaskDef>>>,
    pub globals: RefCell<HashMap<String, Value>>,
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Nothing => write!(f, "nothing"),
            Value::Bool(b) => write!(f, "{}", if *b { "true" } else { "false" }),
            Value::Int(i) => write!(f, "{}", i),
            Value::Float(x) => write!(f, "{}", x),
            Value::Str(s) => write!(f, "{:?}", s),
            Value::List(l) => {
                write!(f, "[")?;
                let l = l.borrow();
                for (i, v) in l.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{:?}", v)?;
                }
                write!(f, "]")
            }
            Value::Dict(d) => {
                write!(f, "{{")?;
                let d = d.borrow();
                for (i, (k, v)) in d.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{:?}: {:?}", k, v)?;
                }
                write!(f, "}}")
            }
            Value::Object(o) => write!(f, "<a {}>", o.class),
            Value::Module(m) => write!(f, "<module {}>", m.name),
            Value::Db(h) => write!(f, "<database {}>", h.name),
            #[cfg(feature = "bridge")]
            Value::Py(p) => write!(f, "<python {}>", p.type_name()),
        }
    }
}

impl Value {
    pub fn list(v: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(v)))
    }
    pub fn dict(v: Vec<(Value, Value)>) -> Value {
        Value::Dict(Rc::new(RefCell::new(v)))
    }
    pub fn is_number(&self) -> bool {
        matches!(self, Value::Int(_) | Value::Float(_))
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Nothing => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Dict(d) => !d.borrow().is_empty(),
            _ => true,
        }
    }

    /// Convert to display text (Python SEPL str() semantics).
    pub fn to_text(&self) -> String {
        match self {
            Value::Nothing => "nothing".into(),
            Value::Bool(b) => if *b { "true".into() } else { "false".into() },
            Value::Int(i) => i.to_string(),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e15 {
                    // Python prints 4.0 as "4.0"
                    format!("{:.1}", f)
                } else {
                    format!("{}", f)
                }
            }
            Value::Str(s) => s.clone(),
            Value::List(l) => {
                let items: Vec<String> = l.borrow().iter().map(|v| v.to_text()).collect();
                format!("[{}]", items.join(", "))
            }
            Value::Dict(d) => {
                let items: Vec<String> = d
                    .borrow()
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k.to_text(), v.to_text()))
                    .collect();
                format!("{{{}}}", items.join(", "))
            }
            Value::Object(o) => format!("<a {}>", o.class),
            Value::Module(m) => format!("<module {}>", m.name),
            Value::Db(h) => format!("<database {}>", h.name),
            #[cfg(feature = "bridge")]
            Value::Py(p) => p.to_text(),
        }
    }
}

/// Binary + with Python SEPL semantics (numbers add, any text concatenates).
pub fn add(a: &Value, b: &Value) -> Value {
    match (a, b) {
        (Value::Str(x), y) => Value::Str(format!("{}{}", x, y.to_text())),
        (x, Value::Str(y)) => Value::Str(format!("{}{}", x.to_text(), y)),
        (Value::Int(x), Value::Int(y)) => Value::Int(x + y),
        (x, y) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => num(x + y),
            _ => Value::Nothing,
        },
    }
}

pub fn num(f: f64) -> Value {
    if f.fract() == 0.0 && f.is_finite() && f.abs() < 9.2e18 {
        Value::Int(f as i64)
    } else {
        Value::Float(f)
    }
}

// ------------------------------------------------------------------- errors

#[derive(Debug, Clone)]
pub struct SeplError {
    pub code: String,
    pub message: String,
    pub line: usize,
    pub col: usize,
    pub correction: Option<String>,
    pub instruction: Option<String>,
    pub call_stack: Vec<(String, usize)>,
}

impl SeplError {
    pub fn runtime(message: impl Into<String>, line: usize) -> Self {
        SeplError {
            code: "E2100".into(),
            message: message.into(),
            line,
            col: 0,
            correction: None,
            instruction: None,
            call_stack: Vec::new(),
        }
    }
    pub fn with_code(mut self, code: &str, correction: Option<&str>) -> Self {
        self.code = code.into();
        self.correction = correction.map(String::from);
        self
    }
}

impl fmt::Display for SeplError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] SEPL Error: {}", self.code, self.message)?;
        if self.line > 0 {
            write!(f, "\n  Line: {}", self.line)?;
        }
        if self.col > 0 {
            write!(f, "\n  Column: {}", self.col)?;
        }
        if let Some(c) = &self.correction {
            write!(f, "\n  Expected: {}", c)?;
        }
        if !self.call_stack.is_empty() {
            writeln!(f, "\n  Call stack:")?;
            for (name, line) in self.call_stack.iter().rev() {
                if *line > 0 {
                    writeln!(f, "    in task '{}' (line {})", name, line)?;
                } else {
                    writeln!(f, "    in task '{}'", name)?;
                }
            }
        }
        Ok(())
    }
}

/// Control-flow signal for `return`.
pub struct ReturnSignal(pub Value);
