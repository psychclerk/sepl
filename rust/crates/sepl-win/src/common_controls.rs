//! Widget creation, property get/set and value reads for the common controls,
//! mirroring the wxPython backend's semantics.

use sepl_ast::Expr;
use windows::core::PCWSTR;
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};
use windows::Win32::Foundation::{COLORREF, HWND, LRESULT, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH};
use windows::Win32::UI::Controls as ctl;
use windows::Win32::UI::Controls::{
    BST_CHECKED, HTREEITEM, LVCOLUMNW, LVCOLUMNW_MASK, LVCF_TEXT, LVCF_WIDTH, LVIF_TEXT,
    LIST_VIEW_ITEM_FLAGS, LVITEMW, TVIF_TEXT, TVINSERTSTRUCTW, TVITEMW, TVI_LAST,
    TBS_AUTOTICKS, TBS_HORZ, TBM_SETPOS, TCM_DELETEITEM, TCM_GETCURSEL, TCM_INSERTITEMW,
    TCM_SETCURSEL, TVS_HASBUTTONS, TVS_HASLINES, TVS_LINESATROOT, TVM_INSERTITEMW,
    UDM_GETPOS32, UDM_SETBUDDY, UDM_SETPOS32, PBM_GETPOS, PBM_SETPOS, LVM_GETITEMCOUNT,
    LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETITEMTEXTW, EM_GETSEL, EM_LINEFROMCHAR,
    EM_LINEINDEX,
};
use windows::Win32::UI::Shell::SetWindowSubclass;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging as wam;
use windows::Win32::UI::WindowsAndMessaging::{
    CB_ADDSTRING, CB_GETCOUNT, CB_GETCURSEL, CB_GETLBTEXT, CB_GETLBTEXTLEN, CB_RESETCONTENT,
    CB_SETCURSEL, LBN_SELCHANGE, LB_ADDSTRING, LB_GETCOUNT, LB_GETCURSEL, LB_GETTEXT,
    LB_GETTEXTLEN, LB_RESETCONTENT, LB_SETCURSEL, SendMessageW, CreateWindowExW,
    GetWindowTextLengthW, GetWindowTextW, SetWindowTextW, WM_SETFONT,
    BS_AUTOCHECKBOX, CBS_DROPDOWNLIST, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    ES_PASSWORD, ES_READONLY, ES_WANTRETURN, LBS_NOTIFY,
    WINDOW_STYLE, WS_BORDER, WS_CHILD, WS_HSCROLL, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

use super::events;
use super::window::Win32Host;
use super::{LayoutChild, LayoutNode, WidgetInfo};

pub(super) const TBM_GETPOS: u32 = 1024; // WM_USER

pub(super) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn pw(v: &[u16]) -> PCWSTR {
    PCWSTR::from_raw(v.as_ptr())
}

pub(super) fn get_text_w(hwnd: isize) -> String {
    unsafe {
        let h = HWND(hwnd as *mut _);
        let len = GetWindowTextLengthW(h);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        GetWindowTextW(h, &mut buf);
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }
}

pub(super) fn set_text_w(hwnd: isize, text: &str) {
    unsafe {
        let _ = wam::SetWindowTextW(HWND(hwnd as *mut _), pw(&wide(text)));
    }
}

pub(super) fn hinstance() -> windows::Win32::Foundation::HINSTANCE {
    windows::Win32::Foundation::HINSTANCE(
        unsafe { GetModuleHandleW(None) }.unwrap_or_default().0,
    )
}

pub(super) fn make_font(host: &Win32Host, name: &str, size: f64, bold: bool, italic: bool) -> isize {
    use windows::Win32::Graphics::Gdi::{CreateFontW, GetStockObject, DEFAULT_GUI_FONT};
    if name.is_empty() {
        return unsafe { GetStockObject(DEFAULT_GUI_FONT).0 as isize };
    }
    let h = unsafe {
        CreateFontW(
            -(size.max(4.0) as i32), 0, 0, 0,
            if bold { 700 } else { 400 },
            italic as u32, 0, 0, 0, 0, 0, 0, 0,
            pw(&wide(name)),
        )
    };
    let h = h.0 as isize;
    if h != 0 {
        host.state.borrow_mut().fonts.push(h);
    }
    h
}

pub(super) fn widget_of(host: &Win32Host, name: &str) -> Option<WidgetInfo> {
    host.state.borrow().widgets.get(&name.to_ascii_lowercase()).cloned()
}

pub(super) fn resolve_key(host: &Win32Host, target: &str) -> String {
    let k = target.to_ascii_lowercase();
    let st = host.state.borrow();
    if st.windows.contains_key(&k) || st.layouts.contains_key(&k)
        || st.widgets.contains_key(&k) || st.statusbars.contains_key(&k)
    {
        return k;
    }
    drop(st);
    let st = host.state.borrow();
    st.widgets.keys().find(|n| n.to_ascii_lowercase() == k).cloned()
        .or_else(|| st.layouts.keys().find(|n| n.to_ascii_lowercase() == k).cloned())
        .or_else(|| st.windows.keys().find(|n| n.to_ascii_lowercase() == k).cloned())
        .unwrap_or(k)
}

fn parent_hwnd_for(host: &Win32Host, target: &str, line: usize) -> PResult<isize> {
    let st = host.state.borrow();
    let k = target.to_ascii_lowercase();
    if let Some(w) = st.windows.get(&k) {
        return Ok(w.hwnd);
    }
    if let Some(l) = st.layouts.get(&k) {
        if let Some(w) = st.windows.get(&l.parent_window) {
            return Ok(w.hwnd);
        }
    }
    drop(st);
    Err(SeplError::runtime(
        format!("No window or layout named '{}'", target), line)
        .with_code("E2100", Some("Add the control to a created window or layout")))
}

type Vars = std::collections::HashMap<String, Value>;

fn class_and_style(kind: &str) -> Option<(&'static str, i32)> {
    let (class, extra): (&str, i32) = match kind {
        "button" => ("BUTTON", 0),
        "label" => ("STATIC", 0),
        "heading" => ("STATIC", 0),
        "textbox" => ("EDIT", ES_AUTOHSCROLL),
        "textarea" => ("EDIT", ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
            | WS_VSCROLL.0 as i32 | WS_HSCROLL.0 as i32),
        "checkbox" => ("BUTTON", BS_AUTOCHECKBOX),
        "dropdown" => ("COMBOBOX", CBS_DROPDOWNLIST),
        "list" => ("LISTBOX", LBS_NOTIFY | WS_BORDER.0 as i32),
        "slider" => ("msctls_trackbar32", (ctl::TBS_HORZ | ctl::TBS_AUTOTICKS) as i32),
        "spinner" => ("msctls_updown32", 0),
        "progressbar" => ("msctls_progress32", 0),
        "listview" => ("SysListView32", ctl::LVS_REPORT as i32 | WS_BORDER.0 as i32),
        "tree" => ("SysTreeView32", (ctl::TVS_HASLINES | ctl::TVS_LINESATROOT
            | ctl::TVS_HASBUTTONS) as i32),
        "separator" => ("STATIC", 0),
        "codeeditor" => ("EDIT", ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
            | WS_VSCROLL.0 as i32 | WS_HSCROLL.0 as i32),
        "markdownviewer" | "webview" => ("EDIT", ES_MULTILINE | ES_AUTOVSCROLL
            | ES_WANTRETURN | ES_READONLY | WS_VSCROLL.0 as i32 | WS_HSCROLL.0 as i32),
        _ => return None,
    };
    Some((class, extra))
}

pub(super) fn add_control(host: &Win32Host, interp: &Interpreter,
                          kind: &str, name: &Option<String>, target: &str,
                          text: &Option<Expr>, align: &Option<String>,
                          env: &mut Vars, line: usize) -> PResult<Value> {
    match kind {
        "listcolumn" => {
            let label = match text {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => String::new(),
            };
            let wi = widget_of(host, target)
                .ok_or_else(|| SeplError::runtime(format!("No list view named '{}'", target), line))?;
            add_column(wi.hwnd, &label);
            Ok(Value::Nothing)
        }
        "listrow" => {
            let values = match text {
                Some(e) => match interp.eval(e, env)? {
                    Value::List(l) => l.borrow().iter().map(|v| v.to_text()).collect::<Vec<_>>(),
                    other => vec![other.to_text()],
                },
                None => Vec::new(),
            };
            let wi = widget_of(host, target)
                .ok_or_else(|| SeplError::runtime(format!("No list named '{}'", target), line))?;
            add_row(host, &wi.kind, wi.hwnd, &values);
            Ok(Value::Nothing)
        }
        "treebranch" | "treeleaf" => {
            let label = match text {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => String::new(),
            };
            let t = resolve_key(host, target);
            let wi = widget_of(host, &t)
                .ok_or_else(|| SeplError::runtime(format!("No tree named '{}'", target), line))?;
            let last_branch = host.state.borrow().tree_state.get(&t).cloned().unwrap_or(0);
            let parent = if kind == "treeleaf" && last_branch != 0 { last_branch } else { 0 };
            let item = tree_insert(wi.hwnd, parent, &label);
            if kind == "treebranch" {
                host.state.borrow_mut().tree_state.insert(t, item);
            }
            Ok(Value::Nothing)
        }
        "tab" => {
            let page_name = name.clone().unwrap_or_default();
            let nb_key = resolve_key(host, target);
            let nb = widget_of(host, &nb_key)
                .ok_or_else(|| SeplError::runtime(format!("No notebook named '{}'", target), line))?;
            let index = {
                let st = host.state.borrow();
                st.tabs.values().filter(|(_, nbk)| nbk == &nb_key).count()
            };
            let page_label = match text {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => page_name.clone(),
            };
            tab_insert(nb.hwnd, index, &page_label);
            let page_window = host.state.borrow().layouts.get(&nb_key)
                .map(|l| l.parent_window.clone()).unwrap_or_default();
            host.state.borrow_mut().layouts.insert(
                page_name.to_ascii_lowercase(),
                LayoutNode { kind: "page".into(), parent_window: page_window, children: Vec::new() },
            );
            host.state.borrow_mut().tabs.insert(page_name.to_ascii_lowercase(), (index, nb_key));
            Ok(Value::Nothing)
        }
        _ => {
            let (class_name, extra) = class_and_style(kind).ok_or_else(|| {
                SeplError::runtime(format!("Unknown control type '{}'", kind), line)
            })?;
            let label = match text {
                Some(e) => interp.eval(e, env)?.to_text(),
                None => String::new(),
            };
            let parent = parent_hwnd_for(host, target, line)?;
            let id = { host.state.borrow_mut().next_id += 1; host.state.borrow().next_id - 1 };
            let style_bits = WINDOW_STYLE((WS_CHILD | WS_VISIBLE | WS_TABSTOP).0 | extra as u32);
            let hwnd = unsafe {
                CreateWindowExW(
                    wam::WINDOW_EX_STYLE(0),
                    pw(&wide(class_name)),
                    pw(&wide(&label)),
                    style_bits,
                    10, 10, 120, 28,
                    HWND(parent as *mut _),
                    wam::HMENU(std::ptr::null_mut()),
                    hinstance(),
                    None,
                )
            }
            .map_err(|e| SeplError::runtime(format!("Cannot create {}: {}", kind, e), line))?
            .0 as isize;
            let font = make_font(host, if kind == "codeeditor" { "Consolas" } else { "Segoe UI" },
                                 if kind == "codeeditor" { 10.0 } else { 9.0 }, false, false);
            unsafe {
                SendMessageW(HWND(hwnd as *mut _), WM_SETFONT, WPARAM(font as usize), LPARAM(1));
            }
            if kind == "textbox" || kind == "textarea" || kind == "codeeditor" {
                unsafe {
                    let _ = SetWindowSubclass(HWND(hwnd as *mut _),
                        Some(super::window::edit_subclass_proc), 1, 0);
                }
            }
            if kind == "listview" {
                add_column(hwnd, "Items");
            }
            if kind == "tree" {
                tree_insert(hwnd, 0, "root");
            }
            if let Some(n) = name {
                let key = n.to_ascii_lowercase();
                host.state.borrow_mut().widgets.insert(key.clone(), WidgetInfo {
                    hwnd,
                    kind: kind.to_string(),
                    align: align.clone(),
                    id,
                    buddy: None,
                    bg: None,
                    fg: None,
                });
                host.state.borrow_mut().id_names.insert(id, key.clone());
                host.state.borrow_mut().widget_by_hwnd.insert(hwnd, key.clone());
                attach_child(host, target, &key);
                if kind == "spinner" {
                    let buddy = create_buddy_edit(parent);
                    set_text_w(buddy, "0");
                    host.state.borrow_mut().widgets.get_mut(&key).unwrap().buddy = Some(buddy);
                    host.state.borrow_mut().widget_by_hwnd.insert(buddy, key.clone());
                    unsafe {
                        SendMessageW(HWND(hwnd as *mut _), ctl::UDM_SETBUDDY,
                            WPARAM(buddy as usize), LPARAM(0));
                    }
                }
            }
            Ok(Value::Nothing)
        }
    }
}

fn create_buddy_edit(parent: isize) -> isize {
    unsafe {
        CreateWindowExW(
            wam::WINDOW_EX_STYLE(0),
            pw(&wide("EDIT")),
            pw(&wide("0")),
            WINDOW_STYLE((WS_CHILD | WS_VISIBLE | WS_BORDER | WS_TABSTOP).0),
            10, 10, 40, 28,
            HWND(parent as *mut _),
            wam::HMENU(std::ptr::null_mut()),
            hinstance(),
            None,
        )
    }
    .map(|h| h.0 as isize)
    .unwrap_or(0)
}

fn add_column(hwnd: isize, label: &str) {
    let w = wide(label);
    let mut col = ctl::LVCOLUMNW {
        mask: LVCOLUMNW_MASK(LVCF_TEXT.0 | LVCF_WIDTH.0),
        cx: 220,
        pszText: windows::core::PWSTR(w.as_ptr() as *mut _),
        cchTextMax: w.len() as i32,
        ..Default::default()
    };
    unsafe {
        SendMessageW(HWND(hwnd as *mut _), ctl::LVM_INSERTCOLUMNW,
            WPARAM(0), LPARAM(&mut col as *mut _ as isize));
    }
}

fn add_row(host: &Win32Host, kind: &str, hwnd: isize, values: &[String]) {
    let Some(first) = values.first() else { return };
    match kind {
        "list" => {
            let w = wide(first);
            unsafe {
                SendMessageW(HWND(hwnd as *mut _), LB_ADDSTRING, WPARAM(0),
                    LPARAM(w.as_ptr() as isize));
            }
        }
        "listview" => {
            let count = unsafe {
                SendMessageW(HWND(hwnd as *mut _), ctl::LVM_GETITEMCOUNT,
                    WPARAM(0), LPARAM(0)).0 as i32
            };
            let w = wide(first);
            let mut item = ctl::LVITEMW {
                mask: LIST_VIEW_ITEM_FLAGS(LVIF_TEXT.0),
                iItem: count,
                pszText: windows::core::PWSTR(w.as_ptr() as *mut _),
                cchTextMax: w.len() as i32,
                ..Default::default()
            };
            unsafe {
                SendMessageW(HWND(hwnd as *mut _), ctl::LVM_INSERTITEMW,
                    WPARAM(0), LPARAM(&mut item as *mut _ as isize));
                for (i, t) in values.iter().enumerate().skip(1) {
                    let tw = wide(t);
                    let mut it = ctl::LVITEMW {
                        iItem: count,
                        iSubItem: i as i32,
                        pszText: windows::core::PWSTR(tw.as_ptr() as *mut _),
                        cchTextMax: tw.len() as i32,
                        ..Default::default()
                    };
                    SendMessageW(HWND(hwnd as *mut _), ctl::LVM_SETITEMTEXTW,
                        WPARAM(0), LPARAM(&mut it as *mut _ as isize));
                }
            }
        }
        "tree" => {
            tree_insert(hwnd, 0, first);
        }
        _ => {}
    }
}

fn tab_insert(hwnd: isize, index: usize, label: &str) {
    let w = wide(label);
    let mut item = ctl::TCITEMW {
        mask: ctl::TCITEMHEADERA_MASK(1),
        pszText: windows::core::PWSTR(w.as_ptr() as *mut _),
        cchTextMax: w.len() as i32,
        ..Default::default()
    };
    unsafe {
        SendMessageW(HWND(hwnd as *mut _), ctl::TCM_INSERTITEMW,
            WPARAM(index), LPARAM(&mut item as *mut _ as isize));
    }
}

fn tree_insert(hwnd: isize, parent: isize, text: &str) -> isize {
    let w = wide(text);
    let item = TVITEMW {
        mask: TVIF_TEXT,
        pszText: windows::core::PWSTR(w.as_ptr() as *mut _),
        cchTextMax: w.len() as i32,
        ..Default::default()
    };
    let ins = TVINSERTSTRUCTW {
        hParent: HTREEITEM(parent),
        hInsertAfter: TVI_LAST,
        Anonymous: windows::Win32::UI::Controls::TVINSERTSTRUCTW_0 { item },
    };
    unsafe {
        SendMessageW(HWND(hwnd as *mut _), ctl::TVM_INSERTITEMW,
            WPARAM(0), LPARAM(&ins as *const _ as isize)).0 as isize
    }
}

pub(super) fn attach_child(host: &Win32Host, target: &str, widget_name: &str) {
    let t = resolve_key(host, target);
    let mut st = host.state.borrow_mut();
    if st.layouts.contains_key(&t) {
        st.layouts.get_mut(&t).unwrap()
            .children.push(LayoutChild::Widget(widget_name.to_string()));
        return;
    }
    if !st.windows.contains_key(&t) {
        return;
    }
    let root = ensure_root(&mut st, &t);
    if let Some(l) = st.layouts.get_mut(&root) {
        l.children.push(LayoutChild::Widget(widget_name.to_string()));
    }
}

pub(super) fn attach_child_value(host: &Win32Host, target: &str, child: LayoutChild) {
    let t = resolve_key(host, target);
    let mut st = host.state.borrow_mut();
    if st.layouts.contains_key(&t) {
        st.layouts.get_mut(&t).unwrap().children.push(child);
        return;
    }
    if !st.windows.contains_key(&t) {
        return;
    }
    let root = ensure_root(&mut st, &t);
    if let Some(l) = st.layouts.get_mut(&root) {
        l.children.push(child);
    }
}

fn ensure_root(st: &mut super::GuiState, window: &str) -> String {
    if let Some(wd) = st.windows.get(window) {
        if let Some(r) = &wd.root_layout {
            return r.clone();
        }
    }
    let root = format!("__root__{}", window);
    st.layouts.insert(root.clone(), LayoutNode {
        kind: "vertical".into(),
        parent_window: window.to_string(),
        children: Vec::new(),
    });
    if let Some(wd) = st.windows.get_mut(window) {
        wd.root_layout = Some(root.clone());
    }
    root
}

// ---------------------------------------------------------------- properties

pub(super) fn set_prop(host: &Win32Host, interp: &Interpreter, control: &str,
                       prop: &str, value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let kind = host.state.borrow().widgets.get(&key).map(|w| w.kind.clone());
    match prop {
        "text" | "caption" => {
            let v = interp.eval(value, env)?.to_text();
            if kind.as_deref() == Some("statusbar") {
                let sb = host.state.borrow().statusbars.get(&key).cloned();
                if let Some(sb) = sb {
                    set_statusbar_text(sb, &v, 0);
                }
                return Ok(Value::Nothing);
            }
            let hwnd = host.state.borrow().widgets.get(&key).map(|w| w.hwnd);
            if let Some(h) = hwnd {
                set_text_w(h, &v);
            }
            Ok(Value::Nothing)
        }
        "value" => set_value(host, interp, &key, kind.as_deref(), value, env, line),
        "items" => {
            let items = match interp.eval(value, env)? {
                Value::List(l) => l.borrow().iter().map(|v| v.to_text()).collect::<Vec<_>>(),
                other => vec![other.to_text()],
            };
            let hwnd = host.state.borrow().widgets.get(&key).map(|w| w.hwnd);
            if let Some(h) = hwnd {
                unsafe {
                    SendMessageW(HWND(h as *mut _), LB_RESETCONTENT, WPARAM(0), LPARAM(0));
                    SendMessageW(HWND(h as *mut _), CB_RESETCONTENT, WPARAM(0), LPARAM(0));
                }
                for it in &items {
                    let w = wide(it);
                    unsafe {
                        SendMessageW(HWND(h as *mut _), LB_ADDSTRING,
                            WPARAM(0), LPARAM(w.as_ptr() as isize));
                        SendMessageW(HWND(h as *mut _), CB_ADDSTRING,
                            WPARAM(0), LPARAM(w.as_ptr() as isize));
                    }
                }
            }
            Ok(Value::Nothing)
        }
        "font" => {
            let (n, sz, b, i) = match interp.eval(value, env)? {
                Value::List(l) => {
                    let v: Vec<Value> = l.borrow().clone();
                    (v.first().map(|x| x.to_text()).unwrap_or_default(),
                     v.get(1).and_then(|x| x.as_f64()).unwrap_or(9.0),
                     v.get(2).map(|x| x.truthy()).unwrap_or(false),
                     v.get(3).map(|x| x.truthy()).unwrap_or(false))
                }
                other => (other.to_text(), 9.0, false, false),
            };
            let hwnd = host.state.borrow().widgets.get(&key).map(|w| w.hwnd);
            if let Some(h) = hwnd {
                let f = make_font(host, &n, sz, b, i);
                unsafe {
                    SendMessageW(HWND(h as *mut _), WM_SETFONT, WPARAM(f as usize), LPARAM(1));
                }
            }
            {
                let mut st = host.state.borrow_mut();
                if st.widgets.get(&key).map(|w| w.kind == "codeeditor").unwrap_or(false) {
                    let es = st.editor_state.entry(key.clone()).or_default();
                    es.font_name = Some(n);
                    es.font_size = Some(sz);
                }
            }
            Ok(Value::Nothing)
        }
        "theme" => {
            let name_l = interp.eval(value, env)?.to_text().to_ascii_lowercase();
            let preset = match theme_preset(&name_l) {
                Some(p) => p,
                None => {
                    return Err(SeplError::runtime(
                        format!("Unknown theme '{}'", name_l), line)
                        .with_code("E2020", Some("Use light, dark, monokai or qbasic")));
                }
            };
            let hwnd = {
                let mut st = host.state.borrow_mut();
                if st.widgets.get(&key).map(|w| w.kind == "codeeditor").unwrap_or(false) {
                    let es = st.editor_state.entry(key.clone()).or_default();
                    es.theme = name_l;
                }
                if let Some(w) = st.widgets.get_mut(&key) {
                    w.bg = Some(preset.0);
                    w.fg = Some(preset.1);
                    Some(w.hwnd)
                } else {
                    None
                }
            };
            if let Some(h) = hwnd {
                unsafe {
                    let _ = windows::Win32::Graphics::Gdi::InvalidateRect(
                        HWND(h as *mut _), None, true);
                }
            }
            Ok(Value::Nothing)
        }
        "language" => {
            let name_l = interp.eval(value, env)?.to_text().to_ascii_lowercase();
            if !matches!(name_l.as_str(), "python" | "sepl" | "plaintext" | "markdown") {
                return Err(SeplError::runtime(
                    format!("Unknown language '{}'", name_l), line)
                    .with_code("E2020", Some("Use python, sepl, plaintext or markdown")));
            }
            let mut st = host.state.borrow_mut();
            if st.widgets.get(&key).map(|w| w.kind == "codeeditor").unwrap_or(false) {
                let es = st.editor_state.entry(key.clone()).or_default();
                es.language = name_l;
            }
            Ok(Value::Nothing)
        }
        "background" => {
            let c = super::window::color_from_value(&interp.eval(value, env)?)?;
            host.state.borrow_mut().widgets.get_mut(&key).map(|w| w.bg = Some(c));
            Ok(Value::Nothing)
        }
        p if p.starts_with("field:") => {
            let field: usize = p[6..].trim().parse().unwrap_or(1);
            let v = interp.eval(value, env)?.to_text();
            let sb = host.state.borrow().statusbars.get(&key).cloned();
            if let Some(sb) = sb {
                set_statusbar_text(sb, &v, field.saturating_sub(1));
            }
            Ok(Value::Nothing)
        }
        _ => Err(SeplError::runtime(
            format!("Unknown property '{}' for '{}'", prop, control), line)),
    }
}

pub(super) fn set_statusbar_text(sb: isize, text: &str, part: usize) {
    use windows::Win32::UI::Controls::SB_SETTEXTW;
    let w = wide(text);
    unsafe {
        SendMessageW(HWND(sb as *mut _), SB_SETTEXTW,
            WPARAM(part), LPARAM(w.as_ptr() as isize));
    }
}

fn eval_num(interp: &Interpreter, e: &Expr, env: &mut Vars, line: usize) -> PResult<f64> {
    interp.eval(e, env)?.as_f64()
        .ok_or_else(|| SeplError::runtime("Expected a number", line))
}

fn set_value(host: &Win32Host, interp: &Interpreter, key: &str, kind: Option<&str>,
             value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let hwnd = host.state.borrow().widgets.get(key).map(|w| w.hwnd);
    let Some(h) = hwnd else {
        return Ok(Value::Nothing);
    };
    let send = |msg: u32, wp: usize, lp: isize| -> isize {
        unsafe { SendMessageW(HWND(h as *mut _), msg, WPARAM(wp), LPARAM(lp)).0 as isize }
    };
    match kind {
        Some("checkbox") => {
            let on = interp.eval(value, env)?.truthy();
            send(wam::BM_SETCHECK, on as usize, 0);
        }
        Some("slider") => {
            let n = eval_num(interp, value, env, line)?;
            send(ctl::TBM_SETPOS, 1, n as isize);
        }
        Some("spinner") => {
            let n = eval_num(interp, value, env, line)?;
            send(ctl::UDM_SETPOS32, 0, n as isize);
        }
        Some("progressbar") => {
            let n = eval_num(interp, value, env, line)?;
            send(ctl::PBM_SETPOS, 0, n as isize);
        }
        Some("dropdown") => {
            let want = interp.eval(value, env)?.to_text();
            let count = send(CB_GETCOUNT, 0, 0) as i32;
            let mut found = -1i32;
            for i in 0..count {
                if combo_item(h, i) == want {
                    found = i;
                    break;
                }
            }
            if found >= 0 {
                send(CB_SETCURSEL, found as usize, 0);
            }
        }
        Some("list") => {
            let want = interp.eval(value, env)?.to_text();
            let count = send(LB_GETCOUNT, 0, 0) as i32;
            let mut found = -1i32;
            for i in 0..count {
                if list_item(h, i) == want {
                    found = i;
                    break;
                }
            }
            if found >= 0 {
                send(LB_SETCURSEL, found as usize, 0);
            }
        }
        Some("tab") => {
            let n = eval_num(interp, value, env, line)?;
            send(ctl::TCM_SETCURSEL, (n as i32 - 1).max(0) as usize, 0);
        }
        _ => {
            return Err(SeplError::runtime(
                format!("Cannot set a value on '{}'", key), line))
        }
    }
    Ok(Value::Nothing)
}

fn combo_item(h: isize, i: i32) -> String {
    unsafe {
        let len = SendMessageW(HWND(h as *mut _), CB_GETLBTEXTLEN,
            WPARAM(i as usize), LPARAM(0)).0 as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 2];
        SendMessageW(HWND(h as *mut _), CB_GETLBTEXT,
            WPARAM(i as usize), LPARAM(buf.as_mut_ptr() as isize));
        let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..end])
    }
}

fn list_item(h: isize, i: i32) -> String {
    unsafe {
        let len = SendMessageW(HWND(h as *mut _), LB_GETTEXTLEN,
            WPARAM(i as usize), LPARAM(0)).0 as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 2];
        SendMessageW(HWND(h as *mut _), LB_GETTEXT,
            WPARAM(i as usize), LPARAM(buf.as_mut_ptr() as isize));
        let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..end])
    }
}

// ---------------------------------------------------------------- reads

pub(super) fn read_widget(host: &Win32Host, control: &str, what: &str,
                          line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let st = host.state.borrow();
    let info = st.widgets.get(&key).cloned();
    let sb = st.statusbars.get(&key).cloned();
    drop(st);
    let Some(wi) = info else {
        if sb.is_some() {
            return Ok(Value::Str(if what == "text" { statusbar_text(sb.unwrap(), 0) } else { String::new() }));
        }
        return Err(SeplError::runtime(
            format!("No control named '{}'", control), line));
    };
    let h = wi.hwnd;
    let kind = wi.kind.clone();
    let send = |msg: u32, wp: usize, lp: isize| -> isize {
        unsafe { SendMessageW(HWND(h as *mut _), msg, WPARAM(wp), LPARAM(lp)).0 as isize }
    };
    match what {
        "text" => Ok(Value::Str(match kind.as_str() {
            "statusbar" => statusbar_text(sb.unwrap_or(0), 0),
            _ => get_text_w(h),
        })),
        "value" => Ok(match kind.as_str() {
            "checkbox" => Value::Bool(send(wam::BM_GETCHECK, 0, 0) == BST_CHECKED.0 as isize),
            "slider" => Value::Int(send(TBM_GETPOS, 0, 0) as i64),
            "spinner" => Value::Int(unsafe {
                SendMessageW(HWND(h as *mut _), ctl::UDM_GETPOS32, WPARAM(0), LPARAM(0)).0 as i64
            }),
            "progressbar" => Value::Int(send(ctl::PBM_GETPOS, 0, 0) as i64),
            "dropdown" => {
                let sel = send(CB_GETCURSEL, 0, 0);
                if sel < 0 {
                    Value::Str(String::new())
                } else {
                    Value::Str(combo_item(h, sel as i32))
                }
            }
            "list" => {
                let sel = send(LB_GETCURSEL, 0, 0);
                if sel < 0 {
                    Value::Str(String::new())
                } else {
                    Value::Str(list_item(h, sel as i32))
                }
            }
            "tab" => Value::Int(send(ctl::TCM_GETCURSEL, 0, 0) as i64 + 1),
            _ => Value::Str(get_text_w(h)),
        }),
        "selection" => Ok(match kind.as_str() {
            "dropdown" | "list" => {
                let sel = send(if kind == "list" { LB_GETCURSEL } else { CB_GETCURSEL }, 0, 0);
                let text = if sel < 0 {
                    String::new()
                } else if kind == "list" {
                    list_item(h, sel as i32)
                } else {
                    combo_item(h, sel as i32)
                };
                Value::Str(text)
            }
            "textbox" | "textarea" | "codeeditor" => {
                let full = get_text_w(h);
                let (start, end) = sel_range(h);
                if start == 0 && end == 0 {
                    Value::Str(full)
                } else {
                    let chars: Vec<u16> = full.encode_utf16().collect();
                    let s = (start as usize).min(chars.len());
                    let e = (end as usize).min(chars.len());
                    Value::Str(String::from_utf16_lossy(&chars[s..e]))
                }
            }
            _ => Value::Str(get_text_w(h)),
        }),
        "caretline" | "caretcolumn" => {
            let idx = send(EM_LINEFROMCHAR, usize::MAX, 0);
            if what == "caretline" {
                return Ok(Value::Int(idx as i64 + 1));
            }
            let line_start = send(EM_LINEINDEX, idx as usize, 0);
            let (caret, _) = sel_range_raw(h);
            Ok(Value::Int(caret as i64 - line_start as i64 + 1))
        }
        _ => Err(SeplError::runtime(
            format!("Cannot read '{}' from '{}'", what, control), line)),
    }
}

fn sel_range(h: isize) -> (i32, i32) {
    sel_range_raw(h)
}

fn sel_range_raw(h: isize) -> (i32, i32) {
    unsafe {
        let start = SendMessageW(HWND(h as *mut _), EM_GETSEL, WPARAM(0), LPARAM(0)).0 as usize;
        ((start & 0xffff) as i32, (start >> 16) as i32)
    }
}

fn statusbar_text(sb: isize, part: usize) -> String {
    use windows::Win32::UI::Controls::SB_GETTEXTW;
    unsafe {
        let len = SendMessageW(HWND(sb as *mut _), SB_GETTEXTW,
            WPARAM(part), LPARAM(0)).0 as usize;
        if len == 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len + 2];
        SendMessageW(HWND(sb as *mut _), SB_GETTEXTW,
            WPARAM(part), LPARAM(buf.as_mut_ptr() as isize));
        let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
        String::from_utf16_lossy(&buf[..end])
    }
}

pub(super) fn brush_for(colorref: u32) -> HBRUSH {
    unsafe { CreateSolidBrush(COLORREF(colorref)) }
}



#[cfg(windows)]
type ColorPreset = (u32, u32);

#[cfg(windows)]
fn theme_preset(name: &str) -> Option<ColorPreset> {
    fn rgb(hex: &str) -> u32 {
        let n = u32::from_str_radix(hex, 16).unwrap_or(0);
        ((n & 0xff) << 16) | (n & 0xff00) | ((n >> 16) & 0xff)
    }
    match name {
        "light" => Some((rgb("ffffff"), rgb("000000"))),
        "dark" => Some((rgb("2e2e2e"), rgb("f0f0f0"))),
        "monokai" => Some((rgb("272822"), rgb("f8f8f2"))),
        "qbasic" => Some((rgb("0000a8"), rgb("ffff55"))),
        _ => None,
    }
}

