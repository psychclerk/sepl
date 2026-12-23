//! Layout engine: positions child widgets inside a window using the same
//! rules as the wxPython backend (vertical/horizontal box, 2-column grid,
//! tab pages; stretchy kinds absorb leftover space, `aligned` overrides).

use super::window::Win32Host;
use super::{LayoutChild, WindowData};

pub const STRETCHY: &[&str] = &[
    "textarea", "list", "listview", "tree", "codeeditor", "markdownviewer", "webview",
];

pub fn default_height(kind: &str) -> i32 {
    match kind {
        "button" => 36,
        "label" => 22,
        "heading" => 32,
        "checkbox" => 26,
        "textbox" => 28,
        "dropdown" => 30,
        "slider" => 38,
        "progressbar" => 24,
        "spinner" => 28,
        "separator" => 10,
        _ => 24,
    }
}

fn is_stretchy(kind: &str) -> bool {
    STRETCHY.contains(&kind)
}

const GAP: i32 = 8;

struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

pub fn relayout_window(host: &Win32Host, hwnd: isize) {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    let info = {
        let st = host.state.borrow();
        match st.windows.values().find(|w| w.hwnd == hwnd) {
            Some(w) => (w.root_layout.clone(), w.statusbar.is_some(), w.toolbar.is_some()),
            None => return,
        }
    };
    let (root, has_statusbar, has_toolbar) = info;
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(HWND(hwnd as *mut _), &mut rect);
    }
    let mut top = 0;
    if has_toolbar {
        top = 34;
    }
    let bottom_reserve = if has_statusbar { 26 } else { 0 };
    let area = Rect {
        x: 10,
        y: top + 10,
        w: rect.right - rect.left - 20,
        h: rect.bottom - rect.top - top - 10 - bottom_reserve,
    };
    if area.w < 20 || area.h < 20 {
        return;
    }
    if let Some(root_name) = root {
        let node = host.state.borrow().layouts.get(&root_name).map(|n| (n.kind.clone(), n.children.clone()));
        if let Some((kind, children)) = node {
            layout_container(host, hwnd, &kind, &children, &area);
        }
    }
}

fn child_kind(host: &Win32Host, child: &LayoutChild) -> Option<(String, String)> {
    let st = host.state.borrow();
    match child {
        LayoutChild::Widget(n) => st.widgets.get(n).map(|w| (n.clone(), w.kind.clone())),
        LayoutChild::Layout(n) => st.layouts.get(n).map(|l| (n.clone(), l.kind.clone())),
        LayoutChild::Separator => Some(("__sep__".into(), "separator".into())),
    }
}

fn layout_container(host: &Win32Host, hwnd: isize, kind: &str, children: &[LayoutChild], area: &Rect) {
    let entries: Vec<(String, String)> =
        children.iter().filter_map(|c| child_kind(host, c)).collect();
    let vertical = kind != "horizontal";

    if kind == "grid" {
        layout_grid(host, hwnd, &entries, area);
        return;
    }

    let n = entries.len() as i32;
    if n == 0 {
        return;
    }
    let fixed_total: i32 = entries
        .iter()
        .filter(|(_, k)| !is_stretchy(k))
        .map(|(_, k)| if vertical { default_height(k) } else { 90 })
        .sum();
    let stretch_count: i32 = entries.iter().filter(|(_, k)| is_stretchy(k)).count() as i32;
    let gaps = GAP * (n - 1);
    let main_len = if vertical { area.h } else { area.w };
    let stretch_each = if stretch_count > 0 {
        ((main_len - fixed_total - gaps) / stretch_count).max(40)
    } else {
        0
    };
    let cross = if vertical { area.w } else { area.h };

    let mut pos = if vertical { area.y } else { area.x };
    for (name, k) in &entries {
        let len = if is_stretchy(k) {
            stretch_each
        } else if vertical {
            default_height(k)
        } else {
            90
        };
        let rect = if vertical {
            Rect { x: area.x, y: pos, w: cross, h: len }
        } else {
            Rect { x: pos, y: area.y, w: len, h: cross }
        };
        pos += len + GAP;

        if k == "tab" || kind_of_widget(host, name).as_deref() == Some("tab") {
            layout_notebook(host, hwnd, name, &rect);
            continue;
        }
        if host.state.borrow().layouts.contains_key(name) {
            let kids = children_clone(host, name);
            layout_container(host, hwnd, k, &kids, &rect);
            continue;
        }
        let align = host.state.borrow().widgets.get(name).and_then(|w| w.align.clone());
        let (x, y, w, h) = apply_align(&align, &rect, area, vertical);
        place(host, name, x, y, w, h);
    }
}

fn kind_of_widget(host: &Win32Host, name: &str) -> Option<String> {
    host.state.borrow().widgets.get(name).map(|w| w.kind.clone())
}

fn children_clone(host: &Win32Host, name: &str) -> Vec<LayoutChild> {
    host.state.borrow()
        .layouts.get(name)
        .map(|l| l.children.clone())
        .unwrap_or_default()
}

fn layout_grid(host: &Win32Host, hwnd: isize, entries: &[(String, String)], area: &Rect) {
    let cols: i32 = 2;
    let rows = (entries.len() as i32 + cols - 1) / cols;
    if rows == 0 {
        return;
    }
    let col_w = area.w / cols;
    let mut stretch_rows: Vec<bool> = Vec::new();
    for r in 0..rows {
        let any_stretch = entries
            .iter()
            .skip((r * cols) as usize)
            .take(cols as usize)
            .any(|(_, k)| is_stretchy(k));
        stretch_rows.push(any_stretch);
    }
    let stretch_row_count = stretch_rows.iter().filter(|b| **b).count() as i32;
    let fixed_row_h: i32 = 34;
    let row_h_stretch = if stretch_row_count > 0 {
        ((area.h - fixed_row_h * (rows as i32 - stretch_row_count) - GAP * (rows as i32 - 1))
            / stretch_row_count)
            .max(40)
    } else {
        fixed_row_h
    };
    for (i, (name, k)) in entries.iter().enumerate() {
        let ii = i as i32;
        let r = ii / cols;
        let c = ii % cols;
        let rh = if stretch_rows[r as usize] { row_h_stretch } else { fixed_row_h };
        let rect = Rect { x: area.x + c * col_w, y: area.y + r * (rh + GAP), w: col_w - 6, h: rh };
        if k == "tab" {
            layout_notebook(host, hwnd, name, &rect);
            continue;
        }
        if host.state.borrow().layouts.contains_key(name) {
            let kids = children_clone(host, name);
            layout_container(host, hwnd, k, &kids, &rect);
            continue;
        }
        // Non-stretchy controls keep their natural (creation) size; the grid
        // cell only determines the position. Stretchy kinds (text areas,
        // lists, trees, tabs) fill their cell.
        if !is_stretchy(k) {
            let (w, h) = current_size(host, name);
            place(host, name, rect.x, rect.y, w, h);
            continue;
        }
        place(host, name, rect.x, rect.y, rect.w, rect.h);
    }
}

/// Current client size of a widget (falls back to the creation default).
fn current_size(host: &Win32Host, name: &str) -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    if let Some(wi) = host.state.borrow().widgets.get(name) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(HWND(wi.hwnd as *mut _), &mut r);
        }
        return (r.right - r.left, r.bottom - r.top);
    }
    (120, 28)
}

fn layout_notebook(host: &Win32Host, hwnd: isize, tab_name: &str, rect: &Rect) {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::Controls::TCM_ADJUSTRECT;
    use windows::Win32::UI::Controls::TCM_GETCURSEL;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, ShowWindow, SW_HIDE, SW_SHOW};

    let tab_hwnd = match host.state.borrow().widgets.get(tab_name) {
        Some(wi) => wi.hwnd,
        None => return,
    };
    let sel = unsafe {
        SendMessageW(HWND(tab_hwnd as *mut _), TCM_GETCURSEL, WPARAM(0), LPARAM(0)).0 as usize
    };
    let mut inner = RECT {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.w,
        bottom: rect.y + rect.h,
    };
    unsafe {
        SendMessageW(
            HWND(tab_hwnd as *mut _),
            TCM_ADJUSTRECT,
            WPARAM(0),
            LPARAM(&mut inner as *mut _ as isize),
        );
    }
    let area = Rect {
        x: inner.left + 6,
        y: inner.top + 6,
        w: inner.right - inner.left - 12,
        h: inner.bottom - inner.top - 12,
    };
    let pages: Vec<(String, usize)> = {
        let st = host.state.borrow();
        st.tabs
            .iter()
            .filter(|(_, (_, nb))| nb == tab_name)
            .map(|(p, (i, _))| (p.clone(), *i))
            .collect()
    };
    for (page, idx) in pages {
        let show = idx == sel;
        let kids = children_clone(host, &page);
        for k in &kids {
            if let LayoutChild::Widget(wn) = k {
                if let Some(wi) = host.state.borrow().widgets.get(wn).cloned() {
                    unsafe {
                        ShowWindow(HWND(wi.hwnd as *mut _), if show { SW_SHOW } else { SW_HIDE });
                    }
                }
            }
        }
        if show {
            layout_container(host, hwnd, "vertical", &kids, &area);
        }
    }
    let _ = hwnd;
}

fn apply_align(align: &Option<String>, rect: &Rect, area: &Rect, vertical: bool) -> (i32, i32, i32, i32) {
    let Some(a) = align else {
        return (rect.x, rect.y, rect.w, rect.h);
    };
    let (mut x, mut y, mut w, mut h) = (rect.x, rect.y, rect.w, rect.h);
    match a.to_ascii_lowercase().as_str() {
        "left" if vertical => {
            w = (w / 2).max(60);
        }
        "right" if vertical => {
            w = (w / 2).max(60);
            x = area.x + area.w - w;
        }
        "center" if vertical => {
            w = (w * 2 / 3).max(60);
            x = area.x + (area.w - w) / 2;
        }
        "top" if !vertical => {
            h = (h / 2).max(24);
        }
        "bottom" if !vertical => {
            h = (h / 2).max(24);
            y = area.y + area.h - h;
        }
        _ => {}
    }
    (x, y, w, h)
}

fn place(host: &Win32Host, name: &str, x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOZORDER};
    let Some(wi) = host.state.borrow().widgets.get(name).cloned() else {
        return;
    };
    unsafe {
        let _ = SetWindowPos(HWND(wi.hwnd as *mut _), None, x, y, w, h, SWP_NOZORDER);
    }
}

pub fn window_data_by_hwnd<'a>(st: &'a super::GuiState, hwnd: isize) -> Option<&'a WindowData> {
    st.windows.values().find(|w| w.hwnd == hwnd)
}
