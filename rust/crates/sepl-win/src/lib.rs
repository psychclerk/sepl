//! Win32 native GUI backend for SEPL (Windows-only).
//!
//! This crate registers itself as the VM's `GuiHost` when SEPL runs on
//! Windows. All Win32 implementation lives behind `cfg(windows)`; on other
//! platforms the crate is an empty stub and the VM skips GUI statements.

#[cfg(windows)]
use std::cell::RefCell;
#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::rc::Rc;

#[cfg(windows)]
use sepl_ast::{Expr, Stmt};
#[cfg(windows)]
use sepl_vm::gui_host::{install_gui_host, GuiHost};
#[cfg(windows)]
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
    let host = Rc::new(Win32Host::new());
    HOST_CELL.with(|c| *c.borrow_mut() = Some(host.clone()));
    install_gui_host(host);
}

#[cfg(windows)]
pub struct WindowData {
    pub name: String,
    pub is_main: bool,
    pub hwnd: isize,
    pub root_layout: Option<String>,
    pub statusbar: Option<isize>,
    pub statusbar_parts: usize,
    pub toolbar: Option<isize>,
    pub bg: u32,
    pub shown: bool,
}

#[cfg(windows)]
#[derive(Clone)]
pub struct LayoutNode {
    pub kind: String,
    pub parent_window: String,
    pub children: Vec<LayoutChild>,
}

#[cfg(windows)]
#[derive(Clone)]
pub enum LayoutChild {
    Widget(String),
    Layout(String),
    Separator,
}

#[cfg(windows)]
#[derive(Clone)]
pub struct WidgetInfo {
    pub hwnd: isize,
    pub kind: String,
    pub align: Option<String>,
    pub id: u32,
    pub buddy: Option<isize>,
    pub bg: Option<u32>,
    pub fg: Option<u32>,
}

#[cfg(windows)]
#[derive(Clone, Default)]
pub struct EditorState {
    pub theme: String,
    pub language: String,
    pub font_name: Option<String>,
    pub font_size: Option<f64>,
}

#[cfg(windows)]
pub struct GuiState {
    pub windows: HashMap<String, WindowData>,
    pub widgets: HashMap<String, WidgetInfo>,
    pub layouts: HashMap<String, LayoutNode>,
    pub menus: HashMap<String, isize>,
    pub menu_handlers: HashMap<u32, (String, Rc<Vec<Stmt>>)>,
    pub control_handlers: HashMap<(String, String), Rc<Vec<Stmt>>>,
    pub statusbars: HashMap<String, isize>,
    pub statusbar_parts: HashMap<String, usize>,
    pub toolbars: HashMap<String, isize>,
    pub tabs: HashMap<String, (usize, String)>,
    pub fonts: Vec<isize>,
    pub id_names: HashMap<u32, String>,
    pub tree_state: HashMap<String, isize>,
    pub widget_by_hwnd: HashMap<isize, String>,
    pub menu_bars: HashMap<String, isize>,
    pub current_window: String,
    pub next_id: u32,
    pub editor_state: HashMap<String, EditorState>,
}

#[cfg(windows)]
impl GuiState {
    pub fn new() -> Self {
        GuiState {
            windows: HashMap::new(),
            widgets: HashMap::new(),
            layouts: HashMap::new(),
            menus: HashMap::new(),
            menu_handlers: HashMap::new(),
            control_handlers: HashMap::new(),
            statusbars: HashMap::new(),
            statusbar_parts: HashMap::new(),
            toolbars: HashMap::new(),
            tabs: HashMap::new(),
            fonts: Vec::new(),
            id_names: HashMap::new(),
            tree_state: HashMap::new(),
            widget_by_hwnd: HashMap::new(),
            menu_bars: HashMap::new(),
            current_window: String::new(),
            next_id: 2000,
            editor_state: HashMap::new(),
        }
    }
}

#[cfg(windows)]
thread_local! {
    static HOST_CELL: RefCell<Option<Rc<Win32Host>>> = const { RefCell::new(None) };
}

#[cfg(windows)]
pub fn host_cell() -> Option<Rc<Win32Host>> {
    HOST_CELL.with(|h| h.borrow().clone())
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
