//! Blocking dialogs for the SEPL backend (the glue's kernel-drawn ones,
//! pumped until they answer, so SEPL code stays synchronous).

use std::cell::RefCell;

use sepl_vm::value::{SeplError, Value};
use sepl_vm::Interpreter;

use crate::{err, step, Rt};
use rapidr_ui_app::dialogs as rd;
use rapidr_ui_app::dialogs::Pending;
use rapidr_value::dialogs::MsgIcon;

thread_local! {
    /// The clipboard (SEPL's own; the host has none of ours).
    static CLIPBOARD: RefCell<Option<String>> =
        const { RefCell::new(None) };
}

pub fn set_clipboard(text: &str) {
    CLIPBOARD.with(|c| *c.borrow_mut() = Some(text.to_string()));
}

pub fn get_clipboard() -> Option<String> {
    CLIPBOARD.with(|c| c.borrow().clone())
}

/// Pumps until a pending dialog answers.
fn wait_dialog(pending: Pending) -> Option<rapidr_value::Value> {
    match pending {
        Pending::Done(v) => Some(v),
        Pending::Open(id) => {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(600);
            loop {
                step(Some(std::time::Duration::from_millis(16)));
                if let Some(v) = rd::finished(id) {
                    return Some(v);
                }
                if std::time::Instant::now() > deadline {
                    return None;
                }
            }
        }
    }
}

/// A dialog's answer, as a SEPL value.
fn answered(pending: Pending) -> Value {
    match wait_dialog(pending) {
        Some(rapidr_value::Value::Boolean(b)) => Value::Bool(b),
        Some(rapidr_value::Value::Integer(i)) => Value::Int(i),
        Some(rapidr_value::Value::Double(d)) => Value::Float(d),
        Some(rapidr_value::Value::String(s)) => Value::Str(s.to_string()),
        _ => {
            if true { Value::Nothing } else { Value::Nothing }
        }
    }
}

pub fn msg_box(kind: &str, msg: &str, interp: &Interpreter) {
    if !crate::display_available() {
        (interp.stdout_fn)(&format!("{}\n", msg));
        return;
    }
    let icon = match kind {
        "warning" => Some(MsgIcon::Warning),
        "error" => Some(MsgIcon::Error),
        _ => Some(MsgIcon::Information),
    };
    let pending = rd::message(Rt, "SEPL", msg, &["OK"], icon, false,
        |_| rapidr_value::v_null());
    let _ = wait_dialog(pending);
}

pub fn ask_dialog(kind: &str, prompt: &str, choices: &[String])
    -> Result<Value, SeplError> {
    if !crate::display_available() {
        return Ok(Value::Str(String::new()));
    }
    match kind {
        "question" => {
            let pending = rd::message(Rt, "SEPL", prompt, &["yes", "no"], None, false,
                |b| rapidr_value::v_bool(b == Some(0)));
            Ok(answered(pending))
        }
        "okcancel" => {
            let pending = rd::message(Rt, "SEPL", prompt, &["OK", "Cancel"], None, false,
                |b| rapidr_value::v_bool(b == Some(0)));
            Ok(answered(pending))
        }
        "yesnocancel" => {
            let pending = rd::message(Rt, "SEPL", prompt,
                &["yes", "no", "cancel"], None, false,
                |b| rapidr_value::v_str(match b {
                    Some(0) => "yes",
                    Some(1) => "no",
                    _ => "cancel",
                }));
            Ok(answered(pending))
        }
        "retrycancel" => {
            let pending = rd::message(Rt, "SEPL", prompt, &["retry", "cancel"], None, false,
                |b| rapidr_value::v_str(if b == Some(0) { "retry" }
                                        else { "cancel" }));
            Ok(answered(pending))
        }
        "warning" | "error" => {
            let icon = Some(if kind == "error" { MsgIcon::Error }
                            else { MsgIcon::Warning });
            let pending = rd::message(Rt, "SEPL", prompt, &["OK"], icon, false,
                |_| rapidr_value::v_null());
            let _ = wait_dialog(pending);
            Ok(Value::Nothing)
        }
        "information" => {
            let pending = rd::message(Rt, "SEPL", prompt, &["OK"],
                Some(MsgIcon::Information), false, |_| rapidr_value::v_null());
            let _ = wait_dialog(pending);
            Ok(Value::Nothing)
        }
        "input:text" => {
            let pending = rd::input(Rt, "SEPL", prompt, "",
                |s| rapidr_value::v_str(&s.unwrap_or_default()));
            Ok(answered(pending))
        }
        "input:number" => {
            let pending = rd::input(Rt, "SEPL", prompt, "",
                |s| match s.unwrap_or_default().trim().parse::<f64>() {
                    Ok(f) if f.fract() == 0.0 => rapidr_value::v_int(f as i64),
                    Ok(f) => rapidr_value::v_dbl(f),
                    Err(_) => rapidr_value::v_null(),
                });
            Ok(answered(pending))
        }
        "password" | "longtext" => {
            let pending = rd::input(Rt, "SEPL", prompt, "",
                |s| rapidr_value::v_str(&s.unwrap_or_default()));
            Ok(answered(pending))
        }
        "choice" => {
            if choices.is_empty() {
                return Ok(Value::Str(String::new()));
            }
            let labels: Vec<String> = choices.iter().take(3).cloned().collect();
            let ref_labels: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            let picked: Vec<String> = choices.to_vec();
            let pending = rd::message(Rt, "SEPL", prompt, &ref_labels, None, false,
                move |b| rapidr_value::v_str(&match b {
                    Some(i) => picked.get(i).cloned().unwrap_or_default(),
                    None => String::new(),
                }));
            Ok(answered(pending))
        }
        _ => Err(err(format!("Unknown dialog kind '{}'", kind), 0)),
    }
}

pub fn file_dialog(save: bool) -> Result<Value, SeplError> {
    let name = if save { "__dlg_save" } else { "__dlg_open" };
    let ctype = if save { "RSAVEDIALOG" } else { "ROPENDIALOG" };
    with_state(|st| {
        if st.comp_type_of(name).is_none() {
            st.create_component(name, ctype, "",
                vec![("visible", rapidr_value::v_bool(false))]);
        }
    });
    let pending = rd::execute(Rt, name, ctype);
    let value = wait_dialog(pending);
    let path = rapidr_value::objects::get(name, "filename")
        .map(|v| v.to_string_val())
        .unwrap_or_default();
    with_state(|st| st.remove_component(name));
    let _ = value;
    Ok(Value::Str(path))
}

pub fn folder_dialog() -> Result<Value, SeplError> {
    let name = "__dlg_folder";
    with_state(|st| {
        if st.comp_type_of(name).is_none() {
            st.create_component(name, "ROPENDIALOG", "",
                vec![("visible", rapidr_value::v_bool(false)),
                     ("pickfolder", rapidr_value::v_bool(true))]);
        }
    });
    let pending = rd::execute(Rt, name, "ROPENDIALOG");
    wait_dialog(pending);
    let path = rapidr_value::objects::get(name, "filename")
        .map(|v| v.to_string_val())
        .unwrap_or_default();
    with_state(|st| st.remove_component(name));
    Ok(Value::Str(path))
}

pub fn color_dialog() -> Result<Value, SeplError> {
    let name = "__dlg_color";
    with_state(|st| {
        if st.comp_type_of(name).is_none() {
            st.create_component(name, "RCOLORDIALOG", "",
                vec![("visible", rapidr_value::v_bool(false))]);
        }
    });
    let pending = rd::execute(Rt, name, "RCOLORDIALOG");
    wait_dialog(pending);
    let color = rapidr_value::objects::get(name, "color")
        .map(|v| v.to_i64())
        .unwrap_or(0);
    with_state(|st| st.remove_component(name));
    // BGR -> #rrggbb
    let r = (color & 0xff) as u8;
    let g = ((color >> 8) & 0xff) as u8;
    let b = ((color >> 16) & 0xff) as u8;
    Ok(Value::Str(format!("#{:02x}{:02x}{:02x}", r, g, b)))
}

use crate::with_state;
