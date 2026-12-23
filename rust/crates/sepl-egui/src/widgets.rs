//! Widget creation, property setting and reading (model level).

use sepl_ast::{Expr, Stmt};
use sepl_vm::value::Value;
use sepl_vm::{PResult, Interpreter};

use crate::state::*;
use crate::{err, EguiHost};

pub fn add_control(host: &EguiHost, interp: &Interpreter, kind: &str,
                   name: &Option<String>, target: &str, text: &Option<Expr>,
                   align: &Option<String>, env: &mut Vars, line: usize) -> PResult<Value> {
    let tkey = target.to_ascii_lowercase();
    let label = match text {
        Some(e) => interp.eval(e, env)?.to_text(),
        None => String::new(),
    };
    let name_val = name.clone().unwrap_or_default();
    let key = name_val.to_ascii_lowercase();

    match kind {
        "separator" => {
            let mut st = host.state.borrow_mut();
            if let Some(tb) = st.toolbars.get_mut(&tkey) {
                tb.tools.push(ToolEntry::Separator);
                let name = tb.name.clone();
                let order = st.window_order.clone();
                for k in order {
                    if let Some(w) = st.windows.get_mut(&k) {
                        if let Some(tb2) = w.toolbar.as_mut() {
                            if tb2.name.eq_ignore_ascii_case(&name) {
                                tb2.tools.push(ToolEntry::Separator);
                            }
                        }
                    }
                }
                return Ok(Value::Nothing);
            }
            attach_widget_in(&mut st, target, LayoutChild::Separator, line)?;
            return Ok(Value::Nothing);
        }
        "statusbar" => {
            let window = if host.state.borrow().windows.contains_key(&tkey) {
                tkey.clone()
            } else {
                host.state.borrow().current_window.clone()
            };
            return add_statusbar(host, name_val, &window, 1, line);
        }
        "toolbar" => return crate::create_toolbar(host, name_val, &tkey, line),
        "menu" => return crate::create_menu(host, interp, name_val, &text, env, line),
        "submenu" => return crate::create_submenu(host, interp, name_val, &tkey, &text, env, line),
        _ => {}
    }

    let mut st = host.state.borrow_mut();
    if !st.layouts.contains_key(&tkey) && !st.widgets.contains_key(&tkey)
        && !st.windows.contains_key(&tkey) {
        return Err(err(format!("No window or layout named '{}'", target), line));
    }

    if kind == "tab" {
        let notebook_target = st.tab_order.contains_key(&tkey)
            || st.widgets.get(&tkey).map(|w| w.kind == "tab").unwrap_or(false)
            || st.layouts.get(&tkey).map(|l| l.kind == "tab").unwrap_or(false);
        if notebook_target {
            // a page in an existing notebook
            let win = st.layouts.get(&tkey).map(|l| l.window.clone())
                .or_else(|| st.widgets.get(&tkey).map(|_| st.current_window.clone()))
                .unwrap_or_default();
            st.tab_order.entry(tkey.clone()).or_default().push(key.clone());
            st.tab_labels.insert(key.clone(), label.clone());
            st.tab_pages.insert(key.clone(), tkey.clone());
            st.layouts.insert(key.clone(), LayoutState {
                key: key.clone(),
                kind: "tabpage".into(),
                window: win,
                children: Vec::new(),
                open: true,
                width: None,
                height: None,
            });
            return Ok(Value::Nothing);
        }
        // a new notebook
        st.widgets.insert(key.clone(), WidgetState::new(key.clone(), "tab".into()));
        st.layouts.insert(key.clone(), LayoutState {
            key: key.clone(),
            kind: "tab".into(),
            window: tkey.clone(),
            children: Vec::new(),
            open: true,
            width: None,
            height: None,
        });
        attach_widget_in(&mut st, target, LayoutChild::Layout(key.clone()), line)?;
        return Ok(Value::Nothing);
    }

    let mut w = WidgetState::new(key.clone(), kind.to_string());
    w.align = align.clone();
    match kind {
        "heading" | "label" => w.text = label,
        "button" => w.text = if label.is_empty() { name_val.clone() } else { label },
        "checkbox" => w.text = if label.is_empty() { name_val.clone() } else { label },
        "textbox" | "textarea" | "codeeditor" => w.text = label,
        "slider" => { w.min = 0.0; w.max = 100.0; }
        "spinner" => { w.min = 0.0; w.max = 10.0; }
        "dropdown" | "list" => {}
        "listview" | "tree" => {}
        "image" => { if !label.is_empty() { w.image = Some(label); } }
        "treebranch" => {
            let (tree_key, is_branch_target) = resolve_tree(&st, &tkey, line)?;
            let branch_path = if is_branch_target {
                st.widgets.get(&tkey).and_then(|b| b.current_branch.clone())
            } else {
                None
            };
            let tree = st.widgets.get_mut(&tree_key)
                .ok_or_else(|| err(format!("No tree named '{}'", tree_key), line))?;
            let mut new_node = TreeNode { label, children: Vec::new() };
            if is_branch_target {
                if let Some(path) = &branch_path {
                    if let Some(n) = node_at_mut(&mut tree.tree, path) {
                        n.children.push(TreeNode { label: new_node.label.clone(), children: Vec::new() });
                    }
                    new_node = TreeNode { label: String::new(), children: Vec::new() };
                } else {
                    tree.tree.push(new_node);
                }
            } else {
                tree.tree.push(new_node);
            }
            let idx = tree.tree.len().saturating_sub(1);
            tree.current_branch = Some(vec![idx]);
            let mut bw = WidgetState::new(key.clone(), "treebranch".into());
            bw.page = tree_key.clone();
            bw.current_branch = tree.current_branch.clone();
            st.widgets.insert(key.clone(), bw);
            return Ok(Value::Nothing);
        }
        "treeleaf" => {
            let (tree_key, from_branch) = resolve_tree(&st, &tkey, line)?;
            let branch_path = if from_branch {
                st.widgets.get(&tkey).and_then(|b| b.current_branch.clone())
            } else {
                st.widgets.get(&tree_key).and_then(|t| t.current_branch.clone())
            };
            let tree = st.widgets.get_mut(&tree_key)
                .ok_or_else(|| err(format!("No tree named '{}'", tree_key), line))?;
            match branch_path {
                Some(path) => {
                    if let Some(n) = node_at_mut(&mut tree.tree, &path) {
                        n.children.push(TreeNode { label, children: Vec::new() });
                    }
                }
                None => tree.tree.push(TreeNode { label, children: Vec::new() }),
            }
            return Ok(Value::Nothing);
        }
        "listcolumn" => {
            let lv = st.widgets.get_mut(&tkey)
                .ok_or_else(|| err(format!("No list view named '{}'", target), line))?;
            if lv.kind != "listview" {
                return Err(err(format!("'{}' is not a list view", target), line));
            }
            lv.columns.push(label);
            return Ok(Value::Nothing);
        }
        "listrow" => {
            let lv = st.widgets.get_mut(&tkey)
                .ok_or_else(|| err(format!("No list view named '{}'", target), line))?;
            if lv.kind != "listview" {
                return Err(err(format!("'{}' is not a list view", target), line));
            }
            lv.rows.push(split_row_values(&label));
            return Ok(Value::Nothing);
        }
        "webview" => {
            // egui has no browser engine; render a placeholder that records
            // the HTML/URL so programs keep running (see CONCORDANCE.md).
            (interp.stdout_fn)(&format!(
                "SEPL note: web view '{}' renders as a placeholder in the egui backend",
                name_val));
        }
        "markdownviewer" | "progressbar" => {}
        _ => return Err(err(format!("Unknown control kind '{}'", kind), line)),
    }

    if key.is_empty() {
        st.next_id += 1;
        w.key = format!("anon{}", st.next_id);
    }
    let final_key = w.key.clone();
    st.widgets.insert(final_key.clone(), w);
    attach_widget_in(&mut st, target, LayoutChild::Widget(final_key), line)?;
    Ok(Value::Nothing)
}

pub fn add_statusbar(host: &EguiHost, name: String, window: &str, fields: usize,
                     line: usize) -> PResult<Value> {
    let wkey = window.to_ascii_lowercase();
    let fields = fields.max(1);
    let mut st = host.state.borrow_mut();
    if !st.windows.contains_key(&wkey) {
        return Err(err(format!("No window named '{}'", window), line));
    }
    st.statusbars.insert(name.to_ascii_lowercase(), StatusbarState {
        name: name.clone(),
        window: wkey.clone(),
        parts: fields,
        texts: vec![String::new(); fields],
    });
    st.windows.get_mut(&wkey).map(|w| w.statusbar = Some(name.to_ascii_lowercase()));
    Ok(Value::Nothing)
}

fn is_branch_widget(st: &GuiState, key: &str) -> bool {
    st.widgets.get(key).map(|w| w.kind == "treebranch").unwrap_or(false)
}

/// Resolve a tree target: either a tree widget itself or a branch widget
/// (which remembers its tree and path).
fn resolve_tree(st: &GuiState, key: &str, _line: usize) -> PResult<(String, bool)> {
    if let Some(w) = st.widgets.get(key) {
        if w.kind == "tree" {
            return Ok((key.to_string(), false));
        }
        if w.kind == "treebranch" {
            return Ok((w.page.clone(), true));
        }
    }
    Err(sepl_vm::value::SeplError::runtime(
        format!("No tree named '{}'", key), _line))
}

pub fn node_at_mut<'a>(nodes: &'a mut Vec<TreeNode>, path: &[usize]) -> Option<&'a mut TreeNode> {
    let mut cur = nodes.get_mut(*path.first()?)?;
    for idx in &path[1..] {
        cur = cur.children.get_mut(*idx)?;
    }
    Some(cur)
}

fn split_row_values(s: &str) -> Vec<String> {
    let t = s.trim();
    if t.starts_with('[') && t.ends_with(']') {
        t[1..t.len() - 1].split(',').map(|p| p.trim().trim_matches('"').to_string()).collect()
    } else {
        s.split('\t').map(|p| p.to_string()).collect()
    }
}

fn attach_widget_in(st: &mut GuiState, target: &str, child: LayoutChild, line: usize)
    -> PResult<()> {
    let tkey = target.to_ascii_lowercase();
    if let Some(l) = st.layouts.get_mut(&tkey) {
        l.children.push(child);
        return Ok(());
    }
    if st.windows.contains_key(&tkey) {
        let root = ensure_root(st, &tkey);
        if let Some(l) = st.layouts.get_mut(&root) {
            l.children.push(child);
        }
        return Ok(());
    }
    Err(err(format!("No window or layout named '{}'", target), line))
}

pub fn set_prop(host: &EguiHost, interp: &Interpreter, control: &str, prop: &str,
                value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let v = interp.eval(value, env)?;
    let mut st = host.state.borrow_mut();
    if let Some(w) = st.windows.get_mut(&key) {
        // window targeted through the control-property path
        match prop {
            "background" => w.bg = Some(color_from_value(&v, line)?),
            "title" => w.title = v.to_text(),
            _ => return Err(err(format!("Unknown property '{}' for window '{}'", prop, control), line)),
        }
        return Ok(Value::Nothing);
    }
    if let Some(sb) = st.statusbars.get_mut(&key) {
        if prop == "text" {
            if let Some(t) = sb.texts.get_mut(0) { *t = v.to_text(); }
            return Ok(Value::Nothing);
        }
        if let Some(field) = prop.strip_prefix("field:") {
            // parser encoding: prop "field:<what>", value = [text, field-number]
            let (text_v, idx) = match &v {
                Value::List(l) => {
                    let b = l.borrow();
                    let text = b.first().map(|x| x.to_text()).unwrap_or_default();
                    let f = b.get(1).and_then(|x| x.as_f64()).unwrap_or(1.0) as usize;
                    (text, f)
                }
                other => (other.to_text(),
                          field.trim().parse().unwrap_or(1)),
            };
            if let Some(t) = sb.texts.get_mut(idx.saturating_sub(1)) { *t = text_v; }
            return Ok(Value::Nothing);
        }
    }
    if let Some(lay) = st.layouts.get_mut(&key) {
        // layout targets accept size hints; the egui renderer applies them
        match prop {
            "width" => {
                lay.width = v.as_f64();
            }
            "height" => {
                lay.height = v.as_f64();
            }
            "background" => {}
            _ => return Err(err(format!("Unknown property '{}' for layout '{}'", prop, control), line)),
        }
        return Ok(Value::Nothing);
    }
    let w = st.widgets.get_mut(&key)
        .ok_or_else(|| err(format!("No control named '{}'", control), line))?;
    match prop {
        "text" | "caption" | "label" => w.text = v.to_text(),
        "value" => match w.kind.as_str() {
            "checkbox" => w.checked = matches!(v, Value::Bool(true)),
            "slider" | "spinner" | "progressbar" => {
                w.num = v.as_f64().ok_or_else(|| err("Expected a number", line))?;
                w.num = w.num.clamp(w.min, w.max);
            }
            "dropdown" | "list" => {
                let t = v.to_text();
                w.selected = w.items.iter().position(|i| *i == t).map(|p| p as i32).unwrap_or(-1);
            }
            _ => w.text = v.to_text(),
        },
        "items" => {
            w.items = match v {
                Value::List(l) => l.borrow().iter().map(|x| x.to_text()).collect(),
                other => vec![other.to_text()],
            };
            w.selected = if w.items.is_empty() { -1 } else { 0 };
        }
        "selection" => {
            let t = v.to_text();
            if let Some(pos) = w.items.iter().position(|i| *i == t) {
                w.selected = pos as i32;
            }
        }
        "font" => w.font = Some(parse_font(&v)),
        "theme" => st.pending_theme = Some(v.to_text().to_ascii_lowercase()),
        "language" => {
            st.editor_state.entry(key.clone())
                .or_insert_with(|| (String::new(), String::new())).1 = v.to_text();
        }
        "background" => w.bg = Some(color_from_value(&v, line)?),
        "color" => w.fg = Some(color_from_value(&v, line)?),
        "image" | "picture" => w.image = if v.to_text().is_empty() { None } else { Some(v.to_text()) },
        _ => return Err(err(format!("Unknown property '{}' for '{}'", prop, control), line)),
    }
    Ok(Value::Nothing)
}

fn parse_font(v: &Value) -> FontSpec {
    let (name, size, bold, italic) = match v {
        Value::List(l) => {
            let b = l.borrow();
            let name = b.first().map(|x| x.to_text()).unwrap_or_default();
            let size = b.get(1).and_then(|x| x.as_f64()).unwrap_or(12.0);
            let bold = matches!(b.get(2), Some(Value::Bool(true)));
            let italic = matches!(b.get(3), Some(Value::Bool(true)));
            (name, size, bold, italic)
        }
        other => (other.to_text(), 12.0, false, false),
    };
    FontSpec {
        family: if name.is_empty() { None } else { Some(name) },
        size: Some(size as f32),
        bold,
        italic,
    }
}

pub fn read_widget(host: &EguiHost, control: &str, what: &str, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let st = host.state.borrow();
    if let Some(sb) = st.statusbars.get(&key) {
        return Ok(Value::Str(sb.texts.first().cloned().unwrap_or_default()));
    }
    let w = st.widgets.get(&key)
        .ok_or_else(|| err(format!("No control named '{}'", control), line))?;
    match what {
        "text" => Ok(Value::Str(w.text.clone())),
        "value" => Ok(match w.kind.as_str() {
            "checkbox" => Value::Bool(w.checked),
            "slider" | "spinner" | "progressbar" => Value::Int(w.num as i64),
            "dropdown" | "list" => Value::Str(w.items.get(w.selected.max(0) as usize)
                .cloned().unwrap_or_default()),
            "tab" => Value::Int(st.tab_selected.get(&key).copied().unwrap_or(0) as i64 + 1),
            _ => Value::Str(w.text.clone()),
        }),
        "selection" => Ok(match w.kind.as_str() {
            "dropdown" | "list" => Value::Str(w.items.get(w.selected.max(0) as usize)
                .cloned().unwrap_or_default()),
            "textbox" | "textarea" | "codeeditor" => {
                Value::Str(st.selection_snapshot.get(&key).cloned().unwrap_or_default())
            }
            _ => Value::Str(w.text.clone()),
        }),
        "caretline" => Ok(Value::Int(st.caret_snapshot.get(&key)
            .map(|(l, _)| *l as i64).unwrap_or(1))),
        "caretcolumn" => Ok(Value::Int(st.caret_snapshot.get(&key)
            .map(|(_, c)| *c as i64).unwrap_or(1))),
        _ => Err(err(format!("Cannot read '{}' from '{}'", what, control), line)),
    }
}

pub fn _kind_check(_s: &Stmt) {}
