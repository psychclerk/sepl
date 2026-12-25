//! Component creation, layout geometry, events and editor operations.
//!
//! The layout engine is SEPL's own (rows, columns, grids, tab pages), as
//! in the earlier backends: it computes each component's rectangle and
//! writes Left/Top/Width/Height properties, which the kernel's forms read
//! at their next sync. Positions are relative to the parent component.

use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use sepl_vm::{PResult, Interpreter};
use sepl_vm::value::Value;

use crate::{err, with_state, Child, LayoutModel, TreeNode, Vars};

/// Preferred heights by control kind.
pub fn pref_h(kind: &str) -> i32 {
    match kind {
        "heading" => 30,
        "label" | "button" | "checkbox" | "textbox" | "codeeditor" | "dropdown"
        | "slider" | "spinner" | "progressbar" => 26,
        "textarea" => 90,
        "list" => 110,
        "listview" => 150,
        "tree" => 150,
        "markdownviewer" | "webview" => 150,
        "image" => 100,
        "separator" => 10,
        _ => 26,
    }
}

/// Default widths by control kind.
fn pref_w(kind: &str) -> i32 {
    match kind {
        "button" => 120,
        "checkbox" => 160,
        "textbox" | "codeeditor" => 200,
        "textarea" => 200,
        "heading" | "label" => 200,
        "dropdown" => 160,
        "list" => 200,
        "listview" => 260,
        "slider" => 200,
        "spinner" => 120,
        "progressbar" => 200,
        "tree" => 220,
        "markdownviewer" | "webview" => 260,
        "image" => 160,
        _ => 120,
    }
}

/// Kinds that stretch to fill leftover vertical space in a column.
fn stretchy(kind: &str) -> bool {
    matches!(kind, "textarea" | "list" | "listview" | "tree"
        | "markdownviewer" | "webview" | "image")
}

/// A SEPL control kind's RapidR component type.
fn rtype_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "button" => "RBUTTON",
        "checkbox" => "RCHECKBOX",
        "textbox" | "codeeditor" => "REDIT",
        "textarea" => "RMEMO",
        "heading" | "label" => "RLABEL",
        "dropdown" => "RCOMBOBOX",
        "list" => "RLISTBOX",
        "listview" => "RLISTVIEW",
        "slider" => "RTRACKBAR",
        "spinner" => "RUPDOWN",
        "progressbar" => "RPROGRESSBAR",
        "tree" => "RTREEVIEW",
        "markdownviewer" => "RMARKDOWNVIEW",
        "webview" => "RMEMO",
        "image" => "RIMAGE",
        "tab" => "RTABCONTROL",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// layout geometry
// ---------------------------------------------------------------------------

/// Re-run the geometry pass for one window (public: the resize path).
pub fn relayout_window_pub(key: &str) {
    with_state(|st| relayout_window(st, key));
}

pub fn relayout_window(st: &mut crate::HostState, key: &str) {
    let root = match st.windows.get(key) {
        Some(w) => w.root.clone(),
        None => return,
    };
    let (ww, wh) = {
        let w = st.get_prop(key, "width").map(|v| v.to_i64()).unwrap_or(900) as i32;
        let h = st.get_prop(key, "height").map(|v| v.to_i64()).unwrap_or(640) as i32;
        (w, h)
    };
    let has_menu = st.windows.get(key).map(|w| w.menu_component.is_some()).unwrap_or(false);
    let has_toolbar = st.windows.get(key).map(|w| w.toolbar.is_some()).unwrap_or(false);
    let status_container = st.statusbars.values().flatten().next()
        .and_then(|c| st.parent.get(c).cloned())
        .filter(|c| st.parent.get(c).map(|p| p == key).unwrap_or(false)
            || st.windows.contains_key(c.as_str()));
    let has_status = status_container.is_some();
    let top = if has_menu { 25 } else { 0 } + if has_toolbar { 35 } else { 0 };
    let bottom = wh - if has_status { 28 } else { 0 };
    let area = (0, top, ww, (bottom - top).max(10));

    // chrome
    let (menu_component, toolbar_component) = {
        match st.windows.get(key) {
            Some(w) => (w.menu_component.clone(), w.toolbar.clone()),
            None => (None, None),
        }
    };
    if let Some(mb) = &menu_component {
        st.set_prop(mb, "left", rapidr_value::v_int(0));
        st.set_prop(mb, "top", rapidr_value::v_int(0));
        st.set_prop(mb, "width", rapidr_value::v_int(ww as i64));
        st.set_prop(mb, "height", rapidr_value::v_int(25));
    }
    if let Some(tb) = &toolbar_component {
        st.set_prop(tb, "left", rapidr_value::v_int(0));
        st.set_prop(tb, "top", rapidr_value::v_int(if has_menu { 25 } else { 0 }));
        st.set_prop(tb, "width", rapidr_value::v_int(ww as i64));
        st.set_prop(tb, "height", rapidr_value::v_int(35));
    }
    // statusbar pinned to the bottom
    if let Some(container) = status_container {
        let sb_components: Vec<String> = st.statusbars.values().flatten().cloned()
            .filter(|c| st.parent.get(c).map(|p| p.as_str() == container).unwrap_or(false))
            .collect();
        st.set_prop(&container, "left", rapidr_value::v_int(0));
        st.set_prop(&container, "top", rapidr_value::v_int(bottom as i64));
        st.set_prop(&container, "width", rapidr_value::v_int(ww as i64));
        st.set_prop(&container, "height", rapidr_value::v_int(28));
        let fields = sb_components.len() as i64;
        let field_w = (ww as i64 / fields.max(1)).max(10);
        for (i, c) in sb_components.iter().enumerate() {
            st.set_prop(c, "left", rapidr_value::v_int(i as i64 * field_w));
            st.set_prop(c, "top", rapidr_value::v_int(0));
            st.set_prop(c, "width", rapidr_value::v_int(field_w));
            st.set_prop(c, "height", rapidr_value::v_int(28));
        }
    }

    layout_children(st, &root, area.0, area.1, area.2, area.3);
}

/// Lay out the children of a layout in the given area (absolute coords).
fn layout_children(st: &mut crate::HostState, lay_key: &str,
                   x: i32, y: i32, w: i32, h: i32) {
    let (kind, children, w_override, h_override) = {
        let lay = match st.layouts.get(lay_key) {
            Some(l) => l,
            None => return,
        };
        (lay.kind.clone(), lay.children.clone(), lay.width, lay.height)
    };
    let w = w_override.unwrap_or(w);
    let h = h_override.unwrap_or(h);
    let (px, py) = {
        let lay = st.layouts.get_mut(lay_key).unwrap();
        lay.x = x; lay.y = y; lay.w = w; lay.h = h;
        (x, y)
    };
    // the layout's own component takes the area (relative to ITS parent)
    set_component_rect(st, lay_key, x, y, w, h);
    let _ = (px, py);
    if children.is_empty() {
        return;
    }
    match kind.as_str() {
        "row" => {
            let mut fixed = 0;
            let mut flex = 0;
            for c in &children {
                match child_width(st, c) {
                    Some(cw) => fixed += cw,
                    None => flex += 1,
                }
            }
            let mut cx = x;
            let each = if flex > 0 { ((w - fixed).max(0) / flex.max(1)) } else { 0 };
            for c in &children {
                let cw = child_width(st, c).unwrap_or(each);
                place_child(st, c, cx, y, cw, h);
                cx += cw + 5;
            }
        }
        "grid" => {
            // two-column grid: label | control pairs
            let rows = (children.len() as i32 + 1) / 2;
            let row_h = (h / rows.max(1)).min(30).max(22);
            let colw = (w - 5) / 2;
            let mut col = 0;
            let mut row_top = y;
            for c in &children {
                let (cx, cw) = if col == 0 { (x, colw) } else { (x + colw + 5, colw) };
                place_child(st, c, cx, row_top, cw, row_h);
                if col == 1 {
                    row_top += row_h + 5;
                    col = 0;
                } else {
                    col = 1;
                }
            }
        }
        _ => {
            // col (and root)
            let mut heights: Vec<i32> = Vec::new();
            let mut stretch_idx: Vec<usize> = Vec::new();
            let mut total = 0;
            for (i, c) in children.iter().enumerate() {
                let ch = child_height(st, c);
                heights.push(ch);
                total += ch;
                if child_stretchy(st, c) {
                    stretch_idx.push(i);
                }
            }
            let mut extra = (h - total - 5 * (children.len() as i32 - 1)).max(0);
            if !stretch_idx.is_empty() {
                let share = extra / stretch_idx.len() as i32;
                for &i in &stretch_idx {
                    heights[i] += share;
                }
                extra -= share * stretch_idx.len() as i32;
                if extra > 0 {
                    heights[*stretch_idx.last().unwrap()] += extra;
                }
            }
            let mut cy = y;
            for (i, c) in children.iter().enumerate() {
                place_child(st, c, x, cy, w, heights[i]);
                cy += heights[i] + 5;
            }
        }
    }
}

/// Sets a component's rect; the position is relative to its parent
/// component's own absolute origin.
fn set_component_rect(st: &mut crate::HostState, key: &str,
                      x: i32, y: i32, w: i32, h: i32) {
    let (px, py) = parent_origin(st, key);
    if let Some(map) = st.props.get_mut(&key.to_ascii_lowercase()) {
        map.insert("left".into(), rapidr_value::v_int((x - px) as i64));
        map.insert("top".into(), rapidr_value::v_int((y - py) as i64));
        map.insert("width".into(), rapidr_value::v_int(w as i64));
        map.insert("height".into(), rapidr_value::v_int(h as i64));
    }
    let _ = rapidr_value::objects::set(&key.to_ascii_lowercase(), "left",
        &rapidr_value::v_int((x - px) as i64));
    let _ = rapidr_value::objects::set(&key.to_ascii_lowercase(), "top",
        &rapidr_value::v_int((y - py) as i64));
    let _ = rapidr_value::objects::set(&key.to_ascii_lowercase(), "width",
        &rapidr_value::v_int(w as i64));
    let _ = rapidr_value::objects::set(&key.to_ascii_lowercase(), "height",
        &rapidr_value::v_int(h as i64));
}

/// A component's absolute origin: its parent chain's stored offsets.
fn parent_origin(st: &crate::HostState, key: &str) -> (i32, i32) {
    // the parent's absolute position: windows are at (0,0) for layout
    // purposes (their content area), everything else reads its props
    let mut cur = st.parent.get(&key.to_ascii_lowercase()).cloned();
    let mut x = 0i32;
    let mut y = 0i32;
    let mut node = key.to_ascii_lowercase();
    while let Some(parent) = cur {
        if st.windows.contains_key(&parent) {
            break;
        }
        let pl = st.get_prop(&parent, "left").map(|v| v.to_i64()).unwrap_or(0) as i32;
        let pt = st.get_prop(&parent, "top").map(|v| v.to_i64()).unwrap_or(0) as i32;
        // the parent's own absolute origin was computed in its props as
        // relative to ITS parent; walk up adding them
        x += pl;
        y += pt;
        node = parent.clone();
        cur = st.parent.get(&node).cloned();
    }
    (x, y)
}

fn child_width(st: &crate::HostState, c: &Child) -> Option<i32> {
    match c {
        Child::Widget(_) => None,
        Child::Layout(k) | Child::TabPage(k) => st.layouts.get(k).and_then(|l| l.width),
    }
}

fn child_height(st: &crate::HostState, c: &Child) -> i32 {
    match c {
        Child::Widget(k) => match st.widgets.get(k).map(|s| s.as_str()) {
            Some(kind) => pref_h(kind),
            None => 26,
        },
        Child::Layout(k) | Child::TabPage(k) => match st.layouts.get(k) {
            Some(l) => l.height.unwrap_or(0),
            None => 0,
        },
    }
}

fn child_stretchy(st: &crate::HostState, c: &Child) -> bool {
    match c {
        Child::Widget(k) => match st.widgets.get(k).map(|s| s.as_str()) {
            Some(kind) => stretchy(kind),
            None => false,
        },
        Child::Layout(k) | Child::TabPage(k) => match st.layouts.get(k) {
            Some(l) => l.height.is_none(),
            None => false,
        },
    }
}

fn place_child(st: &mut crate::HostState, c: &Child, x: i32, y: i32, w: i32, h: i32) {
    match c {
        Child::Widget(k) => {
            set_component_rect(st, k, x, y, w, h);
        }
        Child::Layout(k) => {
            layout_children(st, k, x, y, w, h);
        }
        Child::TabPage(k) => {
            // the page panel sits in the tab control's client area
            set_component_rect(st, k, x + 4, y + 28, w - 8, (h - 32).max(10));
            let children = st.layouts.get(k).map(|l| l.children.clone())
                .unwrap_or_default();
            for ch in &children {
                place_child(st, ch, x + 4, y + 28, w - 8, (h - 32).max(10));
            }
        }
    }
}

fn relayout_if_shown(win: &str) {
    let shown = with_state(|st| st.windows.get(win).map(|w| w.shown))
        .flatten().unwrap_or(false);
    if shown {
        relayout_window_pub(win);
        rapidr_ui_app::windows::invalidate();
    }
}

// ---------------------------------------------------------------------------
// layout / control creation
// ---------------------------------------------------------------------------

pub fn create_layout(kind: &str, name: &str,
                     parent: &Option<String>, line: usize) -> PResult<Value> {
    let window = parent.clone().unwrap_or_else(|| {
        with_state(|st| st.current_window.clone()).unwrap_or_default()
    });
    let wkey = window.to_ascii_lowercase();
    let key = name.to_ascii_lowercase();
    let window = with_state(|st| {
        if st.windows.contains_key(&wkey) {
            wkey.clone()
        } else if let Some(l) = st.layouts.get(&wkey) {
            l.window.clone()
        } else {
            String::new()
        }
    }).unwrap_or_default();
    if window.is_empty() {
        return Err(err(format!("No window or layout named '{}'", window), line));
    }
    let is_tab = kind == "tab";
    with_state(|st| {
        let (w, h) = if is_tab { (400, 200) } else { (100, 100) };
        let mut props: Vec<(&str, rapidr_value::Value)> = vec![
            ("left", rapidr_value::v_int(0)),
            ("top", rapidr_value::v_int(0)),
            ("width", rapidr_value::v_int(w as i64)),
            ("height", rapidr_value::v_int(h as i64)),
        ];
        if is_tab {
            props.push(("visible", rapidr_value::v_bool(true)));
        }
        st.create_component(&key, if is_tab { "RTABCONTROL" } else { "RPANEL" },
                            &window, props);
        st.layouts.insert(key.clone(), LayoutModel {
            kind: kind.to_string(),
            window: window.clone(),
            children: Vec::new(),
            width: None,
            height: if is_tab { Some(200) } else { None },
            x: 0, y: 0, w: 0, h: 0,
        });
        // attach to the window's root layout (or the parent layout's)
        let target = if st.windows.contains_key(&wkey) {
            st.windows.get(&wkey).unwrap().root.clone()
        } else {
            wkey.clone()
        };
        if let Some(l) = st.layouts.get_mut(&target) {
            l.children.push(Child::Layout(key.clone()));
        }
        if is_tab {
            st.tab_pages.entry(key.clone()).or_default();
        }
    });
    relayout_if_shown(&window);
    Ok(Value::Nothing)
}

pub fn add_control(interp: &Interpreter, kind: &str,
                   name: &Option<String>, target: &str, text: &Option<Expr>,
                   align: &Option<String>, env: &mut Vars, line: usize) -> PResult<Value> {
    let tkey = target.to_ascii_lowercase();
    let label = match text {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => String::new(),
    };
    let name_val = name.clone().unwrap_or_default();
    let mut key = name_val.to_ascii_lowercase();
    if key.is_empty() {
        // an unnamed control still needs a component id
        key = format!("__anon{}", with_state(|st| {
            st.next_id += 1;
            st.next_id
        }).unwrap_or(0));
    }
    let _ = align;

    match kind {
        "separator" => return Ok(Value::Nothing),
        "statusbar" => {
            let window = {
                with_state(|st| {
                    if st.windows.contains_key(&tkey) { tkey.clone() }
                    else { st.current_window.clone() }
                }).unwrap_or_default()
            };
            let r = add_statusbar(&name_val, &window, 1, line);
            relayout_if_shown(&window);
            return r;
        }
        "toolbar" => {
            let win = with_state(|st| st.current_window.clone()).unwrap_or_default();
            let r = create_toolbar(&name_val, &tkey, line);
            relayout_if_shown(&win);
            return r;
        }
        "menu" => {
            let win = with_state(|st| st.current_window.clone()).unwrap_or_default();
            with_state(|st| {
                let id = { st.next_id += 1; st.next_id };
                st.menus.push(crate::MenuTop {
                    name: name_val.clone(),
                    window: win.clone(),
                    label: if label.is_empty() { name_val.clone() } else { label },
                    id,
                    items: Vec::new(),
                });
            });
            let r = crate::props::rebuild_menu_bar(&win, line);
            relayout_if_shown(&win);
            return r;
        }
        "submenu" => {
            let text = if label.is_empty() { name_val.clone() } else { label };
            let win = with_state(|st| {
                let has_menu = !st.menus.is_empty();
                if !has_menu {
                    return None;
                }
                let id = { st.next_id += 1; st.next_id };
                let last = st.menus.last_mut().unwrap();
                last.items.push(crate::MenuEntry::Submenu {
                    name: name_val.clone(), label: text, id, items: Vec::new(),
                });
                Some(last.window.clone())
            }).flatten();
            match win {
                Some(w) => return crate::props::rebuild_menu_bar(&w, line),
                None => return Err(err("No menu to add the submenu to", line)),
            }
        }
        _ => {}
    }

    {
        let ok = with_state(|st| {
            st.layouts.contains_key(&tkey) || st.widgets.contains_key(&tkey)
                || st.windows.contains_key(&tkey)
        }).unwrap_or(false);
        if !ok {
            return Err(err(format!("No window or layout named '{}'", target), line));
        }
    }

    // tab page in an existing notebook?
    if kind == "tab" {
        let is_notebook = with_state(|st| {
            st.comp_type_of(&tkey) == Some("RTABCONTROL")
        }).unwrap_or(false);
        if is_notebook {
            with_state(|st| {
                st.create_component(&key, "RPANEL", &tkey,
                    vec![("caption", rapidr_value::v_str(&label)),
                         ("left", rapidr_value::v_int(0)),
                         ("top", rapidr_value::v_int(28)),
                         ("width", rapidr_value::v_int(380)),
                         ("height", rapidr_value::v_int(160)),
                         ("visible", rapidr_value::v_bool(false))]);
                st.tab_pages.entry(tkey.clone()).or_default().push(key.clone());
                st.layouts.insert(key.clone(), LayoutModel {
                    kind: "tabpage".into(),
                    window: st.current_window.clone(),
                    children: Vec::new(),
                    width: None,
                    height: None,
                    x: 0, y: 0, w: 0, h: 0,
                });
                // the tab model gets the caption; the first page shows
                let count = st.tab_pages.get(&tkey).map(|p| p.len()).unwrap_or(1);
                rapidr_value::objects::with_tabcontrol_mut(&tkey, |t| {
                    t.call("addtabs", &[rapidr_value::v_str(&label)]);
                });
                if count == 1 {
                    st.set_prop(&key, "visible", rapidr_value::v_bool(true));
                    rapidr_value::objects::set(&tkey, "tabindex",
                        &rapidr_value::v_int(0));
                }
            });
            let win = with_state(|st| st.current_window.clone()).unwrap_or_default();
            relayout_if_shown(&win);
            return Ok(Value::Nothing);
        }
    }

    // trees (model first)
    if kind == "tree" {
        with_state(|st| { st.trees.entry(key.clone()).or_default(); });
    }

    // tree branches and leaves, list columns and rows (model-only)
    match kind {
        "treebranch" | "treeleaf" => {
            let tree_key = with_state(|st| {
                if st.trees.contains_key(&tkey) {
                    return Some(tkey.clone());
                }
                if st.trees.len() == 1 {
                    return st.trees.keys().next().cloned();
                }
                None
            }).flatten();
            let tree_key = match tree_key {
                Some(k) => k,
                None => return Err(err(format!("No tree named '{}'", target), line)),
            };
            with_state(|st| {
                let path = st.current_branch.get(&tkey).cloned()
                    .or_else(|| st.current_branch.get(&tree_key).cloned());
                let tree = st.trees.entry(tree_key.clone()).or_default();
                let node = TreeNode { label: label.clone(), children: Vec::new() };
                match path {
                    Some(p) if !p.is_empty() => {
                        if let Some(n) = node_at_mut(tree, &p) {
                            n.children.push(node);
                        }
                    }
                    _ => tree.push(node),
                }
                if kind == "treebranch" {
                    let tlen = tree.len().max(1);
                    st.current_branch.insert(key.clone(), vec![tlen - 1]);
                    st.widgets.insert(key.clone(), "treebranch".to_string());
                }
            });
            return rebuild_tree(&tree_key);
        }
        "listcolumn" => {
            with_state(|st| {
                st.list_columns.entry(tkey.clone()).or_default().push(label.clone());
                rebuild_list_view(st, &tkey);
            });
            return Ok(Value::Nothing);
        }
        "listrow" => {
            with_state(|st| {
                let vals = split_row_values(&label);
                st.list_rows.entry(tkey.clone()).or_default().push(vals);
                rebuild_list_view(st, &tkey);
            });
            return Ok(Value::Nothing);
        }
        _ => {}
    }

    let win = with_state(|st| {
        if st.windows.contains_key(&tkey) {
            tkey.clone()
        } else {
            st.layouts.get(&tkey).map(|l| l.window.clone())
                .unwrap_or_else(|| st.current_window.clone())
        }
    }).unwrap_or_default();

    let rtype = rtype_of(kind)
        .ok_or_else(|| err(format!("Unknown control kind '{}'", kind), line))?;
    let lbl = if label.is_empty() { name_val.clone() } else { label };
    let w0 = pref_w(kind) as i64;
    let h0 = pref_h(kind) as i64;

    with_state(|st| {
        let mut props: Vec<(&str, rapidr_value::Value)> = vec![
            ("left", rapidr_value::v_int(0)),
            ("top", rapidr_value::v_int(0)),
            ("width", rapidr_value::v_int(w0)),
            ("height", rapidr_value::v_int(h0)),
        ];
        match kind {
            "button" | "checkbox" | "heading" | "label" => {
                props.push(("caption", rapidr_value::v_str(&lbl)));
            }
            _ => {}
        }
        st.create_component(&key, rtype, &win, props);
        st.widgets.insert(key.clone(), kind.to_string());

        // per-kind model defaults
        match kind {
            "dropdown" => {
                rapidr_value::objects::with_list_mut(&key, |l| l.clear());
            }
            "slider" => {
                rapidr_value::objects::set(&key, "min", &rapidr_value::v_int(0));
                rapidr_value::objects::set(&key, "max", &rapidr_value::v_int(100));
            }
            "spinner" => {
                rapidr_value::objects::set(&key, "min", &rapidr_value::v_int(0));
                rapidr_value::objects::set(&key, "max", &rapidr_value::v_int(100));
            }
            "progressbar" => {
                rapidr_value::objects::set(&key, "min", &rapidr_value::v_int(0));
                rapidr_value::objects::set(&key, "max", &rapidr_value::v_int(100));
            }
            "listview" => {
                rapidr_value::objects::with_listview_mut(&key, |lv| {
                    lv.call("clear", &[]);
                });
            }
            _ => {}
        }

        // attach to the target layout
        let attach_target = if st.windows.contains_key(&tkey) {
            st.windows.get(&tkey).unwrap().root.clone()
        } else if st.layouts.contains_key(&tkey) {
            tkey.clone()
        } else {
            st.windows.get(&win).map(|w| w.root.clone()).unwrap_or_default()
        };
        if let Some(l) = st.layouts.get_mut(&attach_target) {
            l.children.push(Child::Widget(key.clone()));
        }
    });
    relayout_if_shown(&win);
    Ok(Value::Nothing)
}

pub fn add_statusbar(name: &str, window: &str, fields: usize,
                     line: usize) -> PResult<Value> {
    let wkey = window.to_ascii_lowercase();
    let fields = fields.max(1);
    let mut comps = Vec::new();
    with_state(|st| {
        if !st.windows.contains_key(&wkey) {
            return Err(err(format!("No window named '{}'", window), line));
        }
        let sb_id = format!("__status__{}", name.to_ascii_lowercase());
        st.create_component(&sb_id, "RPANEL", &wkey,
            vec![("left", rapidr_value::v_int(0)),
                 ("top", rapidr_value::v_int(0)),
                 ("width", rapidr_value::v_int(800)),
                 ("height", rapidr_value::v_int(28))]);
        for i in 0..fields {
            let fid = format!("{}#{}", sb_id, i);
            st.create_component(&fid, "RLABEL", &sb_id,
                vec![("left", rapidr_value::v_int(i as i64 * 100)),
                     ("top", rapidr_value::v_int(0)),
                     ("width", rapidr_value::v_int(100)),
                     ("height", rapidr_value::v_int(28)),
                     ("caption", rapidr_value::v_str(""))]);
            comps.push(fid);
        }
        st.statusbars.insert(name.to_ascii_lowercase(), comps);
        Ok(Value::Nothing)
    }).unwrap_or_else(|| Err(err(format!("No window named '{}'", window), line)))
}

pub fn create_toolbar(name: &str, win: &str, line: usize) -> PResult<Value> {
    let wkey = win.to_ascii_lowercase();
    with_state(|st| {
        if !st.windows.contains_key(&wkey) {
            return Err(err(format!("No window named '{}'", win), line));
        }
        let tb_id = format!("__toolbar__{}", name.to_ascii_lowercase());
        st.create_component(&tb_id, "RPANEL", &wkey,
            vec![("left", rapidr_value::v_int(0)),
                 ("top", rapidr_value::v_int(0)),
                 ("width", rapidr_value::v_int(800)),
                 ("height", rapidr_value::v_int(35))]);
        if let Some(wst) = st.windows.get_mut(&wkey) {
            wst.toolbar = Some(tb_id.clone());
        }
        st.widgets.insert(name.to_ascii_lowercase(), "toolbar".to_string());
        Ok(Value::Nothing)
    }).unwrap_or_else(|| Err(err(format!("No window named '{}'", win), line)))
}

pub fn add_tool(interp: &Interpreter, toolbar: &str, name: &str,
                label: &Option<Expr>, body: &[Stmt], env: &mut Vars,
                line: usize) -> PResult<Value> {
    let tkey = toolbar.to_ascii_lowercase();
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.to_string(),
    };
    let tb_id = with_state(|st| {
        // the toolbar's component id, from the window that owns it
        for (_wname, wst) in st.windows.iter() {
            if let Some(tb) = &wst.toolbar {
                if tb.ends_with(&tkey) {
                    return Some(tb.clone());
                }
            }
        }
        st.comp_type.keys()
            .find(|k| k.starts_with("__toolbar__") && k.ends_with(&tkey))
            .cloned()
    }).unwrap_or(None);
    let tb_id = match tb_id {
        Some(t) => t,
        None => return Err(err(format!("No toolbar named '{}'", toolbar), line)),
    };
    let btn_id = format!("__tool_{}", name.to_ascii_lowercase());
    with_state(|st| {
        st.create_component(&btn_id, "RBUTTON", &tb_id,
            vec![("caption", rapidr_value::v_str(&text)),
                 ("left", rapidr_value::v_int(0)),
                 ("top", rapidr_value::v_int(0)),
                 ("width", rapidr_value::v_int(90)),
                 ("height", rapidr_value::v_int(28))]);
        st.handlers.insert(
            (name.to_ascii_lowercase(), "clicked".into()),
            (sepl_vm::interpreter_id(interp), Rc::new(body.to_vec())));
    });
    Ok(Value::Nothing)
}

pub fn bind_event(interp: &Interpreter, widget: &str, event: &str,
                  body: &[Stmt]) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let ev = event.to_ascii_lowercase();
    with_state(|st| {
        st.handlers.insert(
            (key.clone(), ev.clone()),
            (sepl_vm::interpreter_id(interp), Rc::new(body.to_vec())));
    });
    Ok(Value::Nothing)
}

pub fn editor_edit_op(widget: &str, op: &str, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let kind = with_state(|st| st.widgets.get(&key).cloned()).unwrap_or(None);
    match kind.as_deref() {
        Some("textbox") | Some("codeeditor") | Some("textarea") => {}
        _ => return Err(err(format!("'{}' is not a text control", widget), line)),
    }
    // (the model's text)
    let text = rapidr_value::objects::get(&key, "text")
        .map(|v| v.to_string_val()).unwrap_or_default();
    match op {
        "select all" => {
            rapidr_value::objects::set(&key, "selstart", &rapidr_value::v_int(0));
            rapidr_value::objects::set(&key, "sellength",
                &rapidr_value::v_int(text.chars().count() as i64));
        }
        "copy" => {
            let sel = selected_range(&key, &text);
            let s: String = text.chars().skip(sel.0).take(sel.1 - sel.0).collect();
            crate::dialogs::set_clipboard(&s);
        }
        "cut" => {
            let sel = selected_range(&key, &text);
            let s: String = text.chars().skip(sel.0).take(sel.1 - sel.0).collect();
            crate::dialogs::set_clipboard(&s);
            let mut out = String::new();
            out.push_str(&text.chars().take(sel.0).collect::<String>());
            out.push_str(&text.chars().skip(sel.1).collect::<String>());
            rapidr_value::objects::set(&key, "text", &rapidr_value::v_str(&out));
        }
        "paste" => {
            if let Some(s) = crate::dialogs::get_clipboard() {
                let sel = selected_range(&key, &text);
                let mut out = String::new();
                out.push_str(&text.chars().take(sel.0).collect::<String>());
                out.push_str(&s);
                out.push_str(&text.chars().skip(sel.1).collect::<String>());
                rapidr_value::objects::set(&key, "text", &rapidr_value::v_str(&out));
            }
        }
        "undo" | "redo" => {}
        _ => {}
    }
    Ok(Value::Nothing)
}

fn selected_range(key: &str, text: &str) -> (usize, usize) {
    let start = rapidr_value::objects::get(key, "selstart")
        .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
    let len = rapidr_value::objects::get(key, "sellength")
        .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
    let chars = text.chars().count();
    let start = start.min(chars);
    (start, (start + len).min(chars))
}

/// Select a character range (1-based, inclusive) in a text control and
/// make it visible — the find highlight.
pub fn select_range(widget: &str, start: i64, end: i64, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let kind = with_state(|st| st.widgets.get(&key).cloned()).unwrap_or(None);
    match kind.as_deref() {
        Some("textbox") | Some("codeeditor") | Some("textarea") => {}
        _ => return Err(err(format!("'{}' is not a text control", widget), line)),
    }
    let text = rapidr_value::objects::get(&key, "text")
        .map(|v| v.to_string_val()).unwrap_or_default();
    let len = text.chars().count() as i64;
    let (lo, hi) = if start <= end { (start, end) } else { (end, start) };
    let lo = (lo - 1).clamp(0, len);
    let hi = hi.clamp(lo, len);
    rapidr_value::objects::set(&key, "selstart", &rapidr_value::v_int(lo));
    rapidr_value::objects::set(&key, "sellength", &rapidr_value::v_int(hi - lo));
    Ok(Value::Nothing)
}

pub fn go_to_line(widget: &str, n: i64, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let kind = with_state(|st| st.widgets.get(&key).cloned()).unwrap_or(None);
    match kind.as_deref() {
        Some("textbox") | Some("codeeditor") | Some("textarea") => {}
        _ => return Err(err(format!("'{}' is not a text control", widget), line)),
    }
    let text = rapidr_value::objects::get(&key, "text")
        .map(|v| v.to_string_val()).unwrap_or_default();
    let target = (n.max(1) - 1) as usize;
    let mut pos = 0i64;
    for (i, l) in text.split('\n').enumerate() {
        if i == target {
            break;
        }
        pos += l.chars().count() as i64 + 1;
    }
    rapidr_value::objects::set(&key, "selstart", &rapidr_value::v_int(pos));
    rapidr_value::objects::set(&key, "sellength", &rapidr_value::v_int(0));
    Ok(Value::Nothing)
}

// ---------------------------------------------------------------------------
// trees and list views (model + rebuild)
// ---------------------------------------------------------------------------

pub fn rebuild_tree(tree_key: &str) -> PResult<Value> {
    let snapshot = with_state(|st| st.trees.get(tree_key).cloned()).unwrap_or(None);
    if let Some(nodes) = snapshot {
        let text = tree_to_text(&nodes);
        rapidr_value::objects::with_tree(tree_key, |t| {
            t.nodes.clear();
            t.item_index = -1;
            t.load_text(&text);
        });
    }
    Ok(Value::Nothing)
}

fn tree_to_text(nodes: &[TreeNode]) -> String {
    let mut out = String::new();
    fn walk(nodes: &[TreeNode], depth: usize, out: &mut String) {
        for n in nodes {
            for _ in 0..depth {
                out.push('\t');
            }
            out.push_str(&n.label);
            out.push('\n');
            walk(&n.children, depth + 1, out);
        }
    }
    walk(nodes, 0, &mut out);
    out
}

pub fn rebuild_list_view(st: &mut crate::HostState, key: &str) {
    let cols = st.list_columns.get(key).cloned().unwrap_or_default();
    let rows = st.list_rows.get(key).cloned().unwrap_or_default();
    let mut count = 0usize;
    rapidr_value::objects::with_listview_mut(key, |lv| {
        lv.call("clearcolumns", &[]);
        for c in &cols {
            lv.call("addcolumns", &[rapidr_value::v_str(c)]);
        }
        lv.call("clear", &[]);
        for r in &rows {
            let mut cells = r.clone();
            while !cols.is_empty() && cells.len() < cols.len() {
                cells.push(String::new());
            }
            let _ = lv.call("additems", &[rapidr_value::v_str(&cells[0])]);
            let idx = count as i64;
            count += 1;
            for cell in cells.iter().skip(1) {
                lv.call("addsubitem", &[rapidr_value::v_int(idx),
                                        rapidr_value::v_str(cell)]);
            }
        }
    });
}

fn node_at_mut<'a>(nodes: &'a mut Vec<TreeNode>, path: &[usize]) -> Option<&'a mut TreeNode> {
    let mut cur = nodes.get_mut(*path.first()?)?;
    for idx in &path[1..] {
        cur = cur.children.get_mut(*idx)?;
    }
    Some(cur)
}

pub fn split_row_values(s: &str) -> Vec<String> {
    let t = s.trim();
    if t.starts_with('[') && t.ends_with(']') {
        t[1..t.len() - 1].split(',').map(|p| p.trim().trim_matches('"').to_string()).collect()
    } else {
        s.split('\t').map(|p| p.to_string()).collect()
    }
}
