//! Win32 native GUI backend for SEPL (Windows-only).
//!
//! This crate registers itself as the VM's `GuiHost` when SEPL runs on
//! Windows. All Win32 implementation lives behind `cfg(windows)`; on other
//! platforms the crate is an empty stub and the VM skips GUI statements.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::gui_host::{install_gui_host, GuiHost};
use sepl_vm::{PResult, Interpreter, Value};

#[cfg(windows)]
mod common_controls;
#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod events;
#[cfg(windows)]
mod layouts;
#[cfg(windows)]
mod window;
#[cfg(windows)]
pub use window::Win32Host;

#[cfg(not(windows))]
pub fn install() {}

/// Register the Win32 backend as the VM's GUI host (Windows only).
#[cfg(windows)]
pub fn install() {
    install_gui_host(Rc::new(Win32Host::new()));
}

#[cfg(not(windows))]
struct NoGui;

#[cfg(not(windows))]
struct NoState;

#[cfg(windows)]
pub struct GuiState {
    pub windows: HashMap<String, window::WindowHandle>,
    pub widgets: HashMap<String, window::WidgetHandle>,
    pub kinds: HashMap<String, String>,
    pub notebook_pages: HashMap<String, usize>,
    pub menus: HashMap<String, window::MenuHandle>,
    pub statusbar_fields: HashMap<String, usize>,
}

#[cfg(windows)]
impl GuiHost for Win32Host {
    fn execute_gui(&self, interp: &Interpreter, node: &Stmt, env: &mut HashMap<String, Value>)
        -> PResult<Value> {
        window::execute_gui(self, interp, node, env)
    }

    fn eval_gui(&self, interp: &Interpreter, node: &Expr, env: &mut HashMap<String, Value>)
        -> PResult<Value> {
        window::eval_gui(self, interp, node, env)
    }

    fn available(&self) -> bool {
        true
    }
}
