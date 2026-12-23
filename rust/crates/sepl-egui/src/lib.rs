//! egui GUI backend for SEPL (cross-platform).
//!
//! Implements the VM's `GuiHost` trait with an immediate-mode egui/eframe
//! interface: one native OS window hosts every SEPL window as a floating,
//! movable, resizable egui window with its own menus, toolbar, statusbar and
//! layout tree. Event handlers and dialogs stay synchronous from the VM's
//! point of view.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::gui_host::{install_gui_host, GuiHost};
use sepl_vm::value::SeplError;
use sepl_vm::{PResult, Interpreter, Value};

mod app;
mod dialogs;
mod markdown;
mod state;
mod widgets;

pub use state::*;

use app::SeplApp;
use state::{attach_layout, create_menu, create_submenu, create_toolbar, dispatch,
            editor_edit_op, go_to_line, set_window_prop};
use widgets::{add_control, add_statusbar, read_widget, set_prop};

pub struct EguiHost {
    pub state: RefCell<GuiState>,
}

impl EguiHost {
    pub fn new() -> Self {
        EguiHost { state: RefCell::new(GuiState::new()) }
    }
}

impl Default for EguiHost {
    fn default() -> Self {
        Self::new()
    }
}

thread_local! {
    pub(crate) static HOST_CELL: RefCell<Option<Rc<EguiHost>>> = const { RefCell::new(None) };
}

pub fn host_cell() -> Option<Rc<EguiHost>> {
    HOST_CELL.with(|h| h.borrow().clone())
}

/// Register the egui backend as the VM's GUI host.
pub fn install() {
    let host = Rc::new(EguiHost::new());
    HOST_CELL.with(|c| *c.borrow_mut() = Some(host.clone()));
    install_gui_host(host);
}

impl GuiHost for EguiHost {
    fn execute_gui(&self, interp: &Interpreter, node: &Stmt, env: &mut HashMap<String, Value>)
        -> PResult<Value> {
        execute_gui(self, interp, node, env)
    }

    fn eval_gui(&self, interp: &Interpreter, node: &Expr, env: &mut HashMap<String, Value>)
        -> PResult<Value> {
        eval_gui(self, interp, node, env)
    }

    fn available(&self) -> bool {
        true
    }
}

fn err(message: impl Into<String>, line: usize) -> SeplError {
    SeplError::runtime(message, line)
}

type Vars = HashMap<String, Value>;

pub fn execute_gui(host: &EguiHost, interp: &Interpreter, node: &Stmt,
                   env: &mut Vars) -> PResult<Value> {
    match node {
        Stmt::CreateWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let is_main = host.state.borrow().window_order.is_empty();
            host.state.borrow_mut().windows.insert(
                key.clone(),
                WindowState {
                    key: key.clone(),
                    title: "SEPL".into(),
                    size: (900.0, 640.0),
                    pos: None,
                    open: true,
                    shown: false,
                    bg: None,
                    is_main,
                    owner: sepl_vm::interpreter_id(interp),
                    centered: false,
                    root_layout: None,
                    menus: Vec::new(),
                    toolbar: None,
                    statusbar: None,
                },
            );
            let mut st = host.state.borrow_mut();
            st.window_order.push(key.clone());
            st.current_window = key;
            let _ = line;
            Ok(Value::Nothing)
        }
        Stmt::CreateLayout { kind, name, parent, line } => {
            let window = parent.clone().unwrap_or_else(|| {
                host.state.borrow().current_window.clone()
            });
            let wl = window.to_ascii_lowercase();
            let key = name.to_ascii_lowercase();
            if kind != "tab" {
                host.state.borrow_mut().layouts.insert(
                    key.clone(),
                    LayoutState {
                        key: key.clone(),
                        kind: kind.clone(),
                        window: wl.clone(),
                        children: Vec::new(),
                        open: true,
                        width: None,
                        height: None,
                    },
                );
            }
            if kind == "tab" {
                return add_control(host, interp, "tab", &Some(name.clone()),
                                   &wl, &None, &None, env, *line);
            }
            attach_layout(host, &wl, &key, *line)?;
            Ok(Value::Nothing)
        }
        Stmt::AddControl { kind, name, target, text, align, line } => {
            add_control(host, interp, kind, name, target, text, align, env, *line)
        }
        Stmt::AddMenu { name, label, line } => {
            create_menu(host, interp, name.clone(), label, env, *line)
        }
        Stmt::AddMenuItem { menu, label, shortcut, body, line } => {
            let mut text = interp.eval(label, env)?.to_text();
            if let Some(sc) = shortcut {
                text = format!("{}\t{}", text, interp.eval(sc, env)?.to_text());
            }
            let plain = interp.eval(label, env)?.to_text();
            let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
            let mkey = menu.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let m = st.menus.get_mut(&mkey).ok_or_else(|| {
                err(format!("No menu named '{}'", menu), *line)
            })?;
            m.items.push(MenuItem::Item { label: text, id });
            st.menu_handlers.insert(id,
                (plain, sepl_vm::interpreter_id(interp), Rc::new(body.clone())));
            Ok(Value::Nothing)
        }
        Stmt::AddSubmenu { name, label, parent, line } => {
            create_submenu(host, interp, name.clone(), parent, label, env, *line)
        }
        Stmt::MenuSeparator { menu, line } => {
            let mkey = menu.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let m = st.menus.get_mut(&mkey)
                .ok_or_else(|| err(format!("No menu named '{}'", menu), *line))?;
            m.items.push(MenuItem::Separator);
            let _ = line;
            Ok(Value::Nothing)
        }
        Stmt::ClearMenu { menu, line } => {
            let mkey = menu.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            if let Some(m) = st.menus.get_mut(&mkey) {
                m.items.clear();
            }
            let _ = line;
            Ok(Value::Nothing)
        }
        Stmt::MsgBox { kind, message, .. } => {
            let msg = interp.eval(message, env)?.to_text();
            dialogs::msg_box(kind, &msg);
            Ok(Value::Nothing)
        }
        Stmt::RemoveTab { tab, notebook, line } => {
            let tkey = tab.to_ascii_lowercase();
            let nkey = notebook.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let pages = st.tab_order.get_mut(&nkey).ok_or_else(|| {
                err(format!("No notebook named '{}'", notebook), *line)
            })?;
            let idx = pages.iter().position(|p| *p == tkey).ok_or_else(|| {
                err(format!("No tab called '{}' in '{}'", tab, notebook), *line)
                    .with_code("E2100", None)
            })?;
            pages.remove(idx);
            st.tab_pages.remove(&tkey);
            st.tab_labels.remove(&tkey);
            st.layouts.remove(&tkey);
            Ok(Value::Nothing)
        }
        Stmt::AddTool { toolbar, name, label, body, line, .. } => {
            let tkey = toolbar.to_ascii_lowercase();
            let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            let mut st = host.state.borrow_mut();
            let tb = st.toolbars.get_mut(&tkey).ok_or_else(|| {
                err(format!("No toolbar named '{}'", toolbar), *line)
            })?;
            tb.tools.push(ToolEntry::Button(text.clone(), id));
            let order = st.window_order.clone();
            for k in order {
                if let Some(w) = st.windows.get_mut(&k) {
                    if let Some(tb2) = w.toolbar.as_mut() {
                        if tb2.name.eq_ignore_ascii_case(&tkey) {
                            tb2.tools.push(ToolEntry::Button(text.clone(), id));
                        }
                    }
                }
            }
            st.control_handlers.insert(
                (name.to_ascii_lowercase(), "clicked".into()),
                (sepl_vm::interpreter_id(interp), Rc::new(body.clone())));
            Ok(Value::Nothing)
        }
        Stmt::CreateStatusbar { name, win, fields, line } => {
            let window = win.clone().unwrap_or_default();
            let window = if window.is_empty() {
                host.state.borrow().current_window.clone()
            } else {
                window
            };
            add_statusbar(host, name.clone(), &window, *fields, *line)
        }
        Stmt::SetWindowProp { window, prop, value, line } => {
            set_window_prop(host, interp, window, prop, value, env, *line)
        }
        Stmt::SetControlProp { control, prop, value, line } => {
            set_prop(host, interp, control, prop, value, env, *line)
        }
        Stmt::ShowWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let w = st.windows.get_mut(&key)
                .ok_or_else(|| err(format!("No window named '{}'", name), *line))?;
            w.shown = true;
            Ok(Value::Nothing)
        }
        Stmt::CloseWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            if !host.state.borrow().windows.contains_key(&key) {
                return Err(err(format!("No window named '{}'", name), *line));
            }
            host.state.borrow_mut().cancel_close = false;
            dispatch(host, &key, "closed");
            let veto = host.state.borrow().cancel_close;
            if veto {
                return Ok(Value::Nothing);
            }
            state::close_window(host, &key);
            Ok(Value::Nothing)
        }
        Stmt::CenterWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let w = st.windows.get_mut(&key)
                .ok_or_else(|| err(format!("No window named '{}'", name), *line))?;
            w.pos = None;
            w.centered = true;
            Ok(Value::Nothing)
        }
        Stmt::AutofitWindow { .. } => Ok(Value::Nothing),
        Stmt::CancelClose(_) => {
            host.state.borrow_mut().cancel_close = true;
            Ok(Value::Nothing)
        }
        Stmt::BindEvent { widget, event, body, .. } => {
            host.state.borrow_mut().control_handlers.insert(
                (widget.to_ascii_lowercase(), event.to_ascii_lowercase()),
                (sepl_vm::interpreter_id(interp), Rc::new(body.clone())));
            Ok(Value::Nothing)
        }
        Stmt::EditorEditOp { widget, op, line } => {
            editor_edit_op(host, widget, op, *line)
        }
        Stmt::GoToLine { widget, line_no, line } => {
            let n = state::eval_num(interp, line_no, env, *line)?;
            go_to_line(host, widget, n as i64, *line)
        }
        Stmt::RunEventLoop { name, .. } => {
            if let Some(n) = name {
                host.state.borrow_mut().current_window = n.to_ascii_lowercase();
            }
            let mut st = host.state.borrow_mut();
            if st.running {
                // An eframe loop is already running; this window is serviced
                // by it (mirrors the shared-loop behaviour of sepl.py).
                return Ok(Value::Nothing);
            }
            st.running = true;
            let any_shown = st.windows.values().any(|w| w.shown);
            let first = if any_shown {
                None
            } else {
                st.window_order.first().cloned()
            };
            if let Some(f) = first {
                st.windows.get_mut(&f).map(|w| w.shown = true);
            }
            drop(st);
            app::run_app(host);
            Ok(Value::Nothing)
        }
        Stmt::Assign { value, line, .. }
                if matches!(value, Expr::Call { name, .. } if name == "__sepl_toolbar__") => {
            if let Expr::Call { args, .. } = value {
                let tname = match args.first() {
                    Some(Expr::Str(s, _)) => s.clone(),
                    _ => String::new(),
                };
                let mut win = match args.get(1) {
                    Some(Expr::Str(s, _)) => s.clone(),
                    _ => String::new(),
                };
                if win.is_empty() {
                    win = host.state.borrow().current_window.clone();
                }
                return create_toolbar(host, tname, &win, *line);
            }
            Ok(Value::Nothing)
        }
        other => Err(err(
            format!("GUI statement not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}

/// Resolve a control name: variables holding a widget name are followed
/// (mirrors sepl.py's `_resolve_widget_name`).
fn resolve_control(host: &EguiHost, control: &str, env: &Vars,
                   interp: &Interpreter) -> String {
    let key = control.to_ascii_lowercase();
    {
        let st = host.state.borrow();
        if st.widgets.contains_key(&key) || st.statusbars.contains_key(&key) {
            return key;
        }
    }
    let lookup = |v: Option<&Value>| -> Option<String> {
        v.map(|x| x.to_text().to_ascii_lowercase())
    };
    let from_env = lookup(env.get(control).or_else(|| env.get(&key)));
    let from_globals = {
        let g = interp.globals.borrow();
        lookup(g.get(control).or_else(|| g.get(&key)))
    };
    if let Some(tk) = from_env.or(from_globals) {
        let st = host.state.borrow();
        if st.widgets.contains_key(&tk) || st.statusbars.contains_key(&tk) {
            return tk;
        }
    }
    key
}

pub fn eval_gui(host: &EguiHost, interp: &Interpreter, node: &Expr,
                env: &mut Vars) -> PResult<Value> {
    match node {
        Expr::TextIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "text", *line)
        }
        Expr::ValueIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "value", *line)
        }
        Expr::SelectionIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "selection", *line)
        }
        Expr::CaretIn { control, part, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c,
                        if part == "column" { "caretcolumn" } else { "caretline" }, *line)
        }
        Expr::FileOpenDialog(_) => dialogs::file_dialog(false),
        Expr::FileSaveDialog(_) => dialogs::file_dialog(true),
        Expr::FolderDialog(_) => dialogs::folder_dialog(),
        Expr::ColorDialog(_) => dialogs::color_dialog(),
        Expr::MenuLabelText(_) => Ok(Value::Str(host.state.borrow().current_menu_text.clone())),
        Expr::AskDialog { kind, prompt, choices, .. } => {
            let p = interp.eval(prompt, env)?.to_text();
            let ch = match choices {
                Some(e) => match interp.eval(e, env)? {
                    Value::List(l) => l.borrow().iter().map(|v| v.to_text()).collect(),
                    v => vec![v.to_text()],
                },
                None => Vec::new(),
            };
            dialogs::ask_dialog(kind, &p, &ch)
        }
        other => Err(err(
            format!("GUI expression not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}
