//! GUI model state shared between the VM thread and the eframe app.

use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};

use crate::err;
use crate::EguiHost;

pub type Vars = HashMap<String, Value>;

#[derive(Clone, Default)]
pub struct FontSpec {
    pub family: Option<String>,
    pub size: Option<f32>,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Clone)]
pub struct TreeNode {
    pub label: String,
    pub children: Vec<TreeNode>,
}

#[derive(Clone)]
pub struct WindowState {
    pub key: String,
    pub title: String,
    pub size: (f32, f32),
    pub pos: Option<(f32, f32)>,
    pub open: bool,
    pub shown: bool,
    pub bg: Option<[u8; 3]>,
    pub is_main: bool,
    pub owner: usize,
    pub centered: bool,
    pub root_layout: Option<String>,
    pub menus: Vec<MenuTop>,
    pub toolbar: Option<ToolbarState>,
    pub statusbar: Option<String>,
}

#[derive(Clone)]
pub struct MenuTop {
    pub label: String,
    pub id: u32,
    pub items: Vec<MenuItem>,
}

#[derive(Clone)]
pub enum MenuItem {
    Item { label: String, id: u32 },
    Separator,
    Sub { id: u32 },
}

#[derive(Clone)]
pub enum ToolEntry {
    Button(String, u32),
    Separator,
}

#[derive(Clone, Default)]
pub struct ToolbarState {
    pub name: String,
    pub tools: Vec<ToolEntry>,
}

#[derive(Clone)]
pub struct StatusbarState {
    pub name: String,
    pub window: String,
    pub parts: usize,
    pub texts: Vec<String>,
}

#[derive(Clone)]
pub struct LayoutState {
    pub key: String,
    pub kind: String,
    pub window: String,
    pub children: Vec<LayoutChild>,
    pub open: bool,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Clone)]
pub enum LayoutChild {
    Widget(String),
    Layout(String),
    Separator,
}

#[derive(Clone)]
pub struct WidgetState {
    pub key: String,
    pub kind: String,
    pub align: Option<String>,
    pub text: String,
    pub items: Vec<String>,
    pub selected: i32,
    pub num: f64,
    pub min: f64,
    pub max: f64,
    pub checked: bool,
    pub image: Option<String>,
    pub bg: Option<[u8; 3]>,
    pub fg: Option<[u8; 3]>,
    pub font: Option<FontSpec>,
    pub visible: bool,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub tree: Vec<TreeNode>,
    pub current_branch: Option<Vec<usize>>,
    pub history: Vec<String>,
    pub redo: Vec<String>,
    pub page: String,
}

impl WidgetState {
    pub fn new(key: String, kind: String) -> Self {
        WidgetState {
            key,
            kind,
            align: None,
            text: String::new(),
            items: Vec::new(),
            selected: -1,
            num: 0.0,
            min: 0.0,
            max: 100.0,
            checked: false,
            image: None,
            bg: None,
            fg: None,
            font: None,
            visible: true,
            columns: Vec::new(),
            rows: Vec::new(),
            tree: Vec::new(),
            current_branch: None,
            history: Vec::new(),
            redo: Vec::new(),
            page: String::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum EditOp {
    SelectAll,
    Copy,
    Cut,
    Paste,
}

pub struct GuiState {
    pub windows: HashMap<String, WindowState>,
    pub window_order: Vec<String>,
    pub widgets: HashMap<String, WidgetState>,
    pub layouts: HashMap<String, LayoutState>,
    pub menus: HashMap<String, MenuTop>,
    pub submenus: HashMap<u32, MenuTop>,
    pub menu_ids: HashMap<String, u32>,
    pub menu_handlers: HashMap<u32, (String, usize, Rc<Vec<Stmt>>)>,
    pub control_handlers: HashMap<(String, String), (usize, Rc<Vec<Stmt>>)>,
    pub statusbars: HashMap<String, StatusbarState>,
    pub toolbars: HashMap<String, ToolbarState>,
    pub tab_pages: HashMap<String, String>,
    pub tab_order: HashMap<String, Vec<String>>,
    pub tab_labels: HashMap<String, String>,
    pub tab_selected: HashMap<String, usize>,
    pub editor_state: HashMap<String, (String, String)>,
    pub textures: HashMap<String, eframe::egui::TextureHandle>,
    pub pending_theme: Option<String>,
    pub pending_edit: HashMap<String, EditOp>,
    pub pending_goto: HashMap<String, usize>,
    pub selection_snapshot: HashMap<String, String>,
    pub caret_snapshot: HashMap<String, (usize, usize)>,
    pub current_window: String,
    pub current_menu_text: String,
    pub cancel_close: bool,
    pub running: bool,
    pub exit_requested: bool,
    pub next_id: u32,
}

impl GuiState {
    pub fn new() -> Self {
        GuiState {
            windows: HashMap::new(),
            window_order: Vec::new(),
            widgets: HashMap::new(),
            layouts: HashMap::new(),
            menus: HashMap::new(),
            submenus: HashMap::new(),
            menu_ids: HashMap::new(),
            menu_handlers: HashMap::new(),
            control_handlers: HashMap::new(),
            statusbars: HashMap::new(),
            toolbars: HashMap::new(),
            tab_pages: HashMap::new(),
            tab_order: HashMap::new(),
            tab_labels: HashMap::new(),
            tab_selected: HashMap::new(),
            editor_state: HashMap::new(),
            textures: HashMap::new(),
            pending_theme: None,
            pending_edit: HashMap::new(),
            pending_goto: HashMap::new(),
            selection_snapshot: HashMap::new(),
            caret_snapshot: HashMap::new(),
            current_window: String::new(),
            current_menu_text: String::new(),
            cancel_close: false,
            running: false,
            exit_requested: false,
            next_id: 2000,
        }
    }

    pub fn open_windows(&self) -> Vec<String> {
        self.window_order.iter()
            .filter(|k| self.windows.get(*k).map(|w| w.open && w.shown).unwrap_or(false))
            .cloned()
            .collect()
    }
}

pub(crate) fn ensure_root(st: &mut GuiState, window: &str) -> String {
    let root_key = format!("{}::root", window);
    if st.layouts.get(&root_key).is_none() {
        st.layouts.insert(root_key.clone(), LayoutState {
            key: root_key.clone(),
            kind: "column".into(),
            window: window.to_string(),
            children: Vec::new(),
            open: true,
            width: None,
            height: None,
        });
    }
    let has_root = st.windows.get(window)
        .and_then(|w| w.root_layout.clone()).is_some();
    if !has_root {
        st.windows.get_mut(window)
            .map(|w| w.root_layout = Some(root_key.clone()));
    }
    root_key
}

/// Attach a layout: the first layout of a window becomes its root, later ones
/// nest inside the root (unless they are tab notebooks, which own their pages).
pub fn attach_layout(host: &EguiHost, window: &str, layout_key: &str, line: usize)
    -> PResult<()> {
    let mut st = host.state.borrow_mut();
    let wkey = window.to_ascii_lowercase();
    let root = ensure_root(&mut st, &wkey);
    if root == layout_key {
        return Ok(());
    }
    let kind = st.layouts.get(layout_key).map(|l| l.kind.clone()).unwrap_or_default();
    if kind == "tab" {
        return Ok(());
    }
    let root_children = st.layouts.get(&root)
        .map(|l| l.children.len()).unwrap_or(0);
    let first_is_tab = st.layouts.get(&root).map(|l| {
        matches!(l.children.first(), Some(LayoutChild::Layout(k)) if
            st_tab(&st, k))
    }).unwrap_or(false);
    if root_children == 0 && !first_is_tab {
        // no content yet: nest into the root
        if let Some(l) = st.layouts.get_mut(&root) {
            l.children.push(crate::state::LayoutChild::Layout(layout_key.to_string()));
        }
        return Ok(());
    }
    let _ = first_is_tab;
    if let Some(l) = st.layouts.get_mut(&root) {
        l.children.push(crate::state::LayoutChild::Layout(layout_key.to_string()));
    }
    let _ = line;
    Ok(())
}

fn st_tab(st: &GuiState, key: &str) -> bool {
    st.layouts.get(key).map(|l| l.kind == "tab").unwrap_or(false)
}

/// Close a window: hides it and clears its widget registry.
pub fn close_window(host: &EguiHost, key: &str) {
    let mut st = host.state.borrow_mut();
    if let Some(w) = st.windows.get_mut(key) {
        w.open = false;
        w.shown = false;
    }
    let prefix = format!("{}::", key);
    st.widgets.retain(|k, _| !k.starts_with(&prefix));
    st.layouts.retain(|k, l| !(k.starts_with(&prefix) || l.window == key));
    let owner_alive = st.windows.values().any(|w| w.open);
    if !owner_alive {
        st.exit_requested = true;
    }
}

pub fn dispatch(host: &EguiHost, name: &str, event: &str) {
    let entry = {
        let st = host.state.borrow();
        st.control_handlers
            .get(&(name.to_ascii_lowercase(), event.to_ascii_lowercase()))
            .map(|(pid, body)| (*pid, body.clone()))
    };
    if let Some((pid, body)) = entry {
        if let Some(interp) = sepl_vm::interpreter_by_id(pid) {
            run_handler(&interp, &body);
        }
    }
}

pub fn dispatch_menu(host: &EguiHost, id: u32) {
    let entry = {
        let st = host.state.borrow();
        st.menu_handlers.get(&id)
            .map(|(label, pid, body)| (label.clone(), *pid, body.clone()))
    };
    if let Some((label, pid, body)) = entry {
        host.state.borrow_mut().current_menu_text = label;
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

pub fn create_menu(host: &EguiHost, interp: &Interpreter, name: String,
                   label: &Option<Expr>, env: &mut Vars, _line: usize) -> PResult<Value> {
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.clone(),
    };
    let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
    let cur = host.state.borrow().current_window.clone();
    let mut st = host.state.borrow_mut();
    st.menus.insert(name.to_ascii_lowercase(), MenuTop {
        label: text, id, items: Vec::new(),
    });
    st.menu_ids.insert(name.to_ascii_lowercase(), id);
    if let Some(m) = st.menus.get(&name.to_ascii_lowercase()).cloned() {
        if let Some(w) = st.windows.get_mut(&cur) {
            if !w.menus.iter().any(|m2| m2.id == id) {
                w.menus.push(m);
            }
        }
    }
    Ok(Value::Nothing)
}

pub fn create_submenu(host: &EguiHost, interp: &Interpreter, name: String,
                      parent: &str, label: &Option<Expr>, env: &mut Vars,
                      line: usize) -> PResult<Value> {
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.clone(),
    };
    let pkey = parent.to_ascii_lowercase();
    let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
    let mut st = host.state.borrow_mut();
    let parent_id = *st.menu_ids.get(&pkey)
        .ok_or_else(|| err(format!("No menu named '{}'", parent), line))?;
    let sub = MenuTop { label: text, id, items: Vec::new() };
    let sub_clone = sub.clone();
    st.submenus.insert(id, sub);
    st.menu_ids.insert(name.to_ascii_lowercase(), id);
    let mut placed = false;
    for m in st.menus.values_mut() {
        if m.id == parent_id {
            m.items.push(MenuItem::Sub { id });
            placed = true;
            break;
        }
    }
    if !placed {
        for m in st.submenus.values_mut() {
            if m.id == parent_id {
                m.items.push(MenuItem::Sub { id });
                break;
            }
        }
    }
    let _ = sub_clone;
    Ok(Value::Nothing)
}

pub fn create_toolbar(host: &EguiHost, name: String, win: &str, _line: usize) -> PResult<Value> {
    let wkey = if win.is_empty() {
        host.state.borrow().current_window.clone()
    } else {
        win.to_ascii_lowercase()
    };
    let mut st = host.state.borrow_mut();
    st.toolbars.insert(name.to_ascii_lowercase(), ToolbarState {
        name: name.clone(), tools: Vec::new(),
    });
    st.windows.get_mut(&wkey)
        .map(|w| w.toolbar = Some(ToolbarState { name, tools: Vec::new() }));
    Ok(Value::Nothing)
}

pub fn set_window_prop(host: &EguiHost, interp: &Interpreter, window: &str, prop: &str,
                       value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = if window == "__current__" || window.is_empty() {
        host.state.borrow().current_window.clone()
    } else {
        window.to_ascii_lowercase()
    };
    let v = interp.eval(value, env)?;
    let mut st = host.state.borrow_mut();
    let w = st.windows.get_mut(&key)
        .ok_or_else(|| err(format!("No window named '{}'", window), line))?;
    match prop {
        "title" => w.title = v.to_text(),
        "size" => {
            let (wd, h) = pair(&v, (800.0, 600.0));
            w.size = (wd as f32, h as f32);
        }
        "position" => {
            let (x, y) = pair(&v, (0.0, 0.0));
            w.pos = Some((x as f32, y as f32));
            w.centered = false;
        }
        "background" => w.bg = Some(color_from_value(&v, line)?),
        _ => return Err(err(format!("Unknown window property '{}'", prop), line)),
    }
    Ok(Value::Nothing)
}

pub fn pair(v: &Value, d: (f64, f64)) -> (f64, f64) {
    match v {
        Value::List(l) => {
            let b = l.borrow();
            let get = |i: usize| -> f64 {
                b.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0)
            };
            (get(0), get(1))
        }
        _ => d,
    }
}

pub fn color_from_value(v: &Value, line: usize) -> PResult<[u8; 3]> {
    fn rgb(hex: &str) -> Option<[u8; 3]> {
        let h = hex.trim_start_matches('#');
        if h.len() != 6 { return None; }
        u32::from_str_radix(h, 16).ok()
            .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
    }
    let named: &[(&str, [u8; 3])] = &[
        ("white", [255, 255, 255]), ("black", [16, 16, 20]),
        ("red", [220, 60, 50]), ("green", [60, 175, 90]),
        ("blue", [45, 110, 210]), ("yellow", [235, 210, 60]),
        ("orange", [240, 150, 40]), ("purple", [150, 80, 200]),
        ("gray", [130, 130, 135]), ("grey", [130, 130, 135]),
        ("lightgray", [210, 210, 214]), ("darkgray", [70, 70, 76]),
    ];
    match v {
        Value::Str(s) => {
            let lower = s.to_ascii_lowercase();
            for (n, c) in named {
                if *n == lower { return Ok(*c); }
            }
            rgb(&lower).ok_or_else(|| err(format!("Unknown color '{}'", s), line))
        }
        Value::List(l) => {
            let b = l.borrow();
            let get = |i: usize| -> u8 {
                b.get(i).and_then(|x| x.as_f64())
                    .map(|f| f.clamp(0.0, 255.0) as u8).unwrap_or(0)
            };
            Ok([get(0), get(1), get(2)])
        }
        Value::Int(n) => rgb(&format!("{:06x}", n & 0xffffff))
            .ok_or_else(|| err("Unknown color", line)),
        _ => Err(err("Unknown color", line)),
    }
}

pub fn eval_num(interp: &Interpreter, e: &Expr, env: &mut Vars, line: usize) -> PResult<f64> {
    interp.eval(e, env)?.as_f64()
        .ok_or_else(|| SeplError::runtime("Expected a number", line))
}

pub fn editor_edit_op(host: &EguiHost, widget: &str, op: &str, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let mut st = host.state.borrow_mut();
    match op {
        "select all" => { st.pending_edit.insert(key, EditOp::SelectAll); }
        "copy" => { st.pending_edit.insert(key, EditOp::Copy); }
        "cut" => { st.pending_edit.insert(key, EditOp::Cut); }
        "paste" => { st.pending_edit.insert(key, EditOp::Paste); }
        "undo" => {
            let w = st.widgets.get_mut(&key)
                .ok_or_else(|| err(format!("No widget named '{}'", widget), line))?;
            if let Some(prev) = w.history.pop() {
                w.redo.push(w.text.clone());
                w.text = prev;
            }
        }
        "redo" => {
            let w = st.widgets.get_mut(&key)
                .ok_or_else(|| err(format!("No widget named '{}'", widget), line))?;
            if let Some(next) = w.redo.pop() {
                w.history.push(w.text.clone());
                w.text = next;
            }
        }
        _ => return Err(err(format!("Unknown edit operation '{}'", op), line)),
    }
    Ok(Value::Nothing)
}

pub fn go_to_line(host: &EguiHost, widget: &str, n: i64, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let mut st = host.state.borrow_mut();
    let w = st.widgets.get_mut(&key)
        .ok_or_else(|| err(format!("No widget named '{}'", widget), line))?;
    let target = (n.max(1) - 1) as usize;
    let mut offset = 0usize;
    for (i, text_line) in w.text.split('\n').enumerate() {
        if i == target { break; }
        offset += text_line.len() + 1;
    }
    st.pending_goto.insert(key, offset);
    Ok(Value::Nothing)
}
