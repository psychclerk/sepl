//! Win32 window and widget implementation.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::value::Value;
use sepl_vm::{PResult, Interpreter};

use super::GuiState;

pub struct WindowHandle {
    pub hwnd: isize,
}

pub type WidgetHandle = isize;
pub type MenuHandle = isize;

pub struct Win32Host {
    pub state: RefCell<GuiState>,
}

impl Win32Host {
    pub fn new() -> Self {
        Win32Host {
            state: RefCell::new(GuiState {
                windows: HashMap::new(),
                widgets: HashMap::new(),
                kinds: HashMap::new(),
                notebook_pages: HashMap::new(),
                menus: HashMap::new(),
                statusbar_fields: HashMap::new(),
            }),
        }
    }
}

pub fn execute_gui(_host: &Win32Host, _interp: &Interpreter, node: &Stmt,
                   _env: &mut HashMap<String, Value>) -> PResult<Value> {
    // M3: full Win32 message-based implementation.
    let _ = node;
    Ok(Value::Nothing)
}

pub fn eval_gui(_host: &Win32Host, _interp: &Interpreter, node: &Expr,
                _env: &mut HashMap<String, Value>) -> PResult<Value> {
    let _ = node;
    Ok(Value::Str(String::new()))
}
