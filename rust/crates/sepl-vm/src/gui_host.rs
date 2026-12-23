//! GUI host registry: the VM depends only on this trait; a GUI backend
//! (sepl-win on Windows) registers itself at startup. With no host
//! installed, GUI statements and expressions skip gracefully.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};

use crate::value::Value;
use crate::{PResult, Interpreter};

pub trait GuiHost {
    fn execute_gui(&self, interp: &Interpreter, node: &Stmt, env: &mut HashMap<String, Value>)
        -> PResult<Value>;
    fn eval_gui(&self, interp: &Interpreter, node: &Expr, env: &mut HashMap<String, Value>)
        -> PResult<Value>;
    fn available(&self) -> bool;
}

thread_local! {
    static HOST: RefCell<Option<Rc<dyn GuiHost>>> = const { RefCell::new(None) };
}

pub fn install_gui_host(host: Rc<dyn GuiHost>) {
    HOST.with(|h| *h.borrow_mut() = Some(host));
}

pub fn host_installed() -> bool {
    HOST.with(|h| h.borrow().is_some())
}

pub fn execute_gui(interp: &Interpreter, node: &Stmt, env: &mut HashMap<String, Value>)
    -> PResult<Value> {
    let host = HOST.with(|h| h.borrow().clone());
    match host {
        Some(h) if h.available() => h.execute_gui(interp, node, env),
        _ => Ok(Value::Nothing),
    }
}

pub fn eval_gui(interp: &Interpreter, node: &Expr, env: &mut HashMap<String, Value>)
    -> PResult<Value> {
    let host = HOST.with(|h| h.borrow().clone());
    match host {
        Some(h) if h.available() => h.eval_gui(interp, node, env),
        _ => Ok(Value::Str(String::new())),
    }
}
