//! Win32 window creation, the message pump, the WndProc and the
//! GuiHost statement/expression dispatch.

use std::rc::Rc;

use sepl_ast::Expr;
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LRESULT, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH, UpdateWindow};
use windows::Win32::UI::Controls as ctl;
use windows::Win32::UI::Input::KeyboardAndMouse::{SetFocus, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging as wam;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, GetWindowRect, GetClientRect, PostQuitMessage, RegisterClassW,
    SetWindowPos, ShowWindow, TranslateMessage, AppendMenuW, CreateMenu, CreatePopupMenu,
    RemoveMenu, SetMenu, SetWindowTextW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOZORDER, SW_HIDE,
    SW_SHOW, WM_CUT, WM_COPY, WM_PASTE,
};

use super::common_controls as cc;
use super::dialogs;
use super::events;
use super::{LayoutChild, WindowData};

pub type WidgetHandle = isize;
pub type MenuHandle = isize;

pub struct Win32Host {
    pub state: std::cell::RefCell<super::GuiState>,
    pub class_registered: std::cell::Cell<bool>,
}

impl Win32Host {
    pub fn new() -> Self {
        Win32Host {
            state: std::cell::RefCell::new(super::GuiState::new()),
            class_registered: std::cell::Cell::new(false),
        }
    }
}

fn hinstance() -> windows::Win32::Foundation::HINSTANCE {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    windows::Win32::Foundation::HINSTANCE(
        unsafe { GetModuleHandleW(None) }.unwrap_or_default().0,
    )
}

pub fn color_from_value(v: &Value) -> PResult<u32> {
    let s = v.to_text().trim().to_ascii_lowercase();
    let named: Option<(u8, u8, u8)> = match s.as_str() {
        "red" => Some((220, 40, 40)),
        "green" => Some((40, 170, 60)),
        "blue" => Some((40, 80, 220)),
        "yellow" => Some((230, 210, 40)),
        "magenta" => Some((210, 40, 210)),
        "cyan" => Some((40, 190, 210)),
        "white" => Some((255, 255, 255)),
        "black" => Some((20, 20, 20)),
        "gray" | "grey" => Some((128, 128, 128)),
        "orange" => Some((240, 140, 30)),
        "purple" => Some((130, 60, 190)),
        "pink" => Some((240, 120, 160)),
        "brown" => Some((150, 100, 60)),
        _ => None,
    };
    if let Some((r, g, b)) = named {
        return Ok((r as u32) | ((g as u32) << 8) | ((b as u32) << 16));
    }
    let hex = s.trim_start_matches('#');
    if hex.len() == 6 {
        if let Ok(n) = u32::from_str_radix(hex, 16) {
            return Ok(((n & 0xff) << 16) | (n & 0xff00) | ((n >> 16) & 0xff));
        }
    }
    Err(SeplError::runtime(
        format!("Unknown color '{}' (use a name or #rrggbb)", v.to_text()), 0))
}

fn ensure_common_controls() {
    unsafe {
        let _ = ctl::InitCommonControlsEx(&ctl::INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<ctl::INITCOMMONCONTROLSEX>() as u32,
            dwICC: ctl::ICC_LISTVIEW_CLASSES | ctl::ICC_TREEVIEW_CLASSES
                | ctl::ICC_BAR_CLASSES | ctl::ICC_TAB_CLASSES | ctl::ICC_UPDOWN_CLASS
                | ctl::ICC_PROGRESS_CLASS | ctl::ICC_STANDARD_CLASSES,
        });
    }
}

fn ensure_class() {
    unsafe {
        let wc = wam::WNDCLASSW {
            style: wam::CS_HREDRAW | wam::CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance(),
            hCursor: wam::LoadCursorW(HINSTANCE(std::ptr::null_mut()), wam::IDC_ARROW)
                .unwrap_or_default(),
            hbrBackground: HBRUSH(std::ptr::null_mut()),
            lpszClassName: cc::pw(&cc::wide("SEPLWIN")),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let h = hwnd.0 as isize;
    let Some(host) = super::host_cell() else {
        return DefWindowProcW(hwnd, msg, wp, lp);
    };
    match msg {
        wam::WM_CLOSE => {
            let name = window_name_of(&host, h);
            events::take_cancel_close();
            events::dispatch(&host, &name, "closed");
            if !events::take_cancel_close() {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        wam::WM_DESTROY => {
            remove_window(&host, h);
            if host.state.borrow().windows.is_empty() {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        wam::WM_SIZE => {
            super::layouts::relayout_window(&host, h);
            if let Some(name) = window_name_of_any(&host, h) {
                events::dispatch(&host, &name, "resized");
            }
            LRESULT(0)
        }
        wam::WM_COMMAND => {
            let id = (wp.0 & 0xffff) as i32;
            let notif = ((wp.0 >> 16) & 0xffff) as u32;
            if dialogs::handle_modal_command(&host, h, id) {
                return LRESULT(0);
            }
            let cname = host.state.borrow().id_names.get(&(id as u32)).cloned();
            if let Some(name) = cname {
                let kind = host.state.borrow()
                    .widgets.get(&name).map(|w| w.kind.clone()).unwrap_or_default();
                let event = match (notif, kind.as_str()) {
                    (0, "button") => "clicked",
                    (0, "checkbox") => "changed",
                    (1, "dropdown") | (1, "list") => "changed",
                    (0x300, "textbox") | (0x300, "textarea") | (0x300, "codeeditor") => "textchanged",
                    (0x100, _) => "focused",
                    _ => "",
                };
                if !event.is_empty() {
                    events::dispatch(&host, &name, event);
                }
            }
            LRESULT(0)
        }
        wam::WM_NOTIFY => {
            let nmh = lp.0 as *const ctl::NMHDR;
            if !nmh.is_null() {
                let nmh = *nmh;
                let name = host.state.borrow().widget_by_hwnd
                    .get(&(nmh.hwndFrom.0 as isize)).cloned();
                if let Some(name) = name {
                    let kind = host.state.borrow()
                        .widgets.get(&name).map(|w| w.kind.clone()).unwrap_or_default();
                    let hit = match (kind.as_str(), nmh.code) {
                        ("tree", ctl::TVN_SELCHANGED) => true,
                        ("listview", ctl::LVN_ITEMCHANGED) => true,
                        ("tab", ctl::TCN_SELCHANGE) => true,
                        ("spinner", ctl::UDN_DELTAPOS) => true,
                        _ => false,
                    };
                    if hit {
                        if kind == "tab" {
                            adjust_tab_visibility(&host, &name);
                        }
                        events::dispatch(&host, &name, "changed");
                    }
                }
            }
            LRESULT(0)
        }
        wam::WM_HSCROLL => {
            let from = lp.0 as isize;
            if from != 0 {
                if let Some(name) = widget_name_of(&host, from) {
                    events::dispatch(&host, &name, "changed");
                }
            }
            LRESULT(0)
        }
        wam::WM_CTLCOLORSTATIC | wam::WM_CTLCOLOREDIT => {
            let child = lp.0 as isize;
            let wname = widget_name_of(&host, child).unwrap_or_default();
            let (bg, fg) = {
                let st = host.state.borrow();
                (st.widgets.get(&wname).and_then(|w| w.bg),
                 st.widgets.get(&wname).and_then(|w| w.fg))
            };
            if bg.is_some() || fg.is_some() {
                let hdc = windows::Win32::Graphics::Gdi::HDC(wp.0 as *mut _);
                unsafe {
                    if let Some(c) = bg {
                        windows::Win32::Graphics::Gdi::SetBkColor(hdc, COLORREF(c));
                    }
                    if let Some(c) = fg {
                        windows::Win32::Graphics::Gdi::SetTextColor(hdc, COLORREF(c));
                    }
                }
                return LRESULT(CreateSolidBrush(
                    COLORREF(bg.unwrap_or(0x00ffffff))).0 as isize);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM,
    _uid: usize, _ref: usize,
) -> LRESULT {
    if let Some(host) = super::host_cell() {
        let h = hwnd.0 as isize;
        match msg {
            wam::WM_KEYDOWN => {
                if wp.0 as u32 == u32::from(VK_RETURN.0) {
                    if let Some(name) = widget_name_of(&host, h) {
                        events::dispatch(&host, &name, "entered");
                    }
                } else if let Some(name) = widget_name_of(&host, h) {
                    let kind = host.state.borrow().widgets.get(&name)
                        .map(|w| w.kind.clone()).unwrap_or_default();
                    if kind == "codeeditor" {
                        events::dispatch(&host, &name, "caretmoved");
                    }
                }
            }
            wam::WM_LBUTTONUP => {
                if let Some(name) = widget_name_of(&host, h) {
                    let kind = host.state.borrow().widgets.get(&name)
                        .map(|w| w.kind.clone()).unwrap_or_default();
                    if kind == "codeeditor" {
                        events::dispatch(&host, &name, "caretmoved");
                    }
                }
            }
            _ => {}
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

fn window_name_of(host: &Win32Host, hwnd: isize) -> String {
    window_name_of_any(host, hwnd).unwrap_or_default()
}

fn window_name_of_any(host: &Win32Host, hwnd: isize) -> Option<String> {
    if let Some(n) = host.state.borrow().windows.iter()
        .find(|(_, w)| w.hwnd == hwnd).map(|(n, _)| n.clone()) {
        return Some(n);
    }
    widget_name_of(host, hwnd)
}

fn widget_name_of(host: &Win32Host, hwnd: isize) -> Option<String> {
    host.state.borrow().widget_by_hwnd.get(&hwnd).cloned()
}

fn remove_window(host: &Win32Host, hwnd: isize) {
    let name = window_name_of(host, hwnd);
    if name.is_empty() {
        return;
    }
    host.state.borrow_mut().windows.remove(&name);
}

fn adjust_tab_visibility(host: &Win32Host, notebook: &str) {
    let Some(nb) = cc::widget_of(host, notebook) else { return };
    let sel = unsafe {
        wam::SendMessageW(HWND(nb.hwnd as *mut _), ctl::TCM_GETCURSEL,
            WPARAM(0), LPARAM(0)).0 as usize
    };
    let pages: Vec<(String, usize)> = {
        let st = host.state.borrow();
        st.tabs.iter().filter(|(_, (_, n))| *n == notebook)
            .map(|(p, (i, _))| (p.clone(), *i)).collect()
    };
    for (page, idx) in pages {
        let kids: Vec<String> = {
            let st = host.state.borrow();
            match st.layouts.get(&page) {
                Some(l) => l.children.iter().filter_map(|c| match c {
                    LayoutChild::Widget(n) => Some(n.clone()),
                    _ => None,
                }).collect(),
                None => Vec::new(),
            }
        };
        for k in kids {
            if let Some(wi) = cc::widget_of(host, &k) {
                unsafe {
                    ShowWindow(HWND(wi.hwnd as *mut _),
                        if idx == sel { SW_SHOW } else { SW_HIDE });
                }
            }
        }
    }
}

// ---------------------------------------------------------------- helpers

type Vars = std::collections::HashMap<String, Value>;

fn window_hwnd(host: &Win32Host, name: &str, line: usize) -> PResult<isize> {
    let key = name.to_ascii_lowercase();
    host.state.borrow().windows.get(&key).map(|w| w.hwnd)
        .ok_or_else(|| SeplError::runtime(format!("No window named '{}'", name), line))
}

fn pair(v: Value, d: (f64, f64)) -> (f64, f64) {
    match v {
        Value::List(l) => {
            let v: Vec<Value> = l.borrow().clone();
            (v.first().and_then(|x| x.as_f64()).unwrap_or(d.0),
             v.get(1).and_then(|x| x.as_f64()).unwrap_or(d.1))
        }
        other => (other.as_f64().unwrap_or(d.0), d.1),
    }
}

fn eval_num(interp: &Interpreter, e: &Expr, env: &mut Vars, line: usize) -> PResult<f64> {
    interp.eval(e, env)?.as_f64()
        .ok_or_else(|| SeplError::runtime("Expected a number", line))
}

// ---------------------------------------------------------------- statements

pub fn execute_gui(host: &Win32Host, interp: &Interpreter, node: &sepl_ast::Stmt,
                   env: &mut Vars) -> PResult<Value> {
    match node {
        sepl_ast::Stmt::CreateWindow { name, line } => {
            ensure_common_controls();
            ensure_class();
            let is_main = host.state.borrow().windows.is_empty();
            let hwnd = unsafe {
                CreateWindowExW(
                    wam::WINDOW_EX_STYLE(0),
                    cc::pw(&cc::wide("SEPLWIN")),
                    cc::pw(&cc::wide("SEPL")),
                    wam::WINDOW_STYLE(wam::WS_OVERLAPPEDWINDOW.0),
                    wam::CW_USEDEFAULT, wam::CW_USEDEFAULT, 900, 640,
                    HWND(std::ptr::null_mut()),
                    wam::HMENU(std::ptr::null_mut()),
                    hinstance(),
                    None,
                )
            }
            .map_err(|e| SeplError::runtime(format!("Cannot create window: {}", e), *line))?
            .0 as isize;
            host.state.borrow_mut().windows.insert(
                name.to_ascii_lowercase(),
                WindowData {
                    name: name.to_ascii_lowercase(),
                    is_main,
                    hwnd,
                    root_layout: None,
                    statusbar: None,
                    statusbar_parts: 0,
                    toolbar: None,
                    bg: 0xF0F0F0,
                    shown: false,
                },
            );
            host.state.borrow_mut().current_window = name.to_ascii_lowercase();
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::CreateLayout { kind, name, parent, line } => {
            let window = parent.clone().unwrap_or_else(|| {
                host.state.borrow().current_window.clone()
            });
            let wl = window.to_ascii_lowercase();
            host.state.borrow_mut().layouts.insert(
                name.to_ascii_lowercase(),
                super::LayoutNode { kind: kind.clone(), parent_window: wl.clone(), children: Vec::new() },
            );
            if kind == "tab" {
                return cc::add_control(host, interp, "tab", &Some(name.clone()),
                                       &wl, &None, &None, env, *line);
            }
            cc::attach_child_value(host, &wl, LayoutChild::Layout(name.to_ascii_lowercase()));
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::AddControl { kind, name, target, text, align, line } => {
            if kind == "separator" {
                host.state.borrow_mut().next_id += 1;
                cc::attach_child_value(host, target, LayoutChild::Separator);
                return Ok(Value::Nothing);
            }
            if kind == "statusbar" {
                return create_statusbar(host, name.clone().unwrap_or_default(), target, 1, *line);
            }
            if kind == "toolbar" {
                return create_toolbar(host, name.clone().unwrap_or_default(), target, *line);
            }
            if kind == "menu" {
                return create_menu(host, interp, name.clone().unwrap_or_default(), text, env, *line);
            }
            if kind == "submenu" {
                return create_submenu(host, interp, name.clone().unwrap_or_default(), target, text, env, *line);
            }
            cc::add_control(host, interp, kind, name, target, text, align, env, *line)
        }
        sepl_ast::Stmt::AddMenu { name, label, line } => {
            create_menu(host, interp, name.clone(), label, env, *line)
        }
        sepl_ast::Stmt::AddMenuItem { menu, label, shortcut, body, line } => {
            let text = interp.eval(label, env)?.to_text();
            let mut text = text;
            if let Some(sc) = shortcut {
                text = format!("{}\t{}", text, interp.eval(sc, env)?.to_text());
            }
            let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
            let key = menu.to_ascii_lowercase();
            let hmenu = *host.state.borrow().menus.get(&key).ok_or_else(|| {
                SeplError::runtime(format!("No menu named '{}'", menu), *line)
            })?;
            unsafe {
                let _ = AppendMenuW(wam::HMENU(hmenu as *mut _), wam::MF_STRING,
                    id as usize, cc::pw(&cc::wide(&text)));
            }
            let plain = interp.eval(label, env)?.to_text();
            host.state.borrow_mut().menu_handlers.insert(id,
                (plain, Rc::new(body.clone())));
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::AddSubmenu { name, label, parent, line } => {
            let key = parent.to_ascii_lowercase();
            let hmenu = *host.state.borrow().menus.get(&key).ok_or_else(|| {
                SeplError::runtime(format!("No menu named '{}'", parent), *line)
            })?;
            let sub = unsafe { CreatePopupMenu() }
                .map_err(|e| SeplError::runtime(format!("Cannot create submenu: {}", e), *line))?;
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            unsafe {
                let _ = AppendMenuW(wam::HMENU(hmenu as *mut _), wam::MF_POPUP,
                    sub.0 as usize, cc::pw(&cc::wide(&text)));
            }
            host.state.borrow_mut().menus.insert(name.to_ascii_lowercase(), sub.0 as isize);
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::MenuSeparator { menu, line } => {
            let key = menu.to_ascii_lowercase();
            let hmenu = *host.state.borrow().menus.get(&key).ok_or_else(|| {
                SeplError::runtime(format!("No menu named '{}'", menu), *line)
            })?;
            unsafe {
                let _ = AppendMenuW(wam::HMENU(hmenu as *mut _), wam::MF_SEPARATOR, 0,
                    cc::pw(&cc::wide("")));
            }
            let _ = line;
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::ClearMenu { menu, line } => {
            let key = menu.to_ascii_lowercase();
            let hmenu = *host.state.borrow().menus.get(&key).ok_or_else(|| {
                SeplError::runtime(format!("No menu named '{}'", menu), *line)
            })?;
            unsafe {
                for _ in 0..256 {
                    if RemoveMenu(wam::HMENU(hmenu as *mut _), 0, wam::MF_BYPOSITION).is_err() {
                        break;
                    }
                }
            }
            let _ = line;
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::MsgBox { kind, message, .. } => {
            let msg = interp.eval(message, env)?.to_text();
            dialogs::msg_box(host, kind, &msg);
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::RemoveTab { tab, notebook, line } => {
            let key = tab.to_ascii_lowercase();
            let nb = cc::widget_of(host, notebook)
                .ok_or_else(|| SeplError::runtime(format!("No notebook named '{}'", notebook), *line))?;
            let idx = *host.state.borrow().tabs.get(&key)
                .map(|(i, _)| i).ok_or_else(|| {
                    SeplError::runtime(
                        format!("No tab called '{}' in '{}'", tab, notebook), *line)
                        .with_code("E2100", None)
                })?;
            unsafe {
                wam::SendMessageW(HWND(nb.hwnd as *mut _), ctl::TCM_DELETEITEM,
                    WPARAM(idx), LPARAM(0));
            }
            host.state.borrow_mut().tabs.remove(&key);
            host.state.borrow_mut().layouts.remove(&key);
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::AddTool { toolbar, name, label, body, line, .. } => {
            let key = toolbar.to_ascii_lowercase();
            let tb = *host.state.borrow().toolbars.get(&key).ok_or_else(|| {
                SeplError::runtime(format!("No toolbar named '{}'", toolbar), *line)
            })?;
            let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
            let text = match label {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => name.clone(),
            };
            host.state.borrow_mut().id_names.insert(id, name.to_ascii_lowercase());
            host.state.borrow_mut().control_handlers.insert(
                (name.to_ascii_lowercase(), "clicked".into()),
                Rc::new(body.clone()));
            unsafe {
                let mut btn = ctl::TBBUTTON {
                    iBitmap: -1,
                    idCommand: id as i32,
                    fsState: ctl::TBSTATE_ENABLED as u8,
                    fsStyle: (ctl::BTNS_BUTTON | ctl::BTNS_SHOWTEXT) as u8,
                    ..Default::default()
                };
                wam::SendMessageW(HWND(tb as *mut _), ctl::TB_ADDBUTTONSW,
                    WPARAM(1), LPARAM(&mut btn as *mut _ as isize));
                let w = cc::wide(&text);
                let mut info = ctl::TBBUTTONINFOW {
                    cbSize: std::mem::size_of::<ctl::TBBUTTONINFOW>() as u32,
                    dwMask: ctl::TBBUTTONINFOW_MASK(ctl::TBIF_TEXT.0),
                    pszText: windows::core::PWSTR::from_raw(w.as_ptr() as *mut _),
                    ..Default::default()
                };
                wam::SendMessageW(HWND(tb as *mut _), ctl::TB_SETBUTTONINFOW,
                    WPARAM(id as usize), LPARAM(&mut info as *mut _ as isize));
                let _ = wam::SendMessageW(HWND(tb as *mut _), ctl::TB_AUTOSIZE,
                    WPARAM(0), LPARAM(0));
            }
            let _ = line;
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::CreateStatusbar { name, win, fields, line } => {
            create_statusbar(host, name.clone(), &win.clone().unwrap_or_default(), *fields, *line)
        }
        sepl_ast::Stmt::SetWindowProp { window, prop, value, line } => {
            set_window_prop(host, interp, window, prop, value, env, *line)
        }
        sepl_ast::Stmt::SetControlProp { control, prop, value, line } => {
            cc::set_prop(host, interp, control, prop, value, env, *line)
        }
        sepl_ast::Stmt::ShowWindow { name, .. } => {
            let hwnd = window_hwnd(host, name, 0)?;
            unsafe {
                ShowWindow(HWND(hwnd as *mut _), SW_SHOW);
                let _ = UpdateWindow(HWND(hwnd as *mut _));
            }
            host.state.borrow_mut().windows.get_mut(&name.to_ascii_lowercase())
                .map(|w| w.shown = true);
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::CloseWindow { name, line } => {
            let hwnd = window_hwnd(host, name, *line)?;
            unsafe {
                let _ = DestroyWindow(HWND(hwnd as *mut _));
            }
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::CenterWindow { name, line } => {
            let hwnd = window_hwnd(host, name, *line)?;
            center_window(hwnd);
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::AutofitWindow { name: _, line: _ } => Ok(Value::Nothing),
        sepl_ast::Stmt::CancelClose(_) => {
            events::request_cancel_close();
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::BindEvent { widget, event, body, .. } => {
            host.state.borrow_mut().control_handlers.insert(
                (widget.to_ascii_lowercase(), event.to_ascii_lowercase()),
                Rc::new(body.clone()));
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::EditorEditOp { widget, op, line } => {
            let key = widget.to_ascii_lowercase();
            let hwnd = host.state.borrow().widgets.get(&key)
                .map(|w| w.hwnd).ok_or_else(|| {
                    SeplError::runtime(format!("No widget named '{}'", widget), *line)
                })?;
            let msg = match op.as_str() {
                "undo" => ctl::EM_UNDO,
                "redo" => EM_REDO,
                "cut" => WM_CUT,
                "copy" => WM_COPY,
                "paste" => WM_PASTE,
                _ => 0,
            };
            unsafe {
                if op == "select all" {
                    wam::SendMessageW(HWND(hwnd as *mut _), ctl::EM_SETSEL,
                        WPARAM(0), LPARAM(-1));
                } else if msg != 0 {
                    wam::SendMessageW(HWND(hwnd as *mut _), msg, WPARAM(0), LPARAM(0));
                }
            }
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::GoToLine { widget, line_no, line } => {
            let key = widget.to_ascii_lowercase();
            let hwnd = host.state.borrow().widgets.get(&key)
                .map(|w| w.hwnd).ok_or_else(|| {
                    SeplError::runtime(format!("No widget named '{}'", widget), *line)
                })?;
            let n = eval_num(interp, line_no, env, *line)? as i64;
            unsafe {
                let idx = wam::SendMessageW(HWND(hwnd as *mut _), ctl::EM_LINEINDEX,
                    WPARAM((n - 1).max(0) as usize), LPARAM(0)).0;
                wam::SendMessageW(HWND(hwnd as *mut _), ctl::EM_SETSEL,
                    WPARAM(idx as usize), LPARAM(idx as isize));
                wam::SendMessageW(HWND(hwnd as *mut _), ctl::EM_SCROLLCARET,
                    WPARAM(0), LPARAM(0));
            }
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::RunEventLoop { name, .. } => {
            events::set_interp(interp);
            if let Some(n) = name {
                host.state.borrow_mut().current_window = n.to_ascii_lowercase();
            }
            unsafe {
                let mut msg = wam::MSG::default();
                loop {
                    let r = GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0);
                    if !r.as_bool() {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            Ok(Value::Nothing)
        }
        sepl_ast::Stmt::Assign { value, line, .. }
                if matches!(value, sepl_ast::Expr::Call { name, .. }
                    if name == "__sepl_toolbar__") => {
            if let sepl_ast::Expr::Call { args, .. } = value {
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
        other => Err(SeplError::runtime(
            format!("GUI statement not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}

const EM_REDO: u32 = 0x7011;

fn center_window(hwnd: isize) {
    unsafe {
        let mut wr = RECT::default();
        let mut cr = RECT::default();
        let _ = GetWindowRect(HWND(hwnd as *mut _), &mut wr);
        let _ = GetClientRect(HWND(hwnd as *mut _), &mut cr);
        let w = wr.right - wr.left;
        let h = wr.bottom - wr.top;
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let _ = SetWindowPos(HWND(hwnd as *mut _), HWND(std::ptr::null_mut()),
            (sw - w) / 2, (sh - h) / 2, w, h, SWP_NOZORDER);
    }
}

fn set_window_prop(host: &Win32Host, interp: &Interpreter, window: &str, prop: &str,
                   value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = if window == "__current__" || window.is_empty() {
        host.state.borrow().current_window.clone()
    } else {
        window.to_ascii_lowercase()
    };
    let hwnd = window_hwnd(host, &key, line)?;
    match prop {
        "title" => {
            let v = interp.eval(value, env)?.to_text();
            unsafe {
                let _ = SetWindowTextW(HWND(hwnd as *mut _), cc::pw(&cc::wide(&v)));
            }
        }
        "size" => {
            let v = interp.eval(value, env)?;
            let (w, h) = pair(v, (800.0, 600.0));
            unsafe {
                let mut wr = RECT::default();
                let _ = GetWindowRect(HWND(hwnd as *mut _), &mut wr);
                let _ = SetWindowPos(HWND(hwnd as *mut _), HWND(std::ptr::null_mut()),
                    wr.left, wr.top, w as i32, h as i32, SWP_NOZORDER);
            }
        }
        "position" => {
            let v = interp.eval(value, env)?;
            let (x, y) = pair(v, (0.0, 0.0));
            unsafe {
                let mut wr = RECT::default();
                let _ = GetWindowRect(HWND(hwnd as *mut _), &mut wr);
                let _ = SetWindowPos(HWND(hwnd as *mut _), HWND(std::ptr::null_mut()),
                    x as i32, y as i32, wr.right - wr.left, wr.bottom - wr.top, SWP_NOZORDER);
            }
        }
        "background" => {
            let c = color_from_value(&interp.eval(value, env)?)?;
            host.state.borrow_mut().windows.get_mut(&key).map(|w| w.bg = c);
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(
                    HWND(hwnd as *mut _), None, true);
            }
        }
        _ => {
            return Err(SeplError::runtime(
                format!("Unknown window property '{}'", prop), line));
        }
    }
    Ok(Value::Nothing)
}

fn create_statusbar(host: &Win32Host, name: String, win: &str, fields: usize,
                    line: usize) -> PResult<Value> {
    let parent = window_hwnd(host, win, line)?;
    let sb = unsafe {
        ctl::CreateStatusWindowW(
            (wam::WS_CHILD.0 | wam::WS_VISIBLE.0) as i32 | 0x100,
            cc::pw(&cc::wide("")),
            HWND(parent as *mut _),
            100,
        )
    }
    .map_err(|e| SeplError::runtime(format!("Cannot create statusbar: {}", e), line))?
    .0 as isize;
    let step = (800 / fields.max(1) as i32).max(40);
    let mut parts: Vec<i32> = (1..fields as i32).map(|i| i * step).collect();
    unsafe {
        wam::SendMessageW(HWND(sb as *mut _), ctl::SB_SETPARTS,
            WPARAM(parts.len()), LPARAM(parts.as_mut_ptr() as isize));
    }
    host.state.borrow_mut().statusbars.insert(name.to_ascii_lowercase(), sb);
    host.state.borrow_mut().statusbar_parts.insert(name.to_ascii_lowercase(), fields);
    if let Some(wd) = host.state.borrow_mut().windows.get_mut(&win.to_ascii_lowercase()) {
        wd.statusbar = Some(sb);
        wd.statusbar_parts = fields;
    }
    Ok(Value::Nothing)
}

fn create_toolbar(host: &Win32Host, name: String, win: &str, line: usize) -> PResult<Value> {
    let parent = window_hwnd(host, win, line)?;
    let tb = unsafe {
        CreateWindowExW(
            wam::WINDOW_EX_STYLE(0),
            cc::pw(&cc::wide("ToolbarWindow32")),
            cc::pw(&cc::wide("")),
            wam::WINDOW_STYLE(wam::WS_CHILD.0 | wam::WS_VISIBLE.0
                | wam::WS_CLIPSIBLINGS.0
                | ctl::TBSTYLE_FLAT | ctl::TBSTYLE_LIST),
            0, 0, 800, 30,
            HWND(parent as *mut _),
            wam::HMENU(std::ptr::null_mut()),
            hinstance(),
            None,
        )
    }
    .map_err(|e| SeplError::runtime(format!("Cannot create toolbar: {}", e), line))?
    .0 as isize;
    unsafe {
        wam::SendMessageW(HWND(tb as *mut _), ctl::TB_BUTTONSTRUCTSIZE,
            WPARAM(std::mem::size_of::<ctl::TBBUTTON>()), LPARAM(0));
    }
    host.state.borrow_mut().toolbars.insert(name.to_ascii_lowercase(), tb);
    if let Some(wd) = host.state.borrow_mut().windows.get_mut(&win.to_ascii_lowercase()) {
        wd.toolbar = Some(tb);
    }
    Ok(Value::Nothing)
}

fn create_menu(host: &Win32Host, interp: &Interpreter, name: String, label: &Option<Expr>,
               env: &mut Vars, line: usize) -> PResult<Value> {
    let hmenu = unsafe { CreateMenu() }
        .map_err(|e| SeplError::runtime(format!("Cannot create menu: {}", e), line))?
        .0 as isize;
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.clone(),
    };
    host.state.borrow_mut().menus.insert(name.to_ascii_lowercase(), hmenu);
    let cur = host.state.borrow().current_window.clone();
    let menubar = window_hwnd(host, &cur, 0).unwrap_or(0);
    if menubar != 0 {
        let bar = match host.state.borrow().menu_bars.get(&cur).cloned() {
            Some(b) => b,
            None => {
                let b = unsafe { CreateMenu() }
                    .map(|m| m.0 as isize).unwrap_or(0);
                host.state.borrow_mut().menu_bars.insert(cur.clone(), b);
                b
            }
        };
        unsafe {
            let _ = AppendMenuW(wam::HMENU(bar as *mut _), wam::MF_POPUP,
                hmenu as usize, cc::pw(&cc::wide(&text)));
            let _ = SetMenu(HWND(menubar as *mut _), wam::HMENU(bar as *mut _));
        }
    }
    Ok(Value::Nothing)
}

fn create_submenu(host: &Win32Host, interp: &Interpreter, name: String, parent: &str, label: &Option<Expr>,
                  env: &mut Vars, line: usize) -> PResult<Value> {
    let key = parent.to_ascii_lowercase();
    let hparent = *host.state.borrow().menus.get(&key).ok_or_else(|| {
        SeplError::runtime(format!("No menu named '{}'", parent), line)
    })?;
    let sub = unsafe { CreatePopupMenu() }
        .map_err(|e| SeplError::runtime(format!("Cannot create submenu: {}", e), line))?
        .0 as isize;
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.clone(),
    };
    unsafe {
        let _ = AppendMenuW(wam::HMENU(hparent as *mut _), wam::MF_POPUP,
            sub as usize, cc::pw(&cc::wide(&text)));
    }
    host.state.borrow_mut().menus.insert(name.to_ascii_lowercase(), sub);
    Ok(Value::Nothing)
}

// ---------------------------------------------------------------- expressions

pub fn eval_gui(host: &Win32Host, interp: &Interpreter, node: &Expr,
                env: &mut Vars) -> PResult<Value> {
    match node {
        Expr::TextIn { control, line } => cc::read_widget(host, control, "text", *line),
        Expr::ValueIn { control, line } => cc::read_widget(host, control, "value", *line),
        Expr::SelectionIn { control, line } => cc::read_widget(host, control, "selection", *line),
        Expr::CaretIn { control, part, line } => {
            cc::read_widget(host, control,
                if part == "column" { "caretcolumn" } else { "caretline" }, *line)
        }
        Expr::FileOpenDialog(_) => dialogs::file_dialog(host, false),
        Expr::FileSaveDialog(_) => dialogs::file_dialog(host, true),
        Expr::FolderDialog(_) => dialogs::folder_dialog(host),
        Expr::ColorDialog(_) => dialogs::color_dialog(host, interp, None, env),
        Expr::MenuLabelText(_) => Ok(Value::Str(events::current_menu_text())),
        Expr::AskDialog { kind, prompt, choices, .. } => {
            let p = interp.eval(prompt, env)?.to_text();
            let ch = match choices {
                Some(e) => match interp.eval(e, env)? {
                    Value::List(l) => Some(l.borrow().clone()),
                    v => Some(vec![v]),
                },
                None => None,
            };
            dialogs::ask_dialog(host, interp, kind, &p, ch.as_ref())
        }
        other => Err(SeplError::runtime(
            format!("GUI expression not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}
