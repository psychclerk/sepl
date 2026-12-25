//! Property setting/reading, menu-bar rendering and GUI expressions.


use fltk::prelude::*;

use sepl_ast::Expr;
use sepl_vm::{PResult, Interpreter};
use sepl_vm::value::Value;

use crate::{err, dialogs, Layout, Vars, Widget, FltkHost};

// ---------------------------------------------------------------------------
// window/control properties
// ---------------------------------------------------------------------------

pub fn set_window_prop(host: &FltkHost, interp: &Interpreter, window: &str, prop: &str,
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
        "title" => {
            w.title = v.to_text();
            w.win.set_label(&w.title);
        }
        "size" => {
            let (wd, ht) = pair(&v, (800.0, 600.0));
            w.win.resize(w.win.x(), w.win.y(), wd as i32, ht as i32);
        }
        "position" => {
            let (x, y) = pair(&v, (0.0, 0.0));
            w.win.set_pos(x as i32, y as i32);
        }
        "background" => {
            let c = color_from_value(&v, line)?;
            w.win.set_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2]));
        }
        _ => return Err(err(format!("Unknown window property '{}'", prop), line)),
    }
    w.win.redraw();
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
        other => {
            let n = other.as_f64().unwrap_or(d.0);
            (n, d.1)
        }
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

pub fn set_prop(host: &FltkHost, interp: &Interpreter, control: &str, prop: &str,
                value: &Expr, env: &mut Vars, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let v = interp.eval(value, env)?;
    let mut st = host.state.borrow_mut();
    if let Some(w) = st.windows.get_mut(&key) {
        match prop {
            "background" => {
                let c = color_from_value(&v, line)?;
                w.win.set_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2]));
            }
            "title" => {
                w.title = v.to_text();
                w.win.set_label(&w.title);
            }
            _ => return Err(err(
                format!("Unknown property '{}' for window '{}'", prop, control), line)),
        }
        w.win.redraw();
        return Ok(Value::Nothing);
    }
    if let Some(boxes) = st.statusbars.get_mut(&key) {
        if prop == "text" {
            if let Some(b) = boxes.first_mut() { b.set_label(&v.to_text()); }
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
            if let Some(b) = boxes.get_mut(idx.saturating_sub(1)) {
                b.set_label(&text_v);
            }
            return Ok(Value::Nothing);
        }
    }
    if let Some(lay) = st.layouts.get_mut(&key) {
        match prop {
            "width" | "height" => {
                let n = v.as_f64().unwrap_or(0.0) as i32;
                match lay {
                    Layout::Pack(p) => {
                        let mut p = p.clone();
                        let (x, y, w, h) = (p.x(), p.y(), p.w(), p.h());
                        p.resize(x, y,
                            if prop == "width" { n } else { w },
                            if prop == "height" { n } else { h });
                        if let Some(Layout::Pack(p2)) = st.layouts.get_mut(&key) {
                            *p2 = p;
                        }
                    }
                    Layout::Group(g) => {
                        let mut g = g.clone();
                        let (x, y, w, h) = (g.x(), g.y(), g.w(), g.h());
                        g.resize(x, y,
                            if prop == "width" { n } else { w },
                            if prop == "height" { n } else { h });
                        if let Some(Layout::Group(g2)) = st.layouts.get_mut(&key) {
                            *g2 = g;
                        }
                    }
                    Layout::Tabs(_) => {}
                }
                return Ok(Value::Nothing);
            }
            "background" => return Ok(Value::Nothing),
            _ => return Err(err(
                format!("Unknown property '{}' for layout '{}'", prop, control), line)),
        }
    }
    if let Some(prefix) = prop.strip_prefix("columnwidth:") {
        let cols = st.list_columns.get(&key).cloned().unwrap_or_default();
        let idx = cols.iter().position(|c| *c == prefix);
        let width = v.as_f64().unwrap_or(120.0) as i32;
        if let (Some(i), Some(Widget::ListView(b))) = (idx, st.widgets.get_mut(&key)) {
            let mut widths: Vec<i32> = vec![120; cols.len().max(1)];
            if cols.len() >= 1 {
                widths[cols.len() - 1] = -1;
            }
            if i < widths.len() {
                widths[i] = width;
            }
            b.set_column_widths(&widths);
        }
        return Ok(Value::Nothing);
    }
    if prop == "gridlines" {
        return Ok(Value::Nothing);
    }
    let w = st.widgets.get_mut(&key)
        .ok_or_else(|| err(format!("No control named '{}'", control), line))?;
    match prop {
        "text" | "caption" | "label" => match w {
            Widget::Input(i) => i.set_value(&v.to_text()),
            Widget::Multiline(i) => i.set_value(&v.to_text()),
            Widget::Button(i) => i.set_label(&v.to_text()),
            Widget::Check(i) => i.set_label(&v.to_text()),
            Widget::Label(i) => i.set_label(&v.to_text()),
            Widget::Help(i) => i.set_value(&v.to_text()),
            _ => {}
        },
        "value" => match w {
            Widget::Check(i) => i.set_checked(matches!(v, Value::Bool(true))),
            Widget::Slider(i) => i.set_value(v.as_f64().unwrap_or(0.0)),
            Widget::Spinner(i) => i.set_value(v.as_f64().unwrap_or(0.0)),
            Widget::Progress(i) => i.set_value(v.as_f64().unwrap_or(0.0)),
            Widget::Choice(i) => select_choice(i, &v.to_text()),
            Widget::List(i) => select_browser(i, &v.to_text()),
            Widget::Input(i) => i.set_value(&v.to_text()),
            Widget::Multiline(i) => i.set_value(&v.to_text()),
            _ => {}
        },
        "items" => {
            let items: Vec<String> = match &v {
                Value::List(l) => l.borrow().iter().map(|x| x.to_text()).collect(),
                other => vec![other.to_text()],
            };
            match w {
                Widget::Choice(c) => {
                    c.clear();
                    for it in &items {
                        let _ = c.add(it, fltk::enums::Shortcut::None,
                            fltk::menu::MenuFlag::Normal, |_| {});
                    }
                    if !items.is_empty() {
                        c.set_value(0);
                    }
                }
                Widget::List(b) => {
                    b.clear();
                    for it in &items {
                        b.add(it);
                    }
                }
                _ => {}
            }
        }
        "selection" => {
            let t = v.to_text();
            if let Widget::Choice(c) = w {
                select_choice(c, &t);
            }
        }
        "font" | "theme" | "language" => {}
        "background" => {
            let c = color_from_value(&v, line)?;
            match w {
                Widget::Input(i) => i.set_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                Widget::Multiline(i) => i.set_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                Widget::Label(i) => i.set_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                _ => {}
            }
        }
        "color" => {
            let c = color_from_value(&v, line)?;
            match w {
                Widget::Label(i) => i.set_label_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                Widget::Button(i) => i.set_label_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                Widget::Check(i) => i.set_label_color(fltk::enums::Color::from_rgb(c[0], c[1], c[2])),
                _ => {}
            }
        }
        "image" | "picture" => {
            if let Widget::Image(f) = w {
                let path = v.to_text();
                if !path.is_empty() {
                    if let Ok(img) = fltk::image::SharedImage::load(&path) {
                        f.set_image(Some(img));
                    }
                }
            }
        }
        _ => return Err(err(
            format!("Unknown property '{}' for '{}'", prop, control), line)),
    }
    Ok(Value::Nothing)
}

fn select_browser(b: &mut fltk::browser::Browser, t: &str) {
    for n in 1..=b.size() {
        if b.text(n).as_deref() == Some(t) {
            b.select(n);
            return;
        }
    }
}

fn select_choice(c: &mut fltk::menu::Choice, t: &str) {
    for n in 0..256 {
        match c.text(n) {
            Some(txt) if txt == t => {
                c.set_value(n);
                return;
            }
            None => break,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// reads
// ---------------------------------------------------------------------------

pub fn read_widget(host: &FltkHost, control: &str, what: &str, line: usize) -> PResult<Value> {
    let key = control.to_ascii_lowercase();
    let st = host.state.borrow();
    if let Some(boxes) = st.statusbars.get(&key) {
        return Ok(Value::Str(
            boxes.first().map(|b| b.label()).unwrap_or_default()));
    }
    let w = st.widgets.get(&key)
        .ok_or_else(|| err(format!("No control named '{}'", control), line))?;
    match what {
        "text" => Ok(Value::Str(widget_text(w))),
        "value" => Ok(match w {
            Widget::Check(i) => Value::Bool(i.is_checked()),
            Widget::Slider(i) => Value::Int(i.value() as i64),
            Widget::Spinner(i) => Value::Int(i.value() as i64),
            Widget::Progress(i) => Value::Int(i.value() as i64),
            Widget::Choice(i) => choice_text(i),
            Widget::List(i) => {
                let idx = i.value();
                if idx < 1 {
                    Value::Str(String::new())
                } else {
                    Value::Str(i.text(idx).unwrap_or_default())
                }
            }
            Widget::Tree(i) => {
                Value::Str(i.get_selected_items().and_then(|v| {
                    v.first().and_then(|p| p.label())
                }).unwrap_or_default())
            }
            other => Value::Str(widget_text(other)),
        }),
        "selection" => Ok(match w {
            Widget::Choice(i) => choice_text(i),
            Widget::Input(i) => Value::Str(selected_text(&i.value(), i.position(), i.mark())),
            Widget::Multiline(i) => Value::Str(selected_text(&i.value(), i.position(), i.mark())),
            _ => Value::Str(widget_text(w)),
        }),
        "caretline" => Ok(Value::Int(match w {
            Widget::Input(i) => caret_line(&i.value(), i.position()),
            Widget::Multiline(i) => caret_line(&i.value(), i.position()),
            _ => 1,
        })),
        "caretcolumn" => Ok(Value::Int(match w {
            Widget::Input(i) => caret_column(&i.value(), i.position()),
            Widget::Multiline(i) => caret_column(&i.value(), i.position()),
            _ => 1,
        })),
        _ => Err(err(format!("Cannot read '{}' from '{}'", what, control), line)),
    }
}

fn choice_text(c: &fltk::menu::Choice) -> Value {
    let idx = c.value();
    if idx < 0 {
        Value::Str(String::new())
    } else {
        Value::Str(c.text(idx).unwrap_or_default())
    }
}

fn widget_text(w: &Widget) -> String {
    match w {
        Widget::Input(i) => i.value(),
        Widget::Multiline(i) => i.value(),
        Widget::Button(i) => i.label(),
        Widget::Check(i) => i.label(),
        Widget::Label(i) => i.label(),
        Widget::Help(i) => i.value().unwrap_or_default(),
        _ => String::new(),
    }
}

fn selected_text(s: &str, a: i32, b: i32) -> String {
    if a == b || a < 0 || b < 0 {
        return String::new();
    }
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    let chars: Vec<char> = s.chars().collect();
    let lo = (lo as usize).min(chars.len());
    let hi = (hi as usize).min(chars.len());
    chars[lo..hi].iter().collect()
}

fn caret_line(s: &str, pos: i32) -> i64 {
    let pos = (pos.max(0) as usize).min(s.len());
    s[..pos].matches('\n').count() as i64 + 1
}

fn caret_column(s: &str, pos: i32) -> i64 {
    let pos = (pos.max(0) as usize).min(s.len());
    let start = s[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    (s[start..pos].chars().count() + 1) as i64
}

// ---------------------------------------------------------------------------
// menu bar (model -> FLTK)
// ---------------------------------------------------------------------------

pub fn rebuild_menu_bar(host: &FltkHost, win: &str, line: usize) -> PResult<Value> {
    let wkey = win.to_ascii_lowercase();
    let model: Vec<(String, Vec<crate::MenuEntry>)> = {
        let st = host.state.borrow();
        st.menus.iter().filter(|m| m.window.to_ascii_lowercase() == wkey)
            .map(|m| (m.label.clone(), m.items.clone()))
            .collect()
    };
    let tx = host.tx;
    let mut st = host.state.borrow_mut();
    let wst = st.windows.get_mut(&wkey)
        .ok_or_else(|| err(format!("No window named '{}'", win), line))?;
    let ww = wst.win.w();
    let cursor_shift = wst.menu_bar.is_none();
    let mut bar = match &wst.menu_bar {
        Some(b) => {
            let mut b = b.clone();
            b.clear();
            b
        }
        None => {
            let b = fltk::menu::MenuBar::new(0, 0, ww, 25, "");
            wst.menu_bar = Some(b.clone());
            b
        }
    };
    for (label, items) in &model {
        add_menu_entries(&mut bar, label, items, tx);
    }
    if cursor_shift {
        wst.cursor_y = 30;
    }
    wst.win.redraw();
    Ok(Value::Nothing)
}

fn add_menu_entries(bar: &mut fltk::menu::MenuBar, path: &str,
                    items: &[crate::MenuEntry], tx: fltk::app::Sender<crate::SeplEvent>) {
    use crate::MenuEntry;
    for e in items {
        match e {
            MenuEntry::Separator => {
                let _ = bar.add(&format!("{}/{}", path, "$separator"),
                    fltk::enums::Shortcut::None, fltk::menu::MenuFlag::Normal, |_| {});
            }
            MenuEntry::Item { label, id } => {
                let mid = *id;
                let ev = crate::SeplEvent {
                    widget: String::new(), event: String::new(), menu_id: mid,
                };
                let _ = bar.add(&format!("{}/{}", path, label),
                    fltk::enums::Shortcut::None, fltk::menu::MenuFlag::Normal,
                    move |_| tx.send(ev.clone()));
            }
            MenuEntry::Submenu { label, items: sub, .. } => {
                for se in sub {
                    match se {
                        MenuEntry::Separator => {
                            let _ = bar.add(&format!("{}/{}/$separator", path, label),
                                fltk::enums::Shortcut::None, fltk::menu::MenuFlag::Normal,
                                |_| {});
                        }
                        MenuEntry::Item { label: il, id: iid } => {
                            let mid = *iid;
                            let ev = crate::SeplEvent {
                                widget: String::new(), event: String::new(), menu_id: mid,
                            };
                            let _ = bar.add(&format!("{}/{}/{}", path, label, il),
                                fltk::enums::Shortcut::None, fltk::menu::MenuFlag::Normal,
                                move |_| tx.send(ev.clone()));
                        }
                        MenuEntry::Submenu { .. } => {}
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// GUI expressions
// ---------------------------------------------------------------------------

/// Resolve a control name: variables holding a widget name are followed
/// (mirrors sepl.py's `_resolve_widget_name`).
fn resolve_control(host: &FltkHost, control: &str, env: &Vars,
                   interp: &Interpreter) -> String {
    let key = control.to_ascii_lowercase();
    {
        let st = host.state.borrow();
        if st.widgets.contains_key(&key) || st.statusbars.contains_key(&key) {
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
        let st = host.state.borrow();
        if st.widgets.contains_key(&tk) || st.statusbars.contains_key(&tk) {
            return tk;
        }
    }
    key
}

pub fn eval_gui(host: &FltkHost, interp: &Interpreter, node: &Expr, env: &mut Vars)
    -> PResult<Value> {
    match node {
        Expr::TextIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "text", *line)
        }
        Expr::ValueIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "value", *line)
        }
        Expr::SelectionIn { control, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c, "selection", *line)
        }
        Expr::CaretIn { control, part, line } => {
            let c = resolve_control(host, control, env, interp);
            read_widget(host, &c,
                if part == "column" { "caretcolumn" } else { "caretline" }, *line)
        }
        Expr::FileOpenDialog(_) => dialogs::file_dialog(false),
        Expr::FileSaveDialog(_) => dialogs::file_dialog(true),
        Expr::FolderDialog(_) => dialogs::folder_dialog(),
        Expr::ColorDialog(_) => dialogs::color_dialog(),
        Expr::MenuLabelText(_) => {
            Ok(Value::Str(host.state.borrow().last_menu_label.clone()))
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
            dialogs::ask_dialog(kind, &p, &ch)
        }
        other => Err(err(
            format!("GUI expression not handled: {:?}", std::mem::discriminant(other)), 0)),
    }
}

