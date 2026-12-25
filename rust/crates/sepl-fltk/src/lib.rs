//! FLTK GUI backend for SEPL (cross-platform, native widgets).
//!
//! Implements the VM's `GuiHost` trait with real FLTK widgets: each SEPL
//! window is a native OS window with its own menu bar, toolbar, statusbar
//! and widget tree. Dialogs use FLTK's blocking native dialogs, so SEPL
//! code stays synchronous. Without a display (headless), `create a window`
//! raises a SEPL error so GUI programs can degrade gracefully
//! (mirrors sepl.py's behaviour without tkinter/a display).

mod controls;
mod dialogs;
mod props;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use fltk::app;
use fltk::prelude::*;

use sepl_ast::{Expr, Stmt};
use sepl_vm::gui_host::{install_gui_host, GuiHost};
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};

pub type Vars = HashMap<String, Value>;

pub fn err(message: impl Into<String>, line: usize) -> SeplError {
    SeplError::runtime(message, line)
}

pub fn rt(message: impl Into<String>, line: usize) -> SeplError {
    SeplError::runtime(message, line)
}

pub fn display_available() -> bool {
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        return true;
    }
    std::env::var("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
        || std::env::var("WAYLAND_DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
}

// ---------------------------------------------------------------------------
// widget bookkeeping
// ---------------------------------------------------------------------------

pub enum Widget {
    Button(fltk::button::Button),
    Check(fltk::button::CheckButton),
    Input(fltk::input::Input),
    Multiline(fltk::input::MultilineInput),
    Label(fltk::frame::Frame),
    Choice(fltk::menu::Choice),
    List(fltk::browser::Browser),
    ListView(fltk::browser::Browser),
    Slider(fltk::valuator::HorValueSlider),
    Spinner(fltk::misc::Spinner),
    Progress(fltk::misc::Progress),
    Tree(fltk::tree::Tree),
    Help(fltk::misc::HelpView),
    Image(fltk::frame::Frame),
    ToolbarHolder(fltk::group::Group),
    BranchHolder,
}

pub enum Layout {
    Pack(fltk::group::Pack),
    Group(fltk::group::Group),
    Tabs(fltk::group::Tabs),
}

pub struct WindowState {
    pub win: fltk::window::DoubleWindow,
    pub menu_bar: Option<fltk::menu::MenuBar>,
    pub toolbar: Option<fltk::group::Group>,
    pub cursor_y: i32,
    pub title: String,
    pub shown: bool,
}

#[derive(Clone)]
pub enum MenuEntry {
    Item { label: String, id: u64 },
    Separator,
    Submenu { label: String, id: u64, items: Vec<MenuEntry> },
}

pub struct HostState {
    pub windows: HashMap<String, WindowState>,
    pub widgets: HashMap<String, Widget>,
    pub layouts: HashMap<String, Layout>,
    pub tab_pages: HashMap<String, Vec<String>>,
    pub trees: HashMap<String, Vec<TreeNode>>,
    pub current_branch: HashMap<String, Vec<usize>>,
    pub list_columns: HashMap<String, Vec<String>>,
    pub list_rows: HashMap<String, Vec<Vec<String>>>,
    pub statusbars: HashMap<String, Vec<fltk::frame::Frame>>,
    pub menus: Vec<MenuTop>,
    pub handlers: HashMap<(String, String), (usize, Rc<Vec<Stmt>>)>,
    pub menu_handlers: HashMap<u64, (String, usize, Rc<Vec<Stmt>>)>,
    pub current_window: String,
    pub last_menu_label: String,
    pub cancel_close: Cell<bool>,
    pub running: Cell<bool>,
    pub next_id: u64,
}

pub struct MenuTop {
    pub name: String,
    pub window: String,
    pub label: String,
    pub id: u64,
    pub items: Vec<MenuEntry>,
}

#[derive(Clone)]
pub struct TreeNode {
    pub label: String,
    pub children: Vec<TreeNode>,
}

#[derive(Clone)]
pub struct SeplEvent {
    pub widget: String,
    pub event: String,
    pub menu_id: u64,
}

pub struct FltkHost {
    pub state: RefCell<HostState>,
    pub tx: app::Sender<SeplEvent>,
}

thread_local! {
    static HOST_CELL: RefCell<Option<Rc<FltkHost>>> = const { RefCell::new(None) };
}

/// Register the FLTK backend as the VM's GUI host.
pub fn install() {
    let (tx, _) = app::channel::<SeplEvent>();
    let host = Rc::new(FltkHost {
        state: RefCell::new(HostState {
            windows: HashMap::new(),
            widgets: HashMap::new(),
            layouts: HashMap::new(),
            tab_pages: HashMap::new(),
            trees: HashMap::new(),
            current_branch: HashMap::new(),
            list_columns: HashMap::new(),
            list_rows: HashMap::new(),
            statusbars: HashMap::new(),
            menus: Vec::new(),
            handlers: HashMap::new(),
            menu_handlers: HashMap::new(),
            current_window: String::new(),
            last_menu_label: String::new(),
            cancel_close: Cell::new(false),
            running: Cell::new(false),
            next_id: 0,
        }),
        tx,
    });
    HOST_CELL.with(|c| *c.borrow_mut() = Some(host.clone()));
    install_gui_host(host);
}

impl GuiHost for FltkHost {
    fn execute_gui(&self, interp: &Interpreter, node: &Stmt, env: &mut Vars)
        -> PResult<Value> {
        execute_gui(self, interp, node, env)
    }

    fn eval_gui(&self, interp: &Interpreter, node: &Expr, env: &mut Vars)
        -> PResult<Value> {
        props::eval_gui(self, interp, node, env)
    }

    fn available(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// event loop
// ---------------------------------------------------------------------------

fn any_window_visible(st: &HostState) -> bool {
    st.windows.values().any(|w| w.win.shown() && w.win.visible())
}

fn run_event_loop(host: &FltkHost) {
    let rx = app::Receiver::<SeplEvent>::get();
    while app::wait() {
        while let Some(ev) = rx.recv() {
            dispatch_event(host, &ev);
        }
        if !any_window_visible(&host.state.borrow()) {
            break;
        }
    }
    host.state.borrow().running.set(false);
}

pub fn dispatch_event(host: &FltkHost, ev: &SeplEvent) {
    if ev.menu_id != 0 {
        let entry = {
            let st = host.state.borrow();
            st.menu_handlers.get(&ev.menu_id)
                .map(|(l, pid, b)| (l.clone(), *pid, b.clone()))
        };
        if let Some((label, pid, body)) = entry {
            if let Some(interp) = sepl_vm::interpreter_by_id(pid) {
                host.state.borrow_mut().last_menu_label = label.clone();
                run_handler(&interp, &body);
            }
        }
        return;
    }
    let entry = {
        let st = host.state.borrow();
        st.handlers.get(&(ev.widget.clone(), ev.event.clone()))
            .map(|(pid, b)| (*pid, b.clone()))
    };
    if let Some((pid, body)) = entry {
        if let Some(interp) = sepl_vm::interpreter_by_id(pid) {
            run_handler(&interp, &body);
        }
    }
}

/// Run an event body like a task: locals seeded from globals, writes to
/// existing global names go straight to globals, new names merge back.
pub fn run_handler(interp: &Interpreter, body: &[Stmt]) {
    let mut env = interp.globals.borrow().clone();
    interp.scope_depth.set(interp.scope_depth.get() + 1);
    let result = interp.run_block(body, &mut env);
    interp.scope_depth.set(interp.scope_depth.get() - 1);
    {
        let mut g = interp.globals.borrow_mut();
        for (k, v) in env.iter() {
            g.insert(k.clone(), v.clone());
        }
    }
    if let Err(e) = result {
        let report = interp.format_error(&e);
        (interp.stdout_fn)(&report);
        sepl_vm::errors::log_error(&report);
    }
}

// ---------------------------------------------------------------------------
// statements
// ---------------------------------------------------------------------------

pub fn execute_gui(host: &FltkHost, interp: &Interpreter, node: &Stmt, env: &mut Vars)
    -> PResult<Value> {
    match node {
        Stmt::CreateWindow { name, line } => {
            if !display_available() {
                return Err(rt(
                    "A display is not available, so a window cannot be created", *line)
                    .with_code("E3000", None));
            }
            app::App::default();
            let key = name.to_ascii_lowercase();
            let is_main = host.state.borrow().windows.is_empty();
            let (w, h) = if is_main { (900, 640) } else { (640, 480) };
            let mut win = fltk::window::DoubleWindow::new(100, 100, w, h, "SEPL");
            win.end();
            let key2 = key.clone();
            win.set_callback(move |w| {
                if let Some(host) = HOST_CELL.with(|c| c.borrow().clone()) {
                    host.state.borrow_mut().cancel_close.set(false);
                    dispatch_event(host.as_ref(), &SeplEvent {
                        widget: key2.clone(), event: "closed".into(), menu_id: 0,
                    });
                    if !host.state.borrow().cancel_close.get() {
                        w.hide();
                    }
                } else {
                    w.hide();
                }
            });
            host.state.borrow_mut().windows.insert(key.clone(), WindowState {
                win,
                menu_bar: None,
                toolbar: None,
                cursor_y: 10,
                title: "SEPL".into(),
                shown: false,
            });
            host.state.borrow_mut().current_window = key;
            Ok(Value::Nothing)
        }
        Stmt::CreateLayout { kind, name, parent, line } => {
            let window = parent.clone().unwrap_or_else(|| {
                host.state.borrow().current_window.clone()
            });
            let wkey = window.to_ascii_lowercase();
            let key = name.to_ascii_lowercase();
            let parent_layout = {
                let st = host.state.borrow();
                if st.windows.contains_key(&wkey) {
                    None
                } else if st.layouts.contains_key(&wkey) {
                    Some(wkey.clone())
                } else {
                    return Err(err(format!(
                        "No window or layout named '{}'", window), *line));
                }
            };
            let mut st = host.state.borrow_mut();
            let (x, y, wd, ht) = match &parent_layout {
                None => {
                    let wst = st.windows.get_mut(&wkey).unwrap();
                    let v = (10, wst.cursor_y, wst.win.w() - 20,
                             (wst.win.h() - 10 - wst.cursor_y).max(60));
                    v
                }
                Some(lkey) => match st.layouts.get(lkey) {
                    Some(Layout::Tabs(t)) => (t.x(), t.y(), t.w(), t.h()),
                    Some(Layout::Pack(p)) => (p.x(), p.y(), p.w(), 200),
                    Some(Layout::Group(g)) => (g.x(), g.y(), g.w(), g.h()),
                    None => (10, 40, 800, 300),
                },
            };
            let lay = match kind.as_str() {
                "row" => {
                    let mut p = fltk::group::Pack::new(x, y, wd, 30, "");
                    p.set_type(fltk::group::PackType::Horizontal);
                    p.set_spacing(5);
                    p.end();
                    if let Some(lkey) = &parent_layout {
                        if let Some(Layout::Pack(p2)) = st.layouts.get_mut(lkey) {
                            p2.add(&p);
                        } else if let Some(Layout::Group(g2)) = st.layouts.get_mut(lkey) {
                            g2.add(&p);
                        }
                    }
                    Layout::Pack(p)
                }
                "col" | "grid" => {
                    let mut p = fltk::group::Pack::new(x, y, wd, ht, "");
                    p.set_spacing(5);
                    p.end();
                    if let Some(lkey) = &parent_layout {
                        if let Some(Layout::Pack(p2)) = st.layouts.get_mut(lkey) {
                            p2.add(&p);
                        } else if let Some(Layout::Group(g2)) = st.layouts.get_mut(lkey) {
                            g2.add(&p);
                        }
                    }
                    Layout::Pack(p)
                }
                "tab" => {
                    let t = fltk::group::Tabs::new(x, y, wd, ht, "");
                    t.end();
                    if let Some(lkey) = &parent_layout {
                        if let Some(Layout::Pack(p2)) = st.layouts.get_mut(lkey) {
                            p2.add(&t);
                        } else if let Some(Layout::Group(g2)) = st.layouts.get_mut(lkey) {
                            g2.add(&t);
                        }
                    } else {
                        let wst = st.windows.get_mut(&wkey).unwrap();
                        wst.win.add(&t);
                        wst.cursor_y += ht + 10;
                    }
                    Layout::Tabs(t)
                }
                _ => {
                    let g = fltk::group::Group::new(x, y, wd, ht, "");
                    g.end();
                    if let Some(lkey) = &parent_layout {
                        if let Some(Layout::Pack(p2)) = st.layouts.get_mut(lkey) {
                            p2.add(&g);
                        } else if let Some(Layout::Group(g2)) = st.layouts.get_mut(lkey) {
                            g2.add(&g);
                        }
                    } else {
                        let wst = st.windows.get_mut(&wkey).unwrap();
                        wst.win.add(&g);
                        wst.cursor_y += ht + 10;
                    }
                    Layout::Group(g)
                }
            };
            st.layouts.insert(key, lay);
            Ok(Value::Nothing)
        }
        Stmt::AddControl { kind, name, target, text, align, line } => {
            controls::add_control(host, interp, kind, name, target, text, align, env, *line)
        }
        Stmt::AddMenu { name, label, line } => {
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            let win = host.state.borrow().current_window.clone();
            {
                let mut st = host.state.borrow_mut();
                let id = { st.next_id += 1; st.next_id };
                st.menus.push(MenuTop { name: name.clone(), window: win.clone(), label: text, id, items: Vec::new() });
            }
            props::rebuild_menu_bar(host, &win, *line)
        }
        Stmt::AddMenuItem { menu, label, shortcut, body, line } => {
            let mut text = interp.eval(label, env)?.to_text();
            let plain = text.clone();
            if let Some(sc) = shortcut {
                text = format!("{}\t{}", text, interp.eval(sc, env)?.to_text());
            }
            let (win, id) = {
                let mut st = host.state.borrow_mut();
                let id = { st.next_id += 1; st.next_id };
                let mkey = menu.to_ascii_lowercase();
                let m = st.menus.iter_mut()
                    .find(|m| m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey)
                    .ok_or_else(|| err(format!("No menu named '{}'", menu), *line))?;
                m.items.push(MenuEntry::Item { label: text, id });
                (m.window.clone(), id)
            };
            host.state.borrow_mut().menu_handlers.insert(id,
                (plain, sepl_vm::interpreter_id(interp), Rc::new(body.clone())));
            props::rebuild_menu_bar(host, &win, *line)
        }
        Stmt::AddSubmenu { name, label, parent, line } => {
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            let win = {
                let mut st = host.state.borrow_mut();
                let id = { st.next_id += 1; st.next_id };
                let pkey = parent.to_ascii_lowercase();
                let parent_menu = st.menus.iter_mut()
                    .find(|m| m.name.to_ascii_lowercase() == pkey
                        || m.label.to_ascii_lowercase() == pkey)
                    .ok_or_else(|| err(format!("No menu named '{}'", parent), *line))?;
                parent_menu.items.push(MenuEntry::Submenu {
                    label: text, id, items: Vec::new(),
                });
                parent_menu.window.clone()
            };
            props::rebuild_menu_bar(host, &win, *line)
        }
        Stmt::MenuSeparator { menu, line } => {
            let win = {
                let mut st = host.state.borrow_mut();
                let mkey = menu.to_ascii_lowercase();
                let m = st.menus.iter_mut()
                    .find(|m| m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey)
                    .ok_or_else(|| err(format!("No menu named '{}'", menu), *line))?;
                m.items.push(MenuEntry::Separator);
                m.window.clone()
            };
            props::rebuild_menu_bar(host, &win, *line)
        }
        Stmt::ClearMenu { menu, line } => {
            let win = {
                let mut st = host.state.borrow_mut();
                let mkey = menu.to_ascii_lowercase();
                let mut win = st.current_window.clone();
                if let Some(m) = st.menus.iter_mut()
                    .find(|m| m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey)
                {
                    m.items.clear();
                    win = m.window.clone();
                }
                win
            };
            props::rebuild_menu_bar(host, &win, *line)
        }
        Stmt::MsgBox { kind, message, .. } => {
            let msg = interp.eval(message, env)?.to_text();
            dialogs::msg_box(kind, &msg, interp);
            Ok(Value::Nothing)
        }
        Stmt::RemoveTab { tab, notebook, line } => {
            let tkey = tab.to_ascii_lowercase();
            let nkey = notebook.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let pages = st.tab_pages.get_mut(&nkey)
                .ok_or_else(|| err(format!("No notebook named '{}'", notebook), *line))?;
            let idx = pages.iter().position(|p| *p == tkey)
                .ok_or_else(|| err(
                    format!("No tab called '{}' in '{}'", tab, notebook), *line)
                    .with_code("E2100", None))?;
            pages.remove(idx);
            st.layouts.remove(&tkey);
            Ok(Value::Nothing)
        }
        Stmt::AddTool { toolbar, name, label, body, line, .. } => {
            controls::add_tool(host, interp, toolbar, name, label, body, env, *line)
        }
        Stmt::CreateStatusbar { name, win, fields, line } => {
            let window = match win {
                Some(w) if !w.is_empty() => w.clone(),
                _ => host.state.borrow().current_window.clone(),
            };
            controls::add_statusbar(host, name.clone(), &window, *fields, *line)
        }
        Stmt::SetWindowProp { window, prop, value, line } => {
            props::set_window_prop(host, interp, window, prop, value, env, *line)
        }
        Stmt::SetControlProp { control, prop, value, line } => {
            props::set_prop(host, interp, control, prop, value, env, *line)
        }
        Stmt::ShowWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let w = st.windows.get_mut(&key)
                .ok_or_else(|| err(format!("No window named '{}'", name), *line))?;
            w.shown = true;
            w.win.show();
            w.win.redraw();
            Ok(Value::Nothing)
        }
        Stmt::CloseWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            if !host.state.borrow().windows.contains_key(&key) {
                return Err(err(format!("No window named '{}'", name), *line));
            }
            host.state.borrow_mut().cancel_close.set(false);
            dispatch_event(host, &SeplEvent {
                widget: key.clone(), event: "closed".into(), menu_id: 0,
            });
            let veto = host.state.borrow().cancel_close.get();
            if veto {
                return Ok(Value::Nothing);
            }
            let mut st = host.state.borrow_mut();
            if let Some(w) = st.windows.get_mut(&key) {
                w.win.hide();
                w.shown = false;
            }
            Ok(Value::Nothing)
        }
        Stmt::CenterWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let mut st = host.state.borrow_mut();
            let w = st.windows.get_mut(&key)
                .ok_or_else(|| err(format!("No window named '{}'", name), *line))?;
            let (sw, sh) = app::screen_size();
            let (ww, wh) = (w.win.w(), w.win.h());
            let x = ((sw as i32) - ww) / 2;
            let y = ((sh as i32) - wh) / 2;
            w.win.set_pos(x.max(0), y.max(0));
            Ok(Value::Nothing)
        }
        Stmt::AutofitWindow { .. } => Ok(Value::Nothing),
        Stmt::CancelClose(_) => {
            host.state.borrow().cancel_close.set(true);
            Ok(Value::Nothing)
        }
        Stmt::BindEvent { widget, event, body, .. } => {
            controls::bind_event(host, interp, widget, event, body)
        }
        Stmt::EditorEditOp { widget, op, line } => {
            controls::editor_edit_op(host, widget, op, *line)
        }
        Stmt::GoToLine { widget, line_no, line } => {
            let n = interp.eval(line_no, env)?.as_f64()
                .ok_or_else(|| rt("Expected a number", *line))?;
            controls::go_to_line(host, widget, n as i64, *line)
        }
        Stmt::RunEventLoop { name, .. } => {
            if let Some(n) = name {
                host.state.borrow_mut().current_window = n.to_ascii_lowercase();
            }
            if host.state.borrow().running.get() {
                // An event loop is already running; this window is serviced
                // by it (mirrors the shared-loop behaviour of sepl.py).
                return Ok(Value::Nothing);
            }
            host.state.borrow().running.set(true);
            {
                let mut st = host.state.borrow_mut();
                let any_shown = st.windows.values().any(|w| w.shown);
                if !any_shown {
                    let first = st.windows.keys().next().cloned();
                    if let Some(f) = first {
                        if let Some(w) = st.windows.get_mut(&f) {
                            w.shown = true;
                            w.win.show();
                        }
                    }
                }
            }
            run_event_loop(host);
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
                return controls::create_toolbar(host, tname, &win, *line);
            }
            Ok(Value::Nothing)
        }
        other => Err(err(
            format!("GUI statement not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}
