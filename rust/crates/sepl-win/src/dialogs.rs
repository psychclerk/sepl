//! Native dialogs: message boxes, input/choice dialogs (built as popup windows
//! with a local message loop — no DLGTEMPLATE ABI), and the file / folder /
//! color pickers.

use sepl_ast::Expr;
use sepl_vm::value::{SeplError, Value};
use sepl_vm::{PResult, Interpreter};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, GetOpenFileNameW, GetSaveFileNameW, CHOOSECOLORW, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, BROWSEINFOW};
use windows::Win32::UI::WindowsAndMessaging as wam;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetDlgItem, GetWindowTextLengthW, GetWindowTextW, MessageBoxW,
    SendMessageW, SetWindowTextW,
    BS_DEFPUSHBUTTON, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_PASSWORD,
    ES_WANTRETURN, LBS_NOTIFY, WS_BORDER, WS_HSCROLL, WS_VSCROLL,
};

use super::common_controls::{get_text_w, hinstance, pw, wide};
use super::window::Win32Host;

type Vars = std::collections::HashMap<String, Value>;

fn owner_hwnd(host: &Win32Host) -> HWND {
    let cur = host.state.borrow().current_window.clone();
    if let Some(w) = host.state.borrow().windows.get(&cur) {
        return HWND(w.hwnd as *mut _);
    }
    host.state.borrow().windows.values().next()
        .map(|w| HWND(w.hwnd as *mut _)).unwrap_or(HWND(std::ptr::null_mut()))
}

// ---------------------------------------------------------------- pickers

pub(super) fn file_dialog(host: &Win32Host, save: bool) -> PResult<Value> {
    let mut buf = vec![0u16; 260];
    let mut filter = wide("All files (*.*)\0*.*\0");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: windows::core::PCWSTR::from_raw(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: 260,
        Flags: if save {
            windows::Win32::UI::Controls::Dialogs::OFN_FILEMUSTEXIST
                | windows::Win32::UI::Controls::Dialogs::OFN_OVERWRITEPROMPT
        } else {
            windows::Win32::UI::Controls::Dialogs::OFN_FILEMUSTEXIST
        },
        hwndOwner: owner_hwnd(host),
        ..Default::default()
    };
    let ok = unsafe {
        if save { GetSaveFileNameW(&mut ofn) } else { GetOpenFileNameW(&mut ofn) }
    };
    if ok.as_bool() {
        let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
        return Ok(Value::Str(String::from_utf16_lossy(&buf[..end])));
    }
    Ok(Value::Str(String::new()))
}

pub(super) fn folder_dialog(host: &Win32Host) -> PResult<Value> {
    let title = wide("Choose a folder");
    let mut bi = BROWSEINFOW {
        hwndOwner: owner_hwnd(host),
        lpszTitle: windows::core::PCWSTR::from_raw(title.as_ptr()),
        ulFlags: 0x0040,
        ..Default::default()
    };
    let pidl = unsafe { SHBrowseForFolderW(&mut bi) };
    if pidl.is_null() {
        return Ok(Value::Str(String::new()));
    }
    let mut path = [0u16; 260];
    let ok = unsafe { SHGetPathFromIDListW(pidl, &mut path) };
    if ok.as_bool() {
        let end = path.iter().position(|c| *c == 0).unwrap_or(0);
        return Ok(Value::Str(String::from_utf16_lossy(&path[..end])));
    }
    Ok(Value::Str(String::new()))
}

pub(super) fn color_dialog(host: &Win32Host, interp: &Interpreter, def: Option<&Expr>,
                           env: &mut Vars) -> PResult<Value> {
    let mut default = COLORREF(0);
    if let Some(e) = def {
        if let Ok(v) = interp.eval(e, env) {
            if let Ok(c) = super::window::color_from_value(&v) {
                default = COLORREF(c);
            }
        }
    }
    let mut custom: [COLORREF; 16] = [COLORREF(0); 16];
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner_hwnd(host),
        rgbResult: default,
        lpCustColors: custom.as_mut_ptr(),
        Flags: windows::Win32::UI::Controls::Dialogs::CC_FULLOPEN,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut cc) }.as_bool() {
        let c = cc.rgbResult.0;
        return Ok(Value::Str(format!("#{:02x}{:02x}{:02x}",
            c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff)));
    }
    Ok(Value::Str(String::new()))
}

// ---------------------------------------------------------------- message boxes

fn mb_style(kind: &str) -> (wam::MESSAGEBOX_STYLE, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, IDRETRY, IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION,
        MB_ICONWARNING, MB_OK, MB_OKCANCEL, MB_RETRYCANCEL, MB_YESNO, MB_YESNOCANCEL,
    };
    match kind {
        "question" => (MB_YESNO | MB_ICONQUESTION, IDYES.0),
        "okcancel" => (MB_OKCANCEL | MB_ICONQUESTION, IDOK.0),
        "yesnocancel" => (MB_YESNOCANCEL | MB_ICONQUESTION, IDYES.0),
        "retrycancel" => (MB_RETRYCANCEL | MB_ICONWARNING, IDRETRY.0),
        "warning" => (MB_OKCANCEL | MB_ICONWARNING, IDOK.0),
        "error" => (MB_OKCANCEL | MB_ICONERROR, IDOK.0),
        _ => (MB_OK | MB_ICONINFORMATION, IDOK.0),
    }
}

/// Statement `show an info/warning/error saying "..."` — fire and forget.
pub(super) fn msg_box(host: &Win32Host, kind: &str, message: &str) {
    let (style, _) = mb_style(kind);
    let (t, c) = (wide(message), wide("SEPL"));
    unsafe {
        MessageBoxW(owner_hwnd(host),
            windows::core::PCWSTR::from_raw(t.as_ptr()),
            windows::core::PCWSTR::from_raw(c.as_ptr()), style);
    }
}

/// Expression dialogs; returns the SEPL value of the user's answer.
pub(super) fn ask_dialog(host: &Win32Host, interp: &Interpreter, kind: &str,
                         prompt_text: &str, choices: Option<&Vec<Value>>) -> PResult<Value> {
    use windows::Win32::UI::WindowsAndMessaging::{IDNO, IDOK, IDRETRY, IDYES};
    let (style, yes_id) = mb_style(kind);
    match kind {
        "question" | "okcancel" => {
            let (t, c) = (wide(prompt_text), wide("SEPL"));
            let r = unsafe {
                MessageBoxW(owner_hwnd(host),
                    windows::core::PCWSTR::from_raw(t.as_ptr()),
                    windows::core::PCWSTR::from_raw(c.as_ptr()), style)
            };
            Ok(Value::Bool(r.0 == yes_id))
        }
        "yesnocancel" => {
            let (t, c) = (wide(prompt_text), wide("SEPL"));
            let r = unsafe {
                MessageBoxW(owner_hwnd(host),
                    windows::core::PCWSTR::from_raw(t.as_ptr()),
                    windows::core::PCWSTR::from_raw(c.as_ptr()), style)
            };
            Ok(Value::Str(if r == IDYES { "yes".into() }
                else if r == IDNO { "no".into() } else { "cancel".into() }))
        }
        "retrycancel" => {
            let (t, c) = (wide(prompt_text), wide("SEPL"));
            let r = unsafe {
                MessageBoxW(owner_hwnd(host),
                    windows::core::PCWSTR::from_raw(t.as_ptr()),
                    windows::core::PCWSTR::from_raw(c.as_ptr()), style)
            };
            Ok(Value::Str(if r == IDRETRY { "retry".into() } else { "cancel".into() }))
        }
        "warning" | "error" | "information" => {
            let (t, c) = (wide(prompt_text), wide("SEPL"));
            let r = unsafe {
                MessageBoxW(owner_hwnd(host),
                    windows::core::PCWSTR::from_raw(t.as_ptr()),
                    windows::core::PCWSTR::from_raw(c.as_ptr()), style)
            };
            Ok(Value::Bool(r == IDOK))
        }
        "input:text" | "input:number" | "password" | "longtext" => {
            let typed = if kind == "input:number" { "number" }
                else if kind == "password" { "password" }
                else if kind == "longtext" { "longtext" }
                else { "text" };
            let r = modal_input(host, prompt_text, typed, "")?;
            if kind == "input:number" {
                return Ok(r.as_f64().map(Value::Float).unwrap_or(Value::Nothing));
            }
            Ok(r)
        }
        "choice" => {
            let items: Vec<String> = choices
                .map(|cs| cs.iter().map(|v| v.to_text()).collect())
                .unwrap_or_default();
            modal_choice(host, prompt_text, &items)
        }
        _ => {
            let _ = (IDOK, interp);
            Ok(Value::Nothing)
        }
    }
}

// ---------------------------------------------------------------- modal windows

thread_local! {
    static DIALOG_DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DIALOG_RESULT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    static DIALOG_Windows: std::cell::RefCell<Vec<isize>> = const { std::cell::RefCell::new(Vec::new()) };
    static DIALOG_TEXT: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    static DIALOG_SEL: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

fn modal_window(host: &Win32Host, title: &str, w: i32, h: i32) -> PResult<isize> {
    let hwnd = unsafe {
        wam::CreateWindowExW(
            wam::WINDOW_EX_STYLE(0),
            pw(&wide("SEPLDIALOG")),
            pw(&wide(title)),
            wam::WINDOW_STYLE((wam::WS_POPUP | wam::WS_CAPTION | wam::WS_SYSMENU).0),
            80, 80, w, h,
            owner_hwnd(host),
            wam::HMENU(std::ptr::null_mut()),
            hinstance(),
            None,
        )
    }
    .map_err(|e| SeplError::runtime(format!("Cannot open dialog: {}", e), 0))?
    .0 as isize;
    DIALOG_Windows.with(|d| d.borrow_mut().push(hwnd));
    Ok(hwnd)
}

fn modal_child(hwnd: isize, class: &str, text: &str, x: i32, y: i32, w: i32, h: i32,
               id: i32, extra: i32) -> isize {
    unsafe {
        wam::CreateWindowExW(
            wam::WINDOW_EX_STYLE(0),
            pw(&wide(class)),
            pw(&wide(text)),
            wam::WINDOW_STYLE((wam::WS_CHILD | wam::WS_VISIBLE).0 | extra as u32),
            x, y, w, h,
            HWND(hwnd as *mut _),
            wam::HMENU(id as usize as *mut core::ffi::c_void),
            hinstance(),
            None,
        )
    }
    .map(|c| c.0 as isize)
    .unwrap_or(0)
}

fn modal_edit_text(hdlg: isize) -> String {
    let edit = unsafe {
        GetDlgItem(HWND(hdlg as *mut _), 1001).unwrap_or(HWND(std::ptr::null_mut()))
    };
    if edit.0.is_null() {
        return String::new();
    }
    unsafe {
        let len = GetWindowTextLengthW(edit);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        GetWindowTextW(edit, &mut buf);
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..end])
    }
}

fn modal_list_selection(hdlg: isize) -> Option<String> {
    let list = unsafe {
        GetDlgItem(HWND(hdlg as *mut _), 1002).unwrap_or(HWND(std::ptr::null_mut()))
    };
    if list.0.is_null() {
        return None;
    }
    let sel = unsafe {
        wam::SendMessageW(list, wam::LB_GETCURSEL, WPARAM(0), LPARAM(0)).0
    };
    if sel < 0 {
        return None;
    }
    unsafe {
        let len = wam::SendMessageW(list, wam::LB_GETTEXTLEN,
            WPARAM(sel as usize), LPARAM(0)).0 as usize;
        if len == 0 {
            return Some(String::new());
        }
        let mut buf = vec![0u16; len + 2];
        wam::SendMessageW(list, wam::LB_GETTEXT,
            WPARAM(sel as usize), LPARAM(buf.as_mut_ptr() as isize));
        let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// True when the window is one of our modal dialogs and the command id
/// closes it. Reads the answer BEFORE the dialog is destroyed.
pub(super) fn handle_modal_command(host: &Win32Host, hwnd: isize, id: i32) -> bool {
    let ours = DIALOG_Windows.with(|d| d.borrow().contains(&hwnd));
    if !ours {
        return false;
    }
    match id {
        1 => {
            let text = modal_edit_text(hwnd);
            let sel = modal_list_selection(hwnd).unwrap_or_default();
            DIALOG_TEXT.with(|t| *t.borrow_mut() = text);
            DIALOG_SEL.with(|s| *s.borrow_mut() = sel);
            DIALOG_RESULT.with(|r| r.set(1));
            DIALOG_DONE.with(|d| d.set(true));
            true
        }
        2 => {
            DIALOG_RESULT.with(|r| r.set(0));
            DIALOG_DONE.with(|d| d.set(true));
            true
        }
        _ => false,
    }
}

pub(super) fn close_modal(host: &Win32Host, hwnd: isize) {
    DIALOG_RESULT.with(|r| r.set(0));
    DIALOG_DONE.with(|d| d.set(true));
    unsafe {
        let _ = wam::DestroyWindow(HWND(hwnd as *mut _));
    }
    let _ = host;
}

fn run_modal_loop() {
    let mut msg = wam::MSG::default();
    DIALOG_DONE.with(|d| d.set(false));
    unsafe {
        while !DIALOG_DONE.with(|d| d.get()) {
            let r = wam::GetMessageW(&mut msg, None, 0, 0);
            if r.as_bool() {
                let _ = wam::TranslateMessage(&msg);
                wam::DispatchMessageW(&msg);
            } else {
                break;
            }
        }
    }
}

fn finish_modal(host: &Win32Host, hdlg: isize, owner: HWND) {
    unsafe {
        let _ = EnableWindow(owner, true);
        let _ = wam::DestroyWindow(HWND(hdlg as *mut _));
    }
    DIALOG_Windows.with(|d| d.borrow_mut().retain(|h| *h != hdlg));
    let _ = host;
}

fn modal_input(host: &Win32Host, prompt: &str, typed: &str, initial: &str) -> PResult<Value> {
    let owner = owner_hwnd(host);
    let hdlg = modal_window(host, "SEPL", 340, if typed == "longtext" { 220 } else { 140 })?;
    modal_child(hdlg, "STATIC", prompt, 12, 12, 310, 20, 1000, 0);
    let extra = match typed {
        "password" => ES_PASSWORD,
        "longtext" => ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN
            | WS_VSCROLL.0 as i32 | WS_HSCROLL.0 as i32,
        _ => ES_AUTOHSCROLL,
    };
    let edit = modal_child(hdlg, "EDIT", initial, 12, 38, 310,
        if typed == "longtext" { 110 } else { 24 }, 1001, extra);
    let ok_y = if typed == "longtext" { 156 } else { 76 };
    modal_child(hdlg, "BUTTON", "OK", 130, ok_y, 90, 26, 1, BS_DEFPUSHBUTTON);
    modal_child(hdlg, "BUTTON", "Cancel", 228, ok_y, 90, 26, 2, 0);
    unsafe {
        let _ = UpdateWindow(HWND(hdlg as *mut _));
        let _ = SetFocus(HWND(edit as *mut _));
        let _ = EnableWindow(owner, false);
    }
    run_modal_loop();
    finish_modal(host, hdlg, owner);
    let text = DIALOG_TEXT.with(|t| t.borrow().clone());
    if typed == "number" {
        if let Ok(i) = text.parse::<i64>() {
            return Ok(Value::Int(i));
        }
        if let Ok(f) = text.parse::<f64>() {
            return Ok(Value::Float(f));
        }
        return Ok(Value::Nothing);
    }
    Ok(Value::Str(text))
}

fn modal_choice(host: &Win32Host, prompt: &str, items: &[String]) -> PResult<Value> {
    let owner = owner_hwnd(host);
    let hdlg = modal_window(host, "SEPL", 340, 260)?;
    modal_child(hdlg, "STATIC", prompt, 12, 12, 310, 20, 1000, 0);
    let list = modal_child(hdlg, "LISTBOX", "", 12, 38, 310, 140, 1002,
        LBS_NOTIFY | wam::WS_BORDER.0 as i32 | wam::WS_VSCROLL.0 as i32);
    for it in items {
        let w = wide(it);
        unsafe {
            wam::SendMessageW(HWND(list as *mut _), wam::LB_ADDSTRING,
                WPARAM(0), LPARAM(w.as_ptr() as isize));
        }
    }
    modal_child(hdlg, "BUTTON", "OK", 130, 192, 90, 26, 1, BS_DEFPUSHBUTTON);
    modal_child(hdlg, "BUTTON", "Cancel", 228, 192, 90, 26, 2, 0);
    unsafe {
        let _ = UpdateWindow(HWND(hdlg as *mut _));
        let _ = EnableWindow(owner, false);
    }
    DIALOG_DONE.with(|d| d.set(false));
    let mut msg = wam::MSG::default();
    unsafe {
        while !DIALOG_DONE.with(|d| d.get()) {
            let r = wam::GetMessageW(&mut msg, None, 0, 0);
            if r.as_bool() {
                let _ = wam::TranslateMessage(&msg);
                wam::DispatchMessageW(&msg);
            } else {
                break;
            }
        }
        let _ = EnableWindow(owner, true);
        let _ = wam::DestroyWindow(HWND(hdlg as *mut _));
    }
    DIALOG_Windows.with(|d| d.borrow_mut().retain(|h| *h != hdlg));
    if DIALOG_RESULT.with(|r| r.get()) == 0 {
        return Ok(Value::Nothing);
    }
    let sel = DIALOG_SEL.with(|s| s.borrow().clone());
    if sel.is_empty() {
        return Ok(Value::Nothing);
    }
    Ok(Value::Str(sel))
}
