//! SEPL GUI backend on RapidR's UI kernel (https://github.com/iBobX/RapidR,
//! MIT license, © the RapidR authors).
//!
//! Implements the VM's `GuiHost` trait on top of RapidR's retained-form
//! kernel: each SEPL window is a component tree (RFORM + children) read by
//! the kernel through a `Store`, driven by the winit desktop host. SEPL's
//! own computed-geometry layout engine (rows, columns, grids, tab pages)
//! is unchanged: it writes each component's Left/Top/Width/Height, and the
//! kernel draws from those, so contents follow the window size on resize.
//! Dialogs are the glue's kernel-drawn ones, so SEPL code stays
//! synchronous. Without a display the winit host runs headless, so GUI
//! programs still run (windows are virtual); `create a window` no longer
//! fails without a display.

mod controls;
mod dialogs;
mod props;
mod store;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::gui_host::{install_gui_host, GuiHost};
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};

use rapidr_ui_app::desktop::{Desktop, HostEvent};
use rapidr_ui_app::windows::WindowOp;
use rapidr_ui_host_winit::Host;

pub use store::{Rt, SeplStore};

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
// state
// ---------------------------------------------------------------------------

/// One child of a layout: a control, a nested layout, or a tab page.
#[derive(Clone)]
pub enum Child {
    Widget(String),
    Layout(String),
    TabPage(String),
}

pub struct LayoutModel {
    pub kind: String,
    pub window: String,
    pub children: Vec<Child>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

pub struct WindowState {
    pub root: String,
    pub title: String,
    pub shown: bool,
    pub menu_component: Option<String>,
    pub toolbar: Option<String>,
    pub last_w: i32,
    pub last_h: i32,
}

#[derive(Clone)]
pub enum MenuEntry {
    Item { label: String, id: u64 },
    Separator,
    Submenu { name: String, label: String, id: u64, items: Vec<MenuEntry> },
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

pub struct HostState {
    // the RapidR component registry
    pub comp_type: HashMap<String, &'static str>,
    pub parent: HashMap<String, String>,
    pub props: HashMap<String, HashMap<String, rapidr_value::Value>>,
    pub order: Vec<String>,
    // SEPL's semantic layer (as the fltk backend kept it)
    pub windows: HashMap<String, WindowState>,
    pub layouts: HashMap<String, LayoutModel>,
    pub widgets: HashMap<String, String>,
    pub tab_pages: HashMap<String, Vec<String>>,
    pub trees: HashMap<String, Vec<TreeNode>>,
    pub current_branch: HashMap<String, Vec<usize>>,
    pub list_columns: HashMap<String, Vec<String>>,
    pub list_rows: HashMap<String, Vec<Vec<String>>>,
    pub statusbars: HashMap<String, Vec<String>>,
    pub menus: Vec<MenuTop>,
    pub handlers: HashMap<(String, String), (usize, Rc<Vec<Stmt>>)>,
    pub menu_handlers: HashMap<String, (String, usize, Rc<Vec<Stmt>>)>,
    pub current_window: String,
    pub last_menu_label: String,
    pub cancel_close: Cell<bool>,
    pub running: Cell<bool>,
    pub next_id: u64,
}

impl HostState {
    fn new() -> Self {
        HostState {
            comp_type: HashMap::new(),
            parent: HashMap::new(),
            props: HashMap::new(),
            order: Vec::new(),
            windows: HashMap::new(),
            layouts: HashMap::new(),
            widgets: HashMap::new(),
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
        }
    }

    /// Creates a component of `rtype` under `parent` with `props`.
    pub fn create_component(&mut self, id: &str, rtype: &'static str,
                            parent: &str, props: Vec<(&str, rapidr_value::Value)>) {
        let key = id.to_ascii_lowercase();
        if !self.comp_type.contains_key(&key) {
            self.order.push(key.clone());
        }
        self.comp_type.insert(key.clone(), rtype);
        self.parent.insert(key.clone(), parent.to_ascii_lowercase());
        let mut map = HashMap::new();
        for (p, v) in props {
            map.insert(p.to_ascii_lowercase(), v);
        }
        self.props.insert(key.clone(), map);
        let _ = rapidr_value::objects::create(&key, rtype);
        if rtype == "RFORM" {
            // (the kernel asks the form's colour as BGR)
            rapidr_value::objects::set(&key, "color",
                &rapidr_value::v_int(0xF0F0F0u32 as i64));
        }
    }

    pub fn set_prop(&mut self, id: &str, prop: &str, value: rapidr_value::Value) {
        let key = id.to_ascii_lowercase();
        let p = prop.to_ascii_lowercase();
        let _ = rapidr_value::objects::set(&key, &p, &value);
        if let Some(map) = self.props.get_mut(&key) {
            map.insert(p, value);
        }
    }

    pub fn get_prop(&self, id: &str, prop: &str) -> Option<rapidr_value::Value> {
        self.props.get(&id.to_ascii_lowercase())
            .and_then(|m| m.get(&prop.to_ascii_lowercase())).cloned()
    }

    pub fn remove_component(&mut self, id: &str) {
        let key = id.to_ascii_lowercase();
        self.comp_type.remove(&key);
        self.parent.remove(&key);
        self.props.remove(&key);
        self.order.retain(|c| *c != key);
        let _ = rapidr_value::objects::remove(&key);
    }

    pub fn comp_type_of(&self, id: &str) -> Option<&'static str> {
        self.comp_type.get(&id.to_ascii_lowercase()).copied()
    }

    pub fn is_widget(&self, key: &str) -> bool {
        self.widgets.contains_key(key)
    }
}

thread_local! {
    static STATE: RefCell<Option<Rc<RefCell<HostState>>>> = const { RefCell::new(None) };
}

pub fn with_state<R>(f: impl FnOnce(&mut HostState) -> R) -> Option<R> {
    STATE.with(|s| {
        let cell = s.borrow().clone()?;
        let mut st = cell.borrow_mut();
        Some(f(&mut st))
    })
}

pub fn with_state_or<R>(default: R, f: impl FnOnce(&mut HostState) -> R) -> R {
    with_state(f).unwrap_or(default)
}

/// Register the RapidR backend as the VM's GUI host.
pub fn install() {
    let host = Rc::new(RefCell::new(HostState::new()));
    STATE.with(|c| *c.borrow_mut() = Some(host));
    install_gui_host(Rc::new(SeplHost));
}

struct SeplHost;

impl GuiHost for SeplHost {
    fn execute_gui(&self, interp: &Interpreter, node: &Stmt, env: &mut Vars)
        -> PResult<Value> {
        execute_gui(interp, node, env)
    }

    fn eval_gui(&self, interp: &Interpreter, node: &Expr, env: &mut Vars)
        -> PResult<Value> {
        props::eval_gui(interp, node, env)
    }

    fn available(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// the host facade (kernel + desktop + winit host)
// ---------------------------------------------------------------------------

pub struct Kern {
    pub host: Box<dyn Host>,
    pub desk: Desktop,
}

thread_local! {
    static KERN: RefCell<Option<Kern>> = const { RefCell::new(None) };
}

pub fn ensure_host() {
    if KERN.with(|k| k.borrow().is_some()) {
        return;
    }
    let headless = !display_available();
    let host = rapidr_ui_host_winit::new_host(headless, None);
    let mut desk = Desktop::new(Box::new(SeplClipboard));
    desk.default_scale = host.default_scale();
    // (a GUI test's script: RAPIDR_CAPTURE / RAPIDR_TEST_EVENTS drive it)
    if let Some(c) = rapidr_ui_app::testhooks::Capture::from_env() {
        desk.ignore_user = true;
        let next = rapidr_ui_kernel::tick::Instant::now()
            + std::time::Duration::from_secs_f64(c.delay.max(0.0));
        rapidr_ui_app::script::start(c, next);
    }
    KERN.with(|k| *k.borrow_mut() = Some(Kern { host, desk }));
}

struct SeplClipboard;

impl rapidr_ui_kernel::input::Clipboard for SeplClipboard {
    fn get_text(&mut self) -> Option<String> {
        None
    }
    fn set_text(&mut self, _text: &str) {}
}

pub fn with_kern<R>(f: impl FnOnce(&mut Kern) -> R) -> Option<R> {
    KERN.with(|k| {
        let mut b = k.borrow_mut();
        b.as_mut().map(f)
    })
}

/// What the program changed, into the kernel's forms.
pub fn sync_desk(kern: &mut Kern) {
    let store = SeplStore;
    let notify = rapidr_ui_app::windows::take_notify();
    let ops = rapidr_ui_app::windows::take_ops();
    let modal = rapidr_ui_app::forms::modal_forms();
    for op in ops {
        kern.desk.apply(&store, op, true, &spec_of);
    }
    kern.desk.sync_forms(&store, modal, notify);
}

fn spec_of(name: &str) -> rapidr_ui_app::desktop::WindowSpec {
    rapidr_ui_app::desktop::window_spec(Rt, name)
}

/// One step of the event pump: show pending windows, sync, pump, dispatch.
pub fn step(max_wait: Option<std::time::Duration>) {
    ensure_host();
    rapidr_ui_app::forms::show_pending(Rt);
    // the pump waits no longer than the nearest deadline (the kernel's,
    // the test script's) or a queued event
    let mut t = max_wait;
    let now = rapidr_ui_kernel::tick::Instant::now();
    {
        let mut at_most = |d: std::time::Duration| {
            t = Some(t.map_or(d, |cur: std::time::Duration| cur.min(d)));
        };
        if let Some(at) = rapidr_ui_app::script::next_step() {
            at_most(at.saturating_duration_since(now));
        }
        if let Some(at) = with_kern(|k| k.desk.next_wake()).flatten() {
            at_most(at.saturating_duration_since(now));
        }
        if with_kern(|k| !k.desk.events.is_empty()).unwrap_or(false) {
            at_most(std::time::Duration::ZERO);
        }
    }
    let t = t;
    with_kern(|k| {
        sync_desk(k);
        let Kern { host, desk } = k;
        host.pump(t, desk, &SeplStore);
    });
    rapidr_ui_app::script::step(Rt);
    dispatch_pending();
}

fn dispatch_pending() {
    let events = with_kern(|k| std::mem::take(&mut k.desk.events)).unwrap_or_default();
    for e in events {
        match e {
            HostEvent::Kernel(form, ev)
                if rapidr_ui_kernel::dialogs::is_dialog(&form) =>
            {
                rapidr_ui_app::dialogs::event(Rt, &form, ev);
            }
            HostEvent::Kernel(_, ev) => {
                // a resize re-runs SEPL's layout engine before anything fires
                if let rapidr_ui_kernel::KernelEvent::Resized(form, w, h) = &ev {
                    let key = form.to_ascii_lowercase();
                    let (w, h) = (*w as i32, *h as i32);
                    let changed = with_state(|st| {
                        match st.windows.get_mut(&key) {
                            Some(wst) => {
                                let changed = wst.last_w != w || wst.last_h != h;
                                wst.last_w = w;
                                wst.last_h = h;
                                changed
                            }
                            None => false,
                        }
                    }).unwrap_or(false);
                    if changed {
                        controls::relayout_window_pub(&key);
                        rapidr_ui_app::windows::invalidate();
                    }
                }
                rapidr_ui_app::dispatch::dispatch(Rt, ev);
            }
            HostEvent::Wake => {}
        }
    }
}

fn any_window_shown() -> bool {
    rapidr_ui_app::forms::any_shown()
}

fn run_event_loop() {
    while any_window_shown() {
        step(None);
    }
    with_state(|st| st.running.set(false));
}

// ---------------------------------------------------------------------------
// events
// ---------------------------------------------------------------------------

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

/// Fires a SEPL handler for `widget`/`event` (components and menu items).
pub fn fire_handler(widget: &str, event: &str) {
    let key = widget.to_ascii_lowercase();
    let ev = event.to_ascii_lowercase();
    let entry = with_state(|st| st.handlers.get(&(key.clone(), ev.clone()))
        .map(|(pid, b)| (*pid, b.clone()))).flatten();
    if std::env::var("SEPL_STEP_DEBUG").is_ok() {
        eprintln!("[handler] {} {} found={}", key, ev, entry.is_some());
    }
    if let Some((pid, body)) = entry {
        if let Some(interp) = sepl_vm::interpreter_by_id(pid) {
            run_handler(&interp, &body);
        }
    }
}

// ---------------------------------------------------------------------------
// statements
// ---------------------------------------------------------------------------

pub fn execute_gui(interp: &Interpreter, node: &Stmt, env: &mut Vars)
    -> PResult<Value> {
    match node {
        Stmt::CreateWindow { name, line } => {
            ensure_host();
            let key = name.to_ascii_lowercase();
            let is_main = with_state(|st| st.windows.is_empty()).unwrap_or(true);
            let (w, h) = if is_main { (900, 640) } else { (640, 480) };
            let root = format!("__root__{}", key);
            with_state(|st| {
                st.create_component(&key, "RFORM", "",
                    vec![("caption", rapidr_value::v_str("SEPL")),
                         ("left", rapidr_value::v_int(100)),
                         ("top", rapidr_value::v_int(100)),
                         ("width", rapidr_value::v_int(w as i64)),
                         ("height", rapidr_value::v_int(h as i64)),
                         ("visible", rapidr_value::v_bool(false))]);
                st.create_component(&root, "RPANEL", &key,
                    vec![("left", rapidr_value::v_int(0)),
                         ("top", rapidr_value::v_int(0)),
                         ("width", rapidr_value::v_int(w as i64)),
                         ("height", rapidr_value::v_int(h as i64))]);
                st.layouts.insert(root.clone(), LayoutModel {
                    kind: "col".into(),
                    window: key.clone(),
                    children: Vec::new(),
                    width: None,
                    height: None,
                    x: 0, y: 0, w, h,
                });
                st.windows.insert(key.clone(), WindowState {
                    root: root.clone(),
                    title: "SEPL".into(),
                    shown: false,
                    menu_component: None,
                    toolbar: None,
                    last_w: w,
                    last_h: h,
                });
                st.current_window = key.clone();
            });
            Ok(Value::Nothing)
        }
        Stmt::CreateLayout { kind, name, parent, line } => {
            controls::create_layout(kind, name, parent, *line)
        }
        Stmt::AddControl { kind, name, target, text, align, line } => {
            controls::add_control(interp, kind, name, target, text, align, env, *line)
        }
        Stmt::AddMenu { name, label, line } => {
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            let win = with_state(|st| st.current_window.clone()).unwrap_or_default();
            with_state(|st| {
                let id = { st.next_id += 1; st.next_id };
                st.menus.push(MenuTop {
                    name: name.clone(), window: win.clone(), label: text, id,
                    items: Vec::new(),
                });
            });
            props::rebuild_menu_bar(&win, *line)
        }
        Stmt::AddMenuItem { menu, label, shortcut, body, line } => {
            let mut text = interp.eval(label, env)?.to_text();
            let plain = text.clone();
            if let Some(sc) = shortcut {
                text = format!("{}\t{}", text, interp.eval(sc, env)?.to_text());
            }
            let item_id = format!("__mi_{}", {
                with_state(|st| { st.next_id += 1; st.next_id }).unwrap_or(0)
            });
            let win = with_state(|st| {
                let mkey = menu.to_ascii_lowercase();
                let mut added: Option<String> = None;
                for m in st.menus.iter_mut() {
                    if m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey
                    {
                        m.items.push(MenuEntry::Item { label: text.clone(), id: 0 });
                        added = Some(m.window.clone());
                        break;
                    }
                }
                if added.is_none() {
                    // a submenu anywhere in the tree
                    for m in st.menus.iter_mut() {
                        let win0 = m.window.clone();
                        if add_to_submenus(&mut m.items, &mkey,
                            MenuEntry::Item { label: text.clone(), id: 0 }, &win0)
                            .is_some()
                        {
                            added = Some(win0);
                            break;
                        }
                    }
                }
                match added {
                    Some(w) => {
                        st.menu_handlers.insert(item_id.clone(),
                            (plain, sepl_vm::interpreter_id(interp),
                             Rc::new(body.clone())));
                        Some(w)
                    }
                    None => None,
                }
            });
            match win.flatten() {
                Some(w) => props::rebuild_menu_bar(&w, *line),
                None => Err(err(format!("No menu named '{}'", menu), *line)),
            }
        }
        Stmt::AddSubmenu { name, label, parent, line } => {
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            let win = with_state(|st| {
                let id = { st.next_id += 1; st.next_id };
                let pkey = parent.to_ascii_lowercase();
                let entry = MenuEntry::Submenu {
                    name: name.clone(), label: text, id, items: Vec::new(),
                };
                let mut added: Option<String> = None;
                for m in st.menus.iter_mut() {
                    if m.name.to_ascii_lowercase() == pkey
                        || m.label.to_ascii_lowercase() == pkey
                    {
                        m.items.push(entry.clone());
                        added = Some(m.window.clone());
                        break;
                    }
                }
                if added.is_none() {
                    for m in st.menus.iter_mut() {
                        let win0 = m.window.clone();
                        if add_to_submenus(&mut m.items, &pkey, entry.clone(), &win0)
                            .is_some()
                        {
                            added = Some(win0);
                            break;
                        }
                    }
                }
                added
            });
            match win.flatten() {
                Some(w) => props::rebuild_menu_bar(&w, *line),
                None => Err(err(format!("No menu named '{}'", parent), *line)),
            }
        }
        Stmt::MenuSeparator { menu, line } => {
            let win = with_state(|st| {
                let mkey = menu.to_ascii_lowercase();
                let mut added: Option<String> = None;
                for m in st.menus.iter_mut() {
                    if m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey
                    {
                        m.items.push(MenuEntry::Separator);
                        added = Some(m.window.clone());
                        break;
                    }
                }
                if added.is_none() {
                    for m in st.menus.iter_mut() {
                        let win0 = m.window.clone();
                        if add_to_submenus(&mut m.items, &mkey,
                            MenuEntry::Separator, &win0).is_some()
                        {
                            added = Some(win0);
                            break;
                        }
                    }
                }
                added
            });
            match win.flatten() {
                Some(w) => props::rebuild_menu_bar(&w, *line),
                None => Err(err(format!("No menu named '{}'", menu), *line)),
            }
        }
        Stmt::ClearMenu { menu, line } => {
            let win = with_state(|st| {
                let mkey = menu.to_ascii_lowercase();
                let mut win = st.current_window.clone();
                let mut cleared = false;
                for m in st.menus.iter_mut() {
                    if m.name.to_ascii_lowercase() == mkey
                        || m.label.to_ascii_lowercase() == mkey
                    {
                        m.items.clear();
                        win = m.window.clone();
                        cleared = true;
                        break;
                    }
                }
                if !cleared {
                    clear_submenu(&mut st.menus, &mkey);
                }
                win
            }).unwrap_or_default();
            props::rebuild_menu_bar(&win, *line)
        }
        Stmt::MsgBox { kind, message, .. } => {
            let msg = interp.eval(message, env)?.to_text();
            dialogs::msg_box(kind, &msg, interp);
            Ok(Value::Nothing)
        }
        Stmt::RemoveTab { tab, notebook, line } => {
            let tkey = tab.to_ascii_lowercase();
            let nkey = notebook.to_ascii_lowercase();
            with_state(|st| {
                let pages = st.tab_pages.get_mut(&nkey)
                    .ok_or_else(|| err(format!("No notebook named '{}'", notebook), *line))?;
                let idx = pages.iter().position(|p| *p == tkey)
                    .ok_or_else(|| err(
                        format!("No tab called '{}' in '{}'", tab, notebook), *line)
                        .with_code("E2100", None))?;
                pages.remove(idx);
                st.remove_component(&tkey);
                st.layouts.remove(&tkey);
                // the tab model loses the caption at that index
                rapidr_value::objects::with_tabcontrol_mut(&nkey, |t| {
                    t.call("removetab", &[rapidr_value::v_int(idx as i64)]);
                });
                Ok(Value::Nothing)
            }).unwrap_or_else(|| Err(err(
                format!("No notebook named '{}'", notebook), *line)))
        }
        Stmt::AddTool { toolbar, name, label, body, line, .. } => {
            controls::add_tool(interp, toolbar, name, label, body, env, *line)
        }
        Stmt::CreateStatusbar { name, win, fields, line } => {
            let window = match win {
                Some(w) if !w.is_empty() => w.clone(),
                _ => with_state(|st| st.current_window.clone()).unwrap_or_default(),
            };
            controls::add_statusbar(name, &window, *fields, *line)
        }
        Stmt::SetWindowProp { window, prop, value, line } => {
            props::set_window_prop(interp, window, prop, value, env, *line)
        }
        Stmt::SetControlProp { control, prop, value, line } => {
            props::set_prop(interp, control, prop, value, env, *line)
        }
        Stmt::ShowWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let known = with_state(|st| st.windows.contains_key(&key)).unwrap_or(false);
            if !known {
                return Err(err(format!("No window named '{}'", name), *line));
            }
            with_state(|st| {
                if let Some(wst) = st.windows.get_mut(&key) {
                    wst.shown = true;
                }
                st.set_prop(&key, "visible", rapidr_value::v_bool(true));
                let (w, h) = match (st.get_prop(&key, "width"),
                                    st.get_prop(&key, "height")) {
                    (Some(w), Some(h)) => (w.to_i64() as i32, h.to_i64() as i32),
                    _ => (900, 640),
                };
                if let Some(wst) = st.windows.get_mut(&key) {
                    wst.last_w = w;
                    wst.last_h = h;
                }
            });
            controls::relayout_window_pub(&key);
            rapidr_ui_app::forms::show(Rt, &key);
            Ok(Value::Nothing)
        }
        Stmt::CloseWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let known = with_state(|st| st.windows.contains_key(&key)).unwrap_or(false);
            if !known {
                return Err(err(format!("No window named '{}'", name), *line));
            }
            with_state(|st| st.cancel_close.set(false));
            fire_handler(&key, "closed");
            let veto = with_state(|st| st.cancel_close.get()).unwrap_or(false);
            if veto {
                return Ok(Value::Nothing);
            }
            with_state(|st| {
                if let Some(wst) = st.windows.get_mut(&key) {
                    wst.shown = false;
                }
                st.set_prop(&key, "visible", rapidr_value::v_bool(false));
            });
            rapidr_ui_app::forms::hide(Rt, &key);
            Ok(Value::Nothing)
        }
        Stmt::CenterWindow { name, line } => {
            let key = name.to_ascii_lowercase();
            let known = with_state(|st| st.windows.contains_key(&key)).unwrap_or(false);
            if !known {
                return Err(err(format!("No window named '{}'", name), *line));
            }
            let (sw, sh) = with_kern(|k| (k.host.screen().0, k.host.screen().1))
                .unwrap_or((1280, 800));
            let (ww, wh) = with_state(|st| {
                let w = st.get_prop(&key, "width").map(|v| v.to_i64()).unwrap_or(800);
                let h = st.get_prop(&key, "height").map(|v| v.to_i64()).unwrap_or(600);
                (w, h)
            }).unwrap_or((800, 600));
            let x = ((sw - ww) / 2).max(0);
            let y = ((sh - wh) / 2).max(0);
            with_state(|st| {
                st.set_prop(&key, "left", rapidr_value::v_int(x));
                st.set_prop(&key, "top", rapidr_value::v_int(y));
            });
            rapidr_ui_app::windows::push_op(WindowOp::Position(key, (x, y)));
            Ok(Value::Nothing)
        }
        Stmt::AutofitWindow { .. } => Ok(Value::Nothing),
        Stmt::CancelClose(_) => {
            with_state(|st| st.cancel_close.set(true));
            Ok(Value::Nothing)
        }
        Stmt::BindEvent { widget, event, body, .. } => {
            controls::bind_event(interp, widget, event, body)
        }
        Stmt::EditorEditOp { widget, op, line } => {
            controls::editor_edit_op(widget, op, *line)
        }
        Stmt::GoToLine { widget, line_no, line } => {
            let n = interp.eval(line_no, env)?.as_f64()
                .ok_or_else(|| rt("Expected a number", *line))?;
            controls::go_to_line(widget, n as i64, *line)
        }
        Stmt::EditorSelectRange { widget, start, end, line } => {
            let a = interp.eval(start, env)?.as_f64()
                .ok_or_else(|| rt("Expected a number", *line))? as i64;
            let b = interp.eval(end, env)?.as_f64()
                .ok_or_else(|| rt("Expected a number", *line))? as i64;
            controls::select_range(widget, a, b, *line)
        }
        Stmt::RunEventLoop { name, .. } => {
            if let Some(n) = name {
                with_state(|st| st.current_window = n.to_ascii_lowercase());
            }
            let running = with_state(|st| st.running.get()).unwrap_or(false);
            if running {
                // An event loop is already running; this window is serviced
                // by it (mirrors the shared-loop behaviour of sepl.py).
                return Ok(Value::Nothing);
            }
            with_state(|st| st.running.set(true));
            let any_shown = with_state(|st| st.windows.values().any(|w| w.shown))
                .unwrap_or(false);
            if !any_shown {
                let first = with_state(|st| st.windows.keys().next().cloned())
                    .flatten();
                if let Some(first) = first {
                    with_state(|st| {
                        if let Some(wst) = st.windows.get_mut(&first) {
                            wst.shown = true;
                            st.set_prop(&first, "visible", rapidr_value::v_bool(true));
                        }
                    });
                    controls::relayout_window_pub(&first);
                    rapidr_ui_app::forms::show(Rt, &first);
                }
            }
            run_event_loop();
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
                    win = with_state(|st| st.current_window.clone()).unwrap_or_default();
                }
                return controls::create_toolbar(&tname, &win, *line);
            }
            Ok(Value::Nothing)
        }
        other => Err(err(
            format!("GUI statement not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}

fn add_to_submenus(items: &mut Vec<MenuEntry>, key: &str, entry: MenuEntry,
                   window: &str) -> Option<()> {
    for it in items.iter_mut() {
        if let MenuEntry::Submenu { name, label, items: sub, .. } = it {
            if name.to_ascii_lowercase() == key || label.to_ascii_lowercase() == key {
                sub.push(entry);
                return Some(());
            }
            if add_to_submenus(sub, key, entry.clone(), window).is_some() {
                return Some(());
            }
        }
    }
    None
}

fn clear_submenu(menus: &mut [MenuTop], key: &str) -> bool {
    for m in menus.iter_mut() {
        if clear_in(&mut m.items, key) {
            return true;
        }
    }
    false
}

fn clear_in(items: &mut Vec<MenuEntry>, key: &str) -> bool {
    for it in items.iter_mut() {
        if let MenuEntry::Submenu { name, label, items: sub, .. } = it {
            if name.to_ascii_lowercase() == key || label.to_ascii_lowercase() == key {
                sub.clear();
                return true;
            }
            if clear_in(sub, key) {
                return true;
            }
        }
    }
    false
}
