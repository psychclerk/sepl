//! Widget creation, events and editor operations for the FLTK backend.

use std::rc::Rc;

use fltk::prelude::*;

use sepl_ast::{Expr, Stmt};
use sepl_vm::{PResult, Interpreter};
use sepl_vm::value::Value;

use crate::{err, Layout, SeplEvent, TreeNode, Vars, Widget, FltkHost};

pub fn add_control(host: &FltkHost, interp: &Interpreter, kind: &str,
                   name: &Option<String>, target: &str, text: &Option<Expr>,
                   align: &Option<String>, env: &mut Vars, line: usize) -> PResult<Value> {
    let tkey = target.to_ascii_lowercase();
    let label = match text {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => String::new(),
    };
    let name_val = name.clone().unwrap_or_default();
    let key = name_val.to_ascii_lowercase();
    let _ = align;

    match kind {
        "separator" => {
            let mut st = host.state.borrow_mut();
            for (_, w) in st.widgets.iter_mut() {
                if let Widget::ToolbarHolder(g) = w {
                    let mut b = fltk::frame::Frame::new(0, 0, 10, 24, "");
                    b.set_frame(fltk::enums::FrameType::BorderBox);
                    g.add(&b);
                }
            }
            return Ok(Value::Nothing);
        }
        "statusbar" => {
            let window = {
                let st = host.state.borrow();
                if st.windows.contains_key(&tkey) { tkey.clone() }
                else { st.current_window.clone() }
            };
            return add_statusbar(host, name_val, &window, 1, line);
        }
        "toolbar" => return create_toolbar(host, name_val, &tkey, line),
        "menu" => {
            let win = host.state.borrow().current_window.clone();
            {
                let mut st = host.state.borrow_mut();
                let id = { st.next_id += 1; st.next_id };
                st.menus.push(crate::MenuTop {
                    name: name_val.clone(),
                    window: win.clone(),
                    label: if label.is_empty() { name_val.clone() } else { label },
                    id,
                    items: Vec::new(),
                });
            }
            return crate::props::rebuild_menu_bar(host, &win, line);
        }
        "submenu" => {
            let text = if label.is_empty() { name_val.clone() } else { label };
            let win = {
                let mut st = host.state.borrow_mut();
                let id = { st.next_id += 1; st.next_id };
                let last = st.menus.last_mut()
                    .ok_or_else(|| err("No menu to add the submenu to", line))?;
                last.items.push(crate::MenuEntry::Submenu {
                    label: text, id, items: Vec::new(),
                });
                last.window.clone()
            };
            return crate::props::rebuild_menu_bar(host, &win, line);
        }
        _ => {}
    }

    {
        let st = host.state.borrow();
        if !st.layouts.contains_key(&tkey) && !st.widgets.contains_key(&tkey)
            && !st.windows.contains_key(&tkey)
        {
            return Err(err(format!("No window or layout named '{}'", target), line));
        }
    }

    let target_is_window = host.state.borrow().windows.contains_key(&tkey);

    match kind {
        "tab" => {
            let mut st = host.state.borrow_mut();
            if st.tab_pages.contains_key(&tkey)
                || matches!(st.layouts.get(&tkey), Some(Layout::Tabs(_)))
            {
                // a page in an existing notebook
                let (x, y, wd, ht) = match st.layouts.get(&tkey) {
                    Some(Layout::Tabs(t)) => (t.x(), t.y(), t.w(), t.h()),
                    _ => (10, 40, 800, 400),
                };
                let grp = fltk::group::Group::new(x, y, wd, ht, label.as_str());
                grp.end();
                if let Some(Layout::Tabs(t)) = st.layouts.get_mut(&tkey) {
                    let mut t = t.clone();
                    t.add(&grp);
                    if let Some(Layout::Tabs(t2)) = st.layouts.get_mut(&tkey) {
                        *t2 = t;
                    }
                }
                st.tab_pages.entry(tkey.clone()).or_default().push(key.clone());
                st.layouts.insert(key.clone(), Layout::Group(grp));
                return Ok(Value::Nothing);
            }
            // a new notebook
            let (x, y, wd, ht) = match st.windows.get(&tkey) {
                Some(w) => (10, w.cursor_y, w.win.w() - 20, 300),
                None => (10, 40, 800, 300),
            };
            let t = fltk::group::Tabs::new(x, y, wd, ht, "");
            t.end();
            if target_is_window {
                if let Some(w) = st.windows.get_mut(&tkey) {
                    w.win.add(&t);
                    w.cursor_y += ht + 10;
                }
            }
            st.tab_pages.insert(key.clone(), vec![]);
            st.layouts.insert(key.clone(), Layout::Tabs(t));
            st.widgets.insert(key.clone(), Widget::BranchHolder);
            return Ok(Value::Nothing);
        }
        "treebranch" => {
            let tree_key = resolve_tree_key(&host.state.borrow(), &tkey, line)?;
            let path = {
                let st = host.state.borrow();
                st.current_branch.get(&tkey).cloned()
                    .or_else(|| st.current_branch.get(&tree_key).cloned())
            };
            {
                let mut st = host.state.borrow_mut();
                let tree = st.trees.entry(tree_key.clone()).or_default();
                match path {
                    Some(p) if !p.is_empty() => {
                        if let Some(n) = node_at_mut(tree, &p) {
                            n.children.push(TreeNode { label, children: Vec::new() });
                        }
                    }
                    _ => tree.push(TreeNode { label, children: Vec::new() }),
                }
                let tlen = tree.len().max(1);
                st.current_branch.insert(key.clone(), vec![tlen - 1]);
                st.widgets.insert(key.clone(), Widget::BranchHolder);
            }
            return rebuild_tree(host, &tree_key);
        }
        "treeleaf" => {
            let tree_key = resolve_tree_key(&host.state.borrow(), &tkey, line)?;
            let path = {
                let st = host.state.borrow();
                st.current_branch.get(&tkey).cloned()
                    .or_else(|| st.current_branch.get(&tree_key).cloned())
            };
            {
                let mut st = host.state.borrow_mut();
                let tree = st.trees.entry(tree_key.clone()).or_default();
                let leaf = TreeNode { label, children: Vec::new() };
                match path {
                    Some(p) if !p.is_empty() => {
                        if let Some(n) = node_at_mut(tree, &p) {
                            n.children.push(leaf);
                        }
                    }
                    _ => tree.push(leaf),
                }
            }
            return rebuild_tree(host, &tree_key);
        }
        "listcolumn" => {
            let mut st = host.state.borrow_mut();
            st.list_columns.entry(tkey.clone()).or_default().push(label);
            rebuild_list_view(&mut st, &tkey);
            return Ok(Value::Nothing);
        }
        "listrow" => {
            let mut st = host.state.borrow_mut();
            let vals = split_row_values(&label);
            st.list_rows.entry(tkey.clone()).or_default().push(vals);
            rebuild_list_view(&mut st, &tkey);
            return Ok(Value::Nothing);
        }
        _ => {}
    }

    let (x, y, wd, ht) = if target_is_window {
        let st = host.state.borrow();
        let wst = &st.windows[&tkey];
        (10, wst.cursor_y, (wst.win.w() - 20).max(60), 25)
    } else {
        (0, 0, 200, 25)
    };

    let mut widget = match kind {
        "button" => {
            let lbl = if label.is_empty() { name_val.clone() } else { label };
            Widget::Button(fltk::button::Button::new(x, y, wd.max(90), ht, lbl.as_str()))
        }
        "checkbox" => {
            let lbl = if label.is_empty() { name_val.clone() } else { label };
            Widget::Check(fltk::button::CheckButton::new(x, y, wd.max(120), ht, lbl.as_str()))
        }
        "textbox" | "codeeditor" => {
            Widget::Input(fltk::input::Input::new(x, y, wd.max(140), ht, ""))
        }
        "textarea" => Widget::Multiline(
            fltk::input::MultilineInput::new(x, y, wd.max(140), ht.max(80), "")),
        "heading" => {
            let mut f = fltk::frame::Frame::new(x, y, wd.max(120), ht, label.as_str());
            f.set_label_size(18);
            Widget::Label(f)
        }
        "label" => Widget::Label(fltk::frame::Frame::new(x, y, wd.max(120), ht, label.as_str())),
        "dropdown" => Widget::Choice(fltk::menu::Choice::new(x, y, wd.max(120), ht, "")),
        "list" => Widget::List(
            fltk::browser::Browser::new(x, y, wd.max(140), ht.max(80), "")),
        "listview" => {
            let mut b = fltk::browser::Browser::new(x, y, wd.max(200), ht.max(120), "");
            b.set_column_widths(&[120, 120, -1]);
            Widget::ListView(b)
        }
        "slider" => {
            let mut s = fltk::valuator::HorValueSlider::new(x, y, wd.max(140), ht, "");
            s.set_minimum(0.0);
            s.set_maximum(100.0);
            s.set_step(1.0, 1);
            Widget::Slider(s)
        }
        "spinner" => {
            let mut s = fltk::misc::Spinner::new(x, y, wd.max(100), ht, "");
            s.set_minimum(0.0);
            s.set_maximum(10.0);
            s.set_step(1.0);
            s.set_value(0.0);
            Widget::Spinner(s)
        }
        "progressbar" => Widget::Progress(
            fltk::misc::Progress::new(x, y, wd.max(140), ht, "")),
        "tree" => Widget::Tree(
            fltk::tree::Tree::new(x, y, wd.max(160), ht.max(120), "")),
        "markdownviewer" | "webview" => Widget::Help(
            fltk::misc::HelpView::new(x, y, wd.max(200), ht.max(120), "")),
        "image" => Widget::Image(fltk::frame::Frame::new(x, y, wd.max(120), ht.max(90), "")),
        _ => return Err(err(format!("Unknown control kind '{}'", kind), line)),
    };

    if kind == "tree" {
        host.state.borrow_mut().trees.entry(key.clone()).or_default();
    }

    // attach to the window or layout, then register
    if target_is_window {
        let mut st = host.state.borrow_mut();
        let wst = st.windows.get_mut(&tkey).unwrap();
        attach_to_window(wst, &mut widget);
        wst.cursor_y += 32;
        st.widgets.insert(key, widget);
        return Ok(Value::Nothing);
    }
    if host.state.borrow().layouts.contains_key(&tkey) {
        let mut st = host.state.borrow_mut();
        if let Some(lay) = st.layouts.get_mut(&tkey) {
            match lay {
                Layout::Pack(p) => attach_to_pack(p, &mut widget),
                Layout::Group(g) => attach_to_group(g, &mut widget),
                Layout::Tabs(_) => {}
            }
        }
        st.widgets.insert(key, widget);
        return Ok(Value::Nothing);
    }
    Err(err(format!("No window or layout named '{}'", target), line))
}

fn attach_to_window(wst: &mut crate::WindowState, w: &mut Widget) {
    match w {
        Widget::Button(w) => wst.win.add(w),
        Widget::Check(w) => wst.win.add(w),
        Widget::Input(w) => wst.win.add(w),
        Widget::Multiline(w) => wst.win.add(w),
        Widget::Label(w) => wst.win.add(w),
        Widget::Choice(w) => wst.win.add(w),
        Widget::List(w) => wst.win.add(w),
        Widget::ListView(w) => wst.win.add(w),
        Widget::Slider(w) => wst.win.add(w),
        Widget::Spinner(w) => wst.win.add(w),
        Widget::Progress(w) => wst.win.add(w),
        Widget::Tree(w) => wst.win.add(w),
        Widget::Help(w) => wst.win.add(w),
        Widget::Image(w) => wst.win.add(w),
        _ => {}
    }
}

fn attach_to_pack(p: &mut fltk::group::Pack, w: &mut Widget) {
    match w {
        Widget::Button(w) => p.add(w),
        Widget::Check(w) => p.add(w),
        Widget::Input(w) => p.add(w),
        Widget::Multiline(w) => p.add(w),
        Widget::Label(w) => p.add(w),
        Widget::Choice(w) => p.add(w),
        Widget::List(w) => p.add(w),
        Widget::ListView(w) => p.add(w),
        Widget::Slider(w) => p.add(w),
        Widget::Spinner(w) => p.add(w),
        Widget::Progress(w) => p.add(w),
        Widget::Tree(w) => p.add(w),
        Widget::Help(w) => p.add(w),
        Widget::Image(w) => p.add(w),
        _ => {}
    }
}

fn attach_to_group(g: &mut fltk::group::Group, w: &mut Widget) {
    match w {
        Widget::Button(w) => g.add(w),
        Widget::Check(w) => g.add(w),
        Widget::Input(w) => g.add(w),
        Widget::Multiline(w) => g.add(w),
        Widget::Label(w) => g.add(w),
        Widget::Choice(w) => g.add(w),
        Widget::List(w) => g.add(w),
        Widget::ListView(w) => g.add(w),
        Widget::Slider(w) => g.add(w),
        Widget::Spinner(w) => g.add(w),
        Widget::Progress(w) => g.add(w),
        Widget::Tree(w) => g.add(w),
        Widget::Help(w) => g.add(w),
        Widget::Image(w) => g.add(w),
        _ => {}
    }
}

pub fn add_statusbar(host: &FltkHost, name: String, window: &str, fields: usize,
                     line: usize) -> PResult<Value> {
    let wkey = window.to_ascii_lowercase();
    let fields = fields.max(1);
    let mut st = host.state.borrow_mut();
    let wst = st.windows.get_mut(&wkey)
        .ok_or_else(|| err(format!("No window named '{}'", window), line))?;
    let ww = wst.win.w();
    let wh = wst.win.h();
    let field_w = (ww - 10) / fields as i32;
    let group = fltk::group::Group::new(0, wh - 25, ww, 25, "");
    let mut boxes = Vec::new();
    for i in 0..fields {
        let mut b = fltk::frame::Frame::new((i as i32) * field_w, 0, field_w, 25, "");
        b.set_align(fltk::enums::Align::Left | fltk::enums::Align::Inside);
        boxes.push(b);
    }
    group.end();
    st.statusbars.insert(name.to_ascii_lowercase(), boxes);
    Ok(Value::Nothing)
}

pub fn create_toolbar(host: &FltkHost, name: String, win: &str, line: usize)
    -> PResult<Value> {
    let wkey = win.to_ascii_lowercase();
    let mut st = host.state.borrow_mut();
    let wst = st.windows.get_mut(&wkey)
        .ok_or_else(|| err(format!("No window named '{}'", win), line))?;
    let ww = wst.win.w();
    let y0 = if wst.menu_bar.is_some() { 25 } else { 0 };
    let g = fltk::group::Group::new(0, y0, ww, 30, "");
    g.end();
    wst.toolbar = Some(g);
    wst.cursor_y = y0 + 35;
    let key = name.to_ascii_lowercase();
    st.widgets.insert(key, Widget::ToolbarHolder(dummy_group()));
    Ok(Value::Nothing)
}

fn dummy_group() -> fltk::group::Group {
    let mut g = fltk::group::Group::new(0, 0, 1, 1, "");
    g.end();
    g.hide();
    g
}

pub fn add_tool(host: &FltkHost, interp: &Interpreter, toolbar: &str, name: &str,
                label: &Option<Expr>, body: &[Stmt], env: &mut Vars,
                line: usize) -> PResult<Value> {
    let tkey = toolbar.to_ascii_lowercase();
    let text = match label {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => name.to_string(),
    };
    let mut st = host.state.borrow_mut();
    let found = st.widgets.iter_mut()
        .find(|(k, w)| **k == tkey && matches!(w, Widget::ToolbarHolder(_)));
    match found {
        Some((_, Widget::ToolbarHolder(g))) => {
            let mut btn = fltk::button::Button::new(0, 0, 90, 24, text.as_str());
            g.add(&btn);
            btn.emit(host.tx, SeplEvent {
                widget: name.to_ascii_lowercase(),
                event: "clicked".into(),
                menu_id: 0,
            });
        }
        _ => return Err(err(format!("No toolbar named '{}'", toolbar), line)),
    }
    st.handlers.insert(
        (name.to_ascii_lowercase(), "clicked".into()),
        (sepl_vm::interpreter_id(interp), Rc::new(body.to_vec())));
    Ok(Value::Nothing)
}

pub fn bind_event(host: &FltkHost, interp: &Interpreter, widget: &str, event: &str,
                  body: &[Stmt]) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let ev = event.to_ascii_lowercase();
    host.state.borrow_mut().handlers.insert(
        (key.clone(), ev.clone()),
        (sepl_vm::interpreter_id(interp), Rc::new(body.to_vec())));
    let tx = host.tx;
    let sepl_ev = SeplEvent {
        widget: key.clone(), event: ev.clone(), menu_id: 0,
    };
    let mut st = host.state.borrow_mut();
    match st.widgets.get_mut(&key) {
        Some(Widget::Button(b)) => { b.emit(tx, sepl_ev); }
        Some(Widget::Check(c)) => { c.emit(tx, sepl_ev); }
        Some(Widget::Input(i)) => {
            i.set_trigger(if ev == "entered" {
                fltk::enums::CallbackTrigger::EnterKey
            } else {
                fltk::enums::CallbackTrigger::Changed
            });
            i.emit(tx, sepl_ev);
        }
        Some(Widget::Multiline(i)) => {
            i.set_trigger(if ev == "entered" {
                fltk::enums::CallbackTrigger::EnterKey
            } else {
                fltk::enums::CallbackTrigger::Changed
            });
            i.emit(tx, sepl_ev);
        }
        Some(Widget::Choice(c)) => { c.emit(tx, sepl_ev); }
        Some(Widget::List(b)) | Some(Widget::ListView(b)) => { b.emit(tx, sepl_ev); }
        Some(Widget::Tree(t)) => { t.emit(tx, sepl_ev); }
        Some(Widget::Slider(s)) => { s.emit(tx, sepl_ev); }
        Some(Widget::Spinner(s)) => { s.emit(tx, sepl_ev); }
        Some(Widget::Progress(p)) => { p.emit(tx, sepl_ev); }
        _ => {}
    }
    Ok(Value::Nothing)
}

pub fn editor_edit_op(host: &FltkHost, widget: &str, op: &str, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let mut st = host.state.borrow_mut();
    let w = st.widgets.get_mut(&key)
        .ok_or_else(|| err(format!("No control named '{}'", widget), line))?;
    match w {
        Widget::Input(i) => apply_edit_op(i, op),
        Widget::Multiline(i) => apply_edit_op(i, op),
        _ => return Err(err(format!("'{}' is not a text control", widget), line)),
    }
    Ok(Value::Nothing)
}

fn apply_edit_op<I: InputExt>(i: &mut I, op: &str) {
    match op {
        "select all" => {
            let _ = i.set_position(0);
            let _ = i.set_mark(i.value().chars().count() as i32);
        }
        "copy" => { let _ = i.copy(); }
        "cut" => { let _ = i.cut(); }
        "paste" => {}
        "undo" => { let _ = i.undo(); }
        "redo" => {}
        _ => {}
    }
}

pub fn go_to_line(host: &FltkHost, widget: &str, n: i64, line: usize) -> PResult<Value> {
    let key = widget.to_ascii_lowercase();
    let mut st = host.state.borrow_mut();
    let w = st.widgets.get_mut(&key)
        .ok_or_else(|| err(format!("No control named '{}'", widget), line))?;
    let text = match w {
        Widget::Input(i) => i.value(),
        Widget::Multiline(i) => i.value(),
        _ => return Err(err(format!("'{}' is not a text control", widget), line)),
    };
    let target = (n.max(1) - 1) as usize;
    let mut pos = 0i32;
    for (i, l) in text.split('\n').enumerate() {
        if i == target {
            break;
        }
        pos += l.chars().count() as i32 + 1;
    }
    match w {
        Widget::Input(i) => { let _ = i.set_position(pos); let _ = i.set_mark(pos); }
        Widget::Multiline(i) => { let _ = i.set_position(pos); let _ = i.set_mark(pos); }
        _ => {}
    }
    Ok(Value::Nothing)
}

// ---------------------------------------------------------------------------
// trees and list views (model + rebuild)
// ---------------------------------------------------------------------------

fn resolve_tree_key(st: &crate::HostState, key: &str, line: usize) -> PResult<String> {
    if st.trees.contains_key(key) {
        return Ok(key.to_string());
    }
    if st.trees.len() == 1 {
        return Ok(st.trees.keys().next().unwrap().clone());
    }
    Err(err(format!("No tree named '{}'", key), line))
}

fn node_at_mut<'a>(nodes: &'a mut Vec<TreeNode>, path: &[usize]) -> Option<&'a mut TreeNode> {
    let mut cur = nodes.get_mut(*path.first()?)?;
    for idx in &path[1..] {
        cur = cur.children.get_mut(*idx)?;
    }
    Some(cur)
}

fn rebuild_tree(host: &FltkHost, tree_key: &str) -> PResult<Value> {
    let snapshot = host.state.borrow().trees.get(tree_key).cloned();
    let mut st = host.state.borrow_mut();
    if let Some(Widget::Tree(t)) = st.widgets.get_mut(tree_key) {
        t.clear();
        if let Some(nodes) = snapshot {
            for n in &nodes {
                let _ = t.add(&n.label);
                add_tree_children(t, &n.children, &n.label);
            }
        }
    }
    Ok(Value::Nothing)
}

fn add_tree_children(t: &mut fltk::tree::Tree, nodes: &[TreeNode], prefix: &str) {
    for n in nodes {
        let path = format!("{}/{}", prefix, n.label);
        let _ = t.add(&path);
        add_tree_children(t, &n.children, &path);
    }
}

fn rebuild_list_view(st: &mut crate::HostState, key: &str) {
    let cols = st.list_columns.get(key).cloned().unwrap_or_default();
    let rows = st.list_rows.get(key).cloned().unwrap_or_default();
    if let Some(Widget::ListView(b)) = st.widgets.get_mut(key) {
        b.clear();
        if !cols.is_empty() {
            b.add(cols.join("\t").as_str());
        }
        for r in &rows {
            let mut cells = r.clone();
            while !cols.is_empty() && cells.len() < cols.len() {
                cells.push(String::new());
            }
            b.add(cells.join("\t").as_str());
        }
    }
}

fn split_row_values(s: &str) -> Vec<String> {
    let t = s.trim();
    if t.starts_with('[') && t.ends_with(']') {
        t[1..t.len() - 1].split(',').map(|p| p.trim().trim_matches('"').to_string()).collect()
    } else {
        s.split('\t').map(|p| p.to_string()).collect()
    }
}
