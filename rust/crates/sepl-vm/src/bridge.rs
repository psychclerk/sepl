//! Python scripting bridge: embeds CPython via PyO3 so SEPL programs can
//! `import` real Python modules. Initialized lazily on the first import.

use std::rc::Rc;

use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyInt, PyList, PyString};

use crate::value::Value;
use crate::{PResult, SeplError};

pub struct Bridge;

pub type Shared = Option<Rc<Bridge>>;

pub fn try_init() -> Shared {
    // Lazy: created only when the program first imports Python.
    Some(Rc::new(Bridge))
}

fn se(line: usize, message: String) -> SeplError {
    SeplError::runtime(message, line).with_code("E2100", None)
}

fn import_err(e: PyErr, line: usize) -> SeplError {
    let mut err = SeplError::runtime(format!("Python error: {}", e), line);
    err.code = "E2001".into();
    err.correction = Some("Check that the module is installed (pip install ...)".into());
    err
}

fn to_python<'py>(py: Python<'py>, v: &Value) -> PyResult<pyo3::Bound<'py, PyAny>> {
    use pyo3::IntoPy;
    match v {
        Value::Nothing => Ok(py.None().into_bound(py)),
        Value::Bool(b) => Ok(b.into_py(py).into_bound(py)),
        Value::Int(i) => Ok(i.into_py(py).into_bound(py)),
        Value::Float(f) => Ok(f.into_py(py).into_bound(py)),
        Value::Str(s) => Ok(s.into_py(py).into_bound(py)),
        Value::List(l) => {
            let list = PyList::empty(py);
            for item in l.borrow().iter() {
                list.append(to_python(py, item)?)?;
            }
            Ok(list.as_any().clone())
        }
        Value::Dict(d) => {
            let dict = PyDict::new(py);
            for (k, val) in d.borrow().iter() {
                dict.set_item(to_python(py, k)?, to_python(py, val)?)?;
            }
            Ok(dict.as_any().clone())
        }
        Value::Py(p) => Ok(p.inner.bind(py).clone()),
        other => Ok(other.to_text().into_py(py).into_bound(py)),
    }
}

fn from_python(py: Python<'_>, obj: &Bound<'_, PyAny>) -> Value {
    if obj.is_none() {
        return Value::Nothing;
    }
    if obj.is_instance_of::<PyBool>() {
        if let Ok(b) = obj.extract::<bool>() {
            return Value::Bool(b);
        }
    }
    if obj.is_instance_of::<PyInt>() {
        if let Ok(i) = obj.extract::<i64>() {
            return Value::Int(i);
        }
    }
    if let Ok(f) = obj.extract::<f64>() {
        return Value::Float(f);
    }
    if obj.is_instance_of::<PyString>() {
        if let Ok(s) = obj.extract::<String>() {
            return Value::Str(s);
        }
    }
    if let Ok(list) = obj.downcast::<PyList>() {
        let items: Vec<Value> = list.iter().map(|i| from_python(py, &i)).collect();
        return Value::list(items);
    }
    Value::Py(PyObject { inner: obj.clone().unbind().into() })
}

/// An owned handle to a Python object kept alive across the bridge.
#[derive(Clone)]
pub struct PyObject {
    inner: std::rc::Rc<pyo3::Py<pyo3::PyAny>>,
}

impl PyObject {
    pub fn type_name(&self) -> String {
        Python::with_gil(|py| {
            self.inner
                .bind(py)
                .get_type()
                .name()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "object".into())
        })
    }
    pub fn to_text(&self) -> String {
        Python::with_gil(|py| {
            self.inner
                .bind(py)
                .str()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "<python object>".into())
        })
    }
}

impl Bridge {
    pub fn import_module(&self, name: &str, line: usize) -> PResult<Value> {
        Python::with_gil(|py| {
            let module = py.import(name).map_err(|e| import_err(e, line))?;
            Ok(from_python(py, module.as_any()))
        })
    }

    pub fn get_attr(&self, obj: &Value, attr: &str, line: usize) -> PResult<Value> {
        Python::with_gil(|py| {
            let o = obj_ref(py, obj)?;
            let a = o.getattr(attr).map_err(|e| import_err(e, line))?;
            Ok(from_python(py, &a))
        })
    }

    pub fn dir_attrs(&self, obj: &Value, line: usize) -> PResult<Vec<String>> {
        Python::with_gil(|py| {
            let any = obj_ref(py, obj).map_err(|e: crate::value::SeplError| e)?;
            let names: Vec<String> = any
                .dir()
                .map_err(|e| import_err(e, line))?
                .iter()
                .filter_map(|n| n.extract::<String>().ok())
                .filter(|n| !n.starts_with('_'))
                .collect();
            Ok(names)
        })
    }

    pub fn set_attr(&self, obj: &Value, attr: &str, v: &Value, line: usize) -> PResult<()> {
        Python::with_gil(|py| {
            let o = obj_ref(py, obj)?;
            let pv = to_python(py, v).map_err(|e| import_err(e, line))?;
            o.setattr(attr, pv).map_err(|e| import_err(e, line))?;
            Ok(())
        })
    }

    pub fn call_value(&self, obj: &Value, args: &[Value], line: usize) -> PResult<Value> {
        Python::with_gil(|py| {
            let o = obj_ref(py, obj)?;
            let py_args: PyResult<Vec<_>> = args.iter().map(|a| to_python(py, a)).collect();
            let py_args = py_args.map_err(|e| import_err(e, line))?;
            let tuple = pyo3::types::PyTuple::new(py, &py_args).map_err(|e| import_err(e, line))?;
            let out = o.call1(&tuple).map_err(|e| import_err(e, line))?;
            Ok(from_python(py, &out))
        })
    }

    pub fn call(&self, obj: &Value, attr: &str, args: &[Value], line: usize) -> PResult<Value> {
        Python::with_gil(|py| {
            let o = obj_ref(py, obj)?;
            let m = o.getattr(attr).map_err(|e| import_err(e, line))?;
            let py_args: PyResult<Vec<_>> = args.iter().map(|a| to_python(py, a)).collect();
            let py_args = py_args.map_err(|e| import_err(e, line))?;
            let tuple = pyo3::types::PyTuple::new(py, &py_args).map_err(|e| import_err(e, line))?;
            let out = m.call1(&tuple).map_err(|e| import_err(e, line))?;
            Ok(from_python(py, &out))
        })
    }
}

fn obj_ref<'py>(py: Python<'py>, v: &Value) -> PResult<pyo3::Bound<'py, PyAny>> {
    match v {
        Value::Py(p) => Ok(p.inner.bind(py).clone()),
        other => Ok(other.to_text().into_py(py).into_bound(py)),
    }
}
