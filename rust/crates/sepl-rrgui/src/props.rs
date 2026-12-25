//! Property setting/reading, menu-bar rendering and GUI expressions.

use sepl_ast::Expr;
use sepl_vm::{PResult, Interpreter};
use sepl_vm::value::Value;

use crate::{err, with_state, Vars};

fn v_str(s: &str) -> rapidr_value::Value { rapidr_value::v_str(s) }
fn v_int(n: i64) -> rapidr_value::Value { rapidr_value::v_int(n) }

// ---------------------------------------------------------------------------
// colours
// ---------------------------------------------------------------------------

/// A colour as BGR (RapidQ's), from a name, #hex, [r,g,b] or a number.
pub fn color_bgr(v: &Value, line: usize) -> PResult<i64> {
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
        ("navy", [0, 0, 128]), ("maroon", [128, 0, 0]), ("olive", [128, 128, 0]),
        ("teal", [0, 128, 128]), ("aqua", [0, 255, 255]), ("cyan", [0, 255, 255]),
        ("fuchsia", [255, 0, 255]), ("magenta", [255, 0, 255]),
        ("lime", [0, 255, 0]), ("navajowhite", [255, 222, 173]),
        ("silver", [192, 192, 192]), ("white", [255, 255, 255]),
        ("lightgray", [211, 211, 211]), ("lightgrey", [211, 211, 211]),
        ("darkgray", [169, 169, 169]), ("darkgrey", [169, 169, 169]),
        ("lightblue", [173, 216, 230]), ("lightgreen", [144, 238, 144]),
        ("lightyellow", [255, 255, 224]), ("lightred", [255, 128, 128]),
        ("darkblue", [0, 0, 139]), ("darkgreen", [0, 100, 0]),
        ("darkred", [139, 0, 0]), ("orange", [255, 165, 0]),
        ("pink", [255, 192, 203]), ("brown", [165, 42, 42]),
        ("gold", [255, 215, 0]), ("beige", [245, 245, 220]),
    ];
    match v {
        Value::Str(s) => {
            let lower = s.to_ascii_lowercase();
            for (n, c) in named {
                if *n == lower {
                    return Ok(bgr(*c));
                }
            }
            rgb(&lower).map(bgr)
                .ok_or_else(|| err(format!("Unknown color '{}'", s), line))
        }
        Value::List(l) => {
            let b = l.borrow();
            let get = |i: usize| -> u8 {
                b.get(i).and_then(|x| x.as_f64())
                    .map(|f| f.clamp(0.0, 255.0) as u8).unwrap_or(0)
            };
            Ok(bgr([get(0), get(1), get(2)]))
        }
        Value::Int(n) => {
            // BGR already (RapidQ's colour literals)
            Ok(*n & 0xffffff)
        }
        _ => Err(err("Unknown color", line)),
    }
}

fn bgr(c: [u8; 3]) -> i64 {
    (c[0] as i64) | ((c[1] as i64) << 8) | ((c[2] as i64) << 16)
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
        other => {
            let n = other.as_f64().unwrap_or(d.0);
            (n, d.1)
        }
    }
}

// ---------------------------------------------------------------------------
// window / control properties
// ---------------------------------------------------------------------------

pub fn set_window_prop(interp: &Interpreter, window: &str, prop: &str,
                       value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = if window == "__current__" || window.is_empty() {
        with_state(|st| st.current_window.clone()).unwrap_or_default()
    } else {
        window.to_ascii_lowercase()
    };
    let v = interp.eval(value, env)?;
    let known = with_state(|st| st.windows.contains_key(&key)).unwrap_or(false);
    if !known {
        return Err(err(format!("No window named '{}'", window), line));
    }
    match prop {
        "title" => {
            let t = v.to_text();
            with_state(|st| {
                if let Some(w) = st.windows.get_mut(&key) {
                    w.title = t.clone();
                }
                st.set_prop(&key, "caption", v_str(&t));
            });
            rapidr_ui_app::windows::push_op(
                rapidr_ui_app::windows::WindowOp::Title(key.clone(), t));
        }
        "size" => {
            let (wd, ht) = pair(&v, (800.0, 600.0));
            with_state(|st| {
                st.set_prop(&key, "width", v_int(wd as i64));
                st.set_prop(&key, "height", v_int(ht as i64));
                if let Some(w) = st.windows.get_mut(&key) {
                    w.last_w = wd as i32;
                    w.last_h = ht as i32;
                }
            });
            crate::controls::relayout_window_pub(&key);
            rapidr_ui_app::windows::push_op(
                rapidr_ui_app::windows::WindowOp::Size(key, (wd as i64, ht as i64)));
        }
        "position" => {
            let (x, y) = pair(&v, (0.0, 0.0));
            with_state(|st| {
                st.set_prop(&key, "left", v_int(x as i64));
                st.set_prop(&key, "top", v_int(y as i64));
            });
            rapidr_ui_app::windows::push_op(
                rapidr_ui_app::windows::WindowOp::Position(key, (x as i64, y as i64)));
        }
        "background" => {
            let c = color_bgr(&v, line)?;
            with_state(|st| st.set_prop(&key, "color", v_int(c)));
            rapidr_ui_app::windows::invalidate();
        }
        _ => return Err(err(format!("Unknown window property '{}'", prop), line)),
    }
    Ok(Value::Nothing)
}

pub fn set_prop(interp: &Interpreter, control: &str, prop: &str,
                value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let v = interp.eval(value, env)?;
    let kind = with_state(|st| {
        if st.windows.contains_key(&key) {
            return Some("window".to_string());
        }
        if st.statusbars.contains_key(&key) {
            return Some("statusbar".to_string());
        }
        if st.layouts.contains_key(&key) {
            return Some("layout".to_string());
        }
        st.widgets.get(&key).cloned()
    }).unwrap_or(None);
    let kind = match kind {
        Some(k) => k,
        None => return Err(err(format!("No control named '{}'", control), line)),
    };

    match kind.as_str() {
        "window" => {
            return match prop {
                "background" => {
                    let c = color_bgr(&v, line)?;
                    with_state(|st| st.set_prop(&key, "color", v_int(c)));
                    rapidr_ui_app::windows::invalidate();
                    Ok(Value::Nothing)
                }
                "title" => {
                    set_window_prop(interp, &key, "title", 
                        &sepl_ast::Expr::Str(v.to_text(), line), env, line)
                }
                _ => Err(err(
                    format!("Unknown property '{}' for window '{}'", prop, control), line)),
            };
        }
        "statusbar" => {
            if prop == "text" {
                set_statusbar_field(&key, 0, &v.to_text());
                return Ok(Value::Nothing);
            }
            if let Some(field) = prop.strip_prefix("field:") {
                let (text_v, idx) = match &v {
                    Value::List(l) => {
                        let b = l.borrow();
                        let text = b.first().map(|x| x.to_text()).unwrap_or_default();
                        let f = b.get(1).and_then(|x| x.as_f64()).unwrap_or(1.0) as usize;
                        (text, f)
                    }
                    other => (other.to_text(), field.trim().parse().unwrap_or(1)),
                };
                set_statusbar_field(&key, idx.saturating_sub(1), &text_v);
                return Ok(Value::Nothing);
            }
            return Err(err(
                format!("Unknown property '{}' for '{}'", prop, control), line));
        }
        "layout" => {
            return match prop {
                "width" | "height" => {
                    let n = v.as_f64().unwrap_or(0.0);
                    with_state(|st| {
                        if let Some(lay) = st.layouts.get_mut(&key) {
                            if prop == "width" { lay.width = Some(n as i32); }
                            else { lay.height = Some(n as i32); }
                        }
                        st.set_prop(&key, prop, v_int(n as i64));
                    });
                    let win = with_state(|st| st.layouts.get(&key)
                        .map(|l| l.window.clone())).unwrap_or(None);
                    if let Some(w) = win {
                        crate::controls::relayout_window_pub(&w);
                    }
                    rapidr_ui_app::windows::invalidate();
                    Ok(Value::Nothing)
                }
                "background" => Ok(Value::Nothing),
                _ => Err(err(
                    format!("Unknown property '{}' for layout '{}'", prop, control), line)),
            };
        }
        "toolbar" => {
            return match prop {
                "text" | "caption" | "label" => Ok(Value::Nothing),
                _ => Err(err(
                    format!("Unknown property '{}' for '{}'", prop, control), line)),
            };
        }
        _ => {}
    }

    // a control
    if std::env::var("SEPL_STEP_DEBUG").is_ok() {
        eprintln!("[setprop] {} {} = {}", key, prop, v.to_text());
    }
    match prop {
        "text" | "caption" | "label" => {
            let t = v.to_text();
            with_state(|st| st.set_prop(&key, "caption", v_str(&t)));
            match kind.as_str() {
                "textbox" | "codeeditor" | "textarea" | "markdownviewer" | "webview" => {
                    rapidr_value::objects::set(&key, "text", &v_str(&t));
                }
                _ => {}
            }
            rapidr_ui_app::windows::invalidate();
        }
        "value" => {
            match kind.as_str() {
                "checkbox" => {
                    let on = matches!(v, Value::Bool(true));
                    with_state(|st| st.set_prop(&key, "checked", v_int(on as i64)));
                }
                "slider" | "spinner" | "progressbar" => {
                    let n = v.as_f64().unwrap_or(0.0) as i64;
                    with_state(|st| st.set_prop(&key, "position", v_int(n)));
                    rapidr_value::objects::set(&key, "position", &v_int(n));
                }
                "dropdown" => {
                    let t = v.to_text();
                    select_list(&key, &t);
                }
                "list" => {
                    let t = v.to_text();
                    select_list(&key, &t);
                }
                "textbox" | "codeeditor" | "textarea" => {
                    rapidr_value::objects::set(&key, "text", &v_str(&v.to_text()));
                }
                _ => {}
            }
            rapidr_ui_app::windows::invalidate();
        }
        "items" => {
            let items: Vec<String> = match &v {
                Value::List(l) => l.borrow().iter().map(|x| x.to_text()).collect(),
                other => vec![other.to_text()],
            };
            match kind.as_str() {
                "dropdown" | "list" => {
                    rapidr_value::objects::with_list_mut(&key, |l| {
                        l.call("clear", &[]);
                        let args: Vec<rapidr_value::Value> = items.iter()
                            .map(|it| v_str(it)).collect();
                        l.call("additems", &args);
                    });
                    rapidr_value::objects::set(&key, "itemindex", &v_int(0));
                }
                _ => {}
            }
            rapidr_ui_app::windows::invalidate();
        }
        "selection" => {
            if kind == "dropdown" {
                select_list(&key, &v.to_text());
                rapidr_ui_app::windows::invalidate();
            }
        }
        "font" | "theme" | "language" => {}
        "background" => {
            let c = color_bgr(&v, line)?;
            with_state(|st| st.set_prop(&key, "color", v_int(c)));
            rapidr_ui_app::windows::invalidate();
        }
        "color" => {
            let c = color_bgr(&v, line)?;
            with_state(|st| st.set_prop(&key, "fontcolor", v_int(c)));
            rapidr_ui_app::windows::invalidate();
        }
        "image" | "picture" => {
            // (RIMAGE loads its picture from a file path)
            let path = v.to_text();
            if !path.is_empty() {
                with_state(|st| st.set_prop(&key, "bmp", v_str(&path)));
            }
        }
        _ => {
            if let Some(prefix) = prop.strip_prefix("columnwidth:") {
                let cols = with_state(|st| st.list_columns.get(&key).cloned())
                    .flatten().unwrap_or_default();
                let idx = cols.iter().position(|c| *c == prefix);
                let width = v.as_f64().unwrap_or(120.0) as i64;
                if let Some(i) = idx {
                    rapidr_value::objects::with_listview_mut(&key, |lv| {
                        if i < lv.columns.len() {
                            lv.columns[i].width = width;
                        }
                    });
                }
                return Ok(Value::Nothing);
            }
            if prop == "gridlines" {
                return Ok(Value::Nothing);
            }
            return Err(err(
                format!("Unknown property '{}' for '{}'", prop, control), line));
        }
    }
    Ok(Value::Nothing)
}

fn set_statusbar_field(key: &str, index: usize, text: &str) {
    let fid = with_state(|st| {
        st.statusbars.get(key).and_then(|c| c.get(index)).cloned()
    }).flatten();
    if let Some(fid) = fid {
        with_state(|st| st.set_prop(&fid, "caption", v_str(text)));
    }
    rapidr_ui_app::windows::invalidate();
}

fn select_list(key: &str, t: &str) {
    rapidr_value::objects::with_list_mut(key, |l| {
        for (i, item) in l.items.iter().enumerate() {
            if item == t {
                l.item_index = i as i64;
                return;
            }
        }
    });
}

// ---------------------------------------------------------------------------
// reads
// ---------------------------------------------------------------------------

pub fn read_widget(control: &str, what: &str, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let kind = with_state(|st| {
        if st.statusbars.contains_key(&key) {
            return Some("statusbar".to_string());
        }
        st.widgets.get(&key).cloned()
    }).unwrap_or(None);
    let kind = match kind {
        Some(k) => k,
        None => return Err(err(format!("No control named '{}'", control), line)),
    };
    if kind == "statusbar" {
        let text = with_state(|st| {
            st.statusbars.get(&key)
                .and_then(|c| c.first())
                .and_then(|fid| st.get_prop(fid, "caption"))
                .map(|v| v.to_string_val())
                .unwrap_or_default()
        }).unwrap_or_default();
        return Ok(Value::Str(text));
    }
    match what {
        "text" => Ok(Value::Str(widget_text(&key, &kind))),
        "value" => Ok(match kind.as_str() {
            "checkbox" => Value::Bool(
                with_state(|st| st.get_prop(&key, "checked")).flatten()
                    .map(|v| v.to_bool())
                    .or_else(|| rapidr_value::objects::get(&key, "checked")
                        .map(|v| v.to_bool()))
                    .unwrap_or(false)),
            "slider" | "spinner" | "progressbar" => Value::Int(
                with_state(|st| st.get_prop(&key, "position")).flatten()
                    .map(|v| v.to_i64())
                    .or_else(|| rapidr_value::objects::get(&key, "position")
                        .map(|v| v.to_i64()))
                    .unwrap_or(0)),
            "dropdown" | "list" => {
                let idx = rapidr_value::objects::get(&key, "itemindex")
                    .map(|v| v.to_i64()).unwrap_or(-1);
                if idx < 0 {
                    Value::Str(String::new())
                } else {
                    let mut text = String::new();
                    rapidr_value::objects::with_list(&key, |l| {
                        text = l.items.get(idx as usize).cloned().unwrap_or_default();
                    });
                    Value::Str(text)
                }
            }
            "tree" => {
                let mut text = String::new();
                rapidr_value::objects::with_tree(&key, |t| {
                    let idx = t.item_index;
                    if idx >= 0 {
                        text = t.nodes.get(idx as usize)
                            .map(|n| n.text.clone()).unwrap_or_default();
                    }
                });
                Value::Str(text)
            }
            other => Value::Str(widget_text(&key, other)),
        }),
        "selection" => Ok(match kind.as_str() {
            "dropdown" | "list" => {
                let idx = rapidr_value::objects::get(&key, "itemindex")
                    .map(|v| v.to_i64()).unwrap_or(-1);
                let mut text = String::new();
                if idx >= 0 {
                    rapidr_value::objects::with_list(&key, |l| {
                        text = l.items.get(idx as usize).cloned().unwrap_or_default();
                    });
                }
                Value::Str(text)
            }
            "textbox" | "codeeditor" | "textarea" => {
                let text = widget_text(&key, &kind);
                let start = rapidr_value::objects::get(&key, "selstart")
                    .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
                let len = rapidr_value::objects::get(&key, "sellength")
                    .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
                let chars: Vec<char> = text.chars().collect();
                let start = start.min(chars.len());
                let end = (start + len).min(chars.len());
                Value::Str(chars[start..end].iter().collect())
            }
            _ => Value::Str(widget_text(&key, &kind)),
        }),
        "caretline" => {
            let text = widget_text(&key, &kind);
            let pos = rapidr_value::objects::get(&key, "selstart")
                .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
            let pos = pos.min(text.len());
            Ok(Value::Int(text[..pos].matches('\n').count() as i64 + 1))
        }
        "caretcolumn" => {
            let text = widget_text(&key, &kind);
            let pos = rapidr_value::objects::get(&key, "selstart")
                .map(|v| v.to_i64()).unwrap_or(0).max(0) as usize;
            let pos = pos.min(text.len());
            let start = text[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
            Ok(Value::Int(text[start..pos].chars().count() as i64 + 1))
        }
        _ => Err(err(format!("Cannot read '{}' from '{}'", what, control), line)),
    }
}

fn widget_text(key: &str, kind: &str) -> String {
    match kind {
        "textbox" | "codeeditor" | "textarea" | "markdownviewer" | "webview" => {
            rapidr_value::objects::get(key, "text")
                .map(|v| v.to_string_val()).unwrap_or_default()
        }
        _ => with_state(|st| st.get_prop(key, "caption"))
            .flatten()
            .map(|v| v.to_string_val())
            .unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// menu bar (model -> the kernel's menu objects)
// ---------------------------------------------------------------------------

pub fn rebuild_menu_bar(win: &str, line: usize) -> PResult<Value> {
    let wkey = win.to_ascii_lowercase();
    // the model: (label, items) per top menu of this window
    let known = with_state(|st| st.windows.contains_key(&wkey)).unwrap_or(false);
    if !known {
        return Err(err(format!("No window named '{}'", win), line));
    }
    let model: Vec<(String, Vec<crate::MenuEntry>)> = with_state(|st| {
        st.menus.iter()
            .filter(|m| m.window.to_ascii_lowercase() == wkey)
            .map(|m| (m.label.clone(), m.items.clone()))
            .collect::<Vec<_>>()
    }).unwrap_or_default();

    // (re)build the window's menu component and the menu objects
    let menu_id = with_state(|st| {
        let existing = st.windows.get(&wkey).and_then(|w| w.menu_component.clone());
        let id = match existing {
            Some(id) => id,
            None => {
                let id = format!("__menu__{}", wkey);
                st.create_component(&id, "RMAINMENU", &wkey,
                    vec![("left", v_int(0)),
                         ("top", v_int(0)),
                         ("width", v_int(800)),
                         ("height", v_int(25))]);
                if let Some(w) = st.windows.get_mut(&wkey) {
                    w.menu_component = Some(id.clone());
                }
                id
            }
        };
        id
    }).unwrap_or_default();

    // rebuild the menu model: a menu item component per entry
    let mut top_items: Vec<String> = Vec::new();
    for (label, items) in &model {
        let top_id = format!("__mi_top_{}", label.to_ascii_lowercase().replace(' ', "_"));
        with_state(|st| {
            if st.comp_type_of(&top_id).is_none() {
                st.create_component(&top_id, "RMENUITEM", &menu_id,
                    vec![("caption", v_str(label))]);
            } else {
                st.set_prop(&top_id, "caption", v_str(label));
            }
            rapidr_value::objects::menu::set(&top_id, "caption", &v_str(label));
        });
        build_menu_children(&top_id, items);
        top_items.push(top_id);
    }
    // attach the top items under the main menu (again: attach is idempotent)
    let args: Vec<rapidr_value::Value> = top_items.iter().map(|s| v_str(s)).collect();
    rapidr_value::objects::menu::call(&menu_id, "additems", &args);
    rapidr_ui_app::menus::dump_if_changed(crate::Rt);
    rapidr_ui_app::windows::invalidate();
    Ok(Value::Nothing)
}

fn build_menu_children(parent_id: &str, items: &[crate::MenuEntry]) {
    let mut child_ids: Vec<String> = Vec::new();
    for (i, e) in items.iter().enumerate() {
        match e {
            crate::MenuEntry::Separator => {
                let id = format!("{}__sep{}", parent_id, i);
                with_state(|st| {
                    if st.comp_type_of(&id).is_none() {
                        st.create_component(&id, "RMENUITEM", parent_id,
                            vec![("caption", v_str("-"))]);
                    }
                });
                rapidr_value::objects::menu::set(&id, "caption", &v_str("-"));
                child_ids.push(id);
            }
            crate::MenuEntry::Item { label, .. } => {
                // the item's component id was chosen when its handler was
                // registered; here we match by caption within this parent
                let id = item_component_id(parent_id, label);
                with_state(|st| {
                    if st.comp_type_of(&id).is_none() {
                        st.create_component(&id, "RMENUITEM", parent_id,
                            vec![("caption", v_str(label))]);
                    }
                    st.set_prop(&id, "caption", v_str(label));
                });
                rapidr_value::objects::menu::set(&id, "caption", &v_str(label));
                child_ids.push(id);
            }
            crate::MenuEntry::Submenu { name, label, items: sub, .. } => {
                let id = format!("__mi_sub_{}",
                    name.to_ascii_lowercase().replace(' ', "_"));
                with_state(|st| {
                    if st.comp_type_of(&id).is_none() {
                        st.create_component(&id, "RMENUITEM", parent_id,
                            vec![("caption", v_str(label))]);
                    }
                    st.set_prop(&id, "caption", v_str(label));
                });
                rapidr_value::objects::menu::set(&id, "caption", &v_str(label));
                build_menu_children(&id, sub);
                child_ids.push(id);
            }
        }
    }
    let args: Vec<rapidr_value::Value> = child_ids.iter().map(|s| v_str(s)).collect();
    rapidr_value::objects::menu::call(parent_id, "additems", &args);
}

/// The component id of a menu item, matched by its registered handler
/// (the label it was added with).
fn item_component_id(parent_id: &str, label: &str) -> String {
    with_state(|st| {
        // find a registered handler whose label matches and whose component
        // is not yet placed under this parent
        for (comp, (l, _, _)) in st.menu_handlers.iter() {
            if l == label && !comp.starts_with("__mi_top_") {
                return comp.clone();
            }
        }
        format!("__mi_{}", label.to_ascii_lowercase().replace(' ', "_"))
    }).unwrap_or_else(|| format!("__mi_{}", label.to_ascii_lowercase().replace(' ', "_")))
}

// ---------------------------------------------------------------------------
// GUI expressions
// ---------------------------------------------------------------------------

/// Resolve a control name: variables holding a widget name are followed
/// (mirrors sepl.py's `_resolve_widget_name`).
fn resolve_control(control: &str, env: &Vars, interp: &Interpreter) -> String {
    let key = control.to_ascii_lowercase();
    {
        let found = with_state(|st| st.is_widget(&key)
            || st.statusbars.contains_key(&key)).unwrap_or(false);
        if found {
            return key;
        }
    }
    let lookup = |v: Option<&Value>| -> Option<String> {
        v.map(|x| x.to_text().to_ascii_lowercase())
    };
    let from_env = lookup(env.get(control).or_else(|| env.get(&key)));
    let from_globals = {
        let g = interp.globals.borrow();
        lookup(g.get(control).or_else(|| g.get(&key)))
    };
    if let Some(tk) = from_env.or(from_globals) {
        let found = with_state(|st| st.is_widget(&tk)
            || st.statusbars.contains_key(&tk)).unwrap_or(false);
        if found {
            return tk;
        }
    }
    key
}

pub fn eval_gui(interp: &Interpreter, node: &Expr, env: &mut Vars)
    -> PResult<Value> {
    match node {
        Expr::TextIn { control, line } => {
            let c = resolve_control(control, env, interp);
            read_widget(&c, "text", *line)
        }
        Expr::ValueIn { control, line } => {
            let c = resolve_control(control, env, interp);
            read_widget(&c, "value", *line)
        }
        Expr::SelectionIn { control, line } => {
            let c = resolve_control(control, env, interp);
            read_widget(&c, "selection", *line)
        }
        Expr::CaretIn { control, part, line } => {
            let c = resolve_control(control, env, interp);
            read_widget(&c,
                if part == "column" { "caretcolumn" } else { "caretline" }, *line)
        }
        Expr::FileOpenDialog(_) => crate::dialogs::file_dialog(false),
        Expr::FileSaveDialog(_) => crate::dialogs::file_dialog(true),
        Expr::FolderDialog(_) => crate::dialogs::folder_dialog(),
        Expr::ColorDialog(_) => crate::dialogs::color_dialog(),
        Expr::MenuLabelText(_) => {
            Ok(Value::Str(with_state(|st| st.last_menu_label.clone())
                .unwrap_or_default()))
        }
        Expr::AskDialog { kind, prompt, choices, .. } => {
            let p = interp.eval(prompt, env)?.to_text();
            let ch = match choices {
                Some(e) => match interp.eval(e, env)? {
                    Value::List(l) => l.borrow().iter().map(|v| v.to_text()).collect(),
                    v => vec![v.to_text()],
                },
                None => Vec::new(),
            };
            crate::dialogs::ask_dialog(kind, &p, &ch)
        }
        other => Err(err(
            format!("GUI expression not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}
