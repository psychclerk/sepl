//! Blocking dialogs for the FLTK backend (native, synchronous).

use fltk::dialog;
use sepl_vm::value::{SeplError, Value};
use sepl_vm::Interpreter;

use crate::{err, display_available};

pub fn msg_box(kind: &str, msg: &str, interp: &Interpreter) {
    if !display_available() {
        (interp.stdout_fn)(&format!("{}\n", msg));
        return;
    }
    match kind {
        "warning" | "error" => dialog::alert_default(msg),
        _ => dialog::message_default(msg),
    }
}

pub fn ask_dialog(kind: &str, prompt: &str, choices: &[String]) -> Result<Value, SeplError> {
    if !display_available() {
        return Ok(Value::Str(String::new()));
    }
    match kind {
        "question" => {
            Ok(Value::Bool(dialog::choice2_default(prompt, "yes", "no", "") == Some(0)))
        }
        "okcancel" => {
            Ok(Value::Bool(dialog::choice2_default(prompt, "OK", "Cancel", "") == Some(0)))
        }
        "yesnocancel" => {
            Ok(Value::Str(match dialog::choice2_default(prompt, "yes", "no", "cancel") {
                Some(0) => "yes".to_string(),
                Some(1) => "no".to_string(),
                _ => "cancel".to_string(),
            }))
        }
        "retrycancel" => {
            Ok(Value::Str(match dialog::choice2_default(prompt, "retry", "cancel", "") {
                Some(0) => "retry".to_string(),
                _ => "cancel".to_string(),
            }))
        }
        "warning" | "error" => {
            dialog::alert_default(prompt);
            Ok(Value::Nothing)
        }
        "information" => {
            dialog::message_default(prompt);
            Ok(Value::Nothing)
        }
        "input:text" => {
            Ok(Value::Str(dialog::input_default(prompt, "").unwrap_or_default()))
        }
        "input:number" => {
            let raw = dialog::input_default(prompt, "").unwrap_or_default();
            Ok(match raw.trim().parse::<f64>() {
                Ok(f) if f.fract() == 0.0 => Value::Int(f as i64),
                Ok(f) => Value::Float(f),
                Err(_) => Value::Nothing,
            })
        }
        "password" => {
            Ok(Value::Str(dialog::password_default(prompt, "").unwrap_or_default()))
        }
        "longtext" => {
            // FLTK has no built-in multi-line prompt; use the single-line one.
            Ok(Value::Str(dialog::input_default(prompt, "").unwrap_or_default()))
        }
        "choice" => {
            if choices.is_empty() {
                return Ok(Value::Str(String::new()));
            }
            let b0 = choices.first().map(|s| s.as_str()).unwrap_or("");
            let b1 = choices.get(1).map(|s| s.as_str()).unwrap_or("");
            let b2 = choices.get(2).map(|s| s.as_str()).unwrap_or("");
            let picked = dialog::choice2_default(prompt, b0, b1, b2).unwrap_or(-1);
            let idx = picked.clamp(0, (choices.len() - 1).min(2) as i32) as usize;
            Ok(Value::Str(choices.get(idx).cloned().unwrap_or_default()))
        }
        _ => Err(err(format!("Unknown dialog kind '{}'", kind), 0)),
    }
}

pub fn file_dialog(save: bool) -> Result<Value, SeplError> {
    if !display_available() {
        return Ok(Value::Str(String::new()));
    }
    let mut dlg = fltk::dialog::FileDialog::new(if save {
        fltk::dialog::FileDialogType::BrowseSaveFile
    } else {
        fltk::dialog::FileDialogType::BrowseFile
    });
    dlg.show();
    let name = dlg.filename();
    if name.as_os_str().is_empty() {
        Ok(Value::Str(String::new()))
    } else {
        Ok(Value::Str(name.display().to_string()))
    }
}

pub fn folder_dialog() -> Result<Value, SeplError> {
    if !display_available() {
        return Ok(Value::Str(String::new()));
    }
    let mut dlg = fltk::dialog::FileDialog::new(fltk::dialog::FileDialogType::BrowseDir);
    dlg.show();
    let name = dlg.filename();
    if name.as_os_str().is_empty() {
        Ok(Value::Str(String::new()))
    } else {
        Ok(Value::Str(name.display().to_string()))
    }
}

pub fn color_dialog() -> Result<Value, SeplError> {
    if !display_available() {
        return Ok(Value::Str(String::new()));
    }
    match dialog::color_chooser("Pick a color", dialog::ColorMode::Rgb) {
        Some((r, g, b)) => Ok(Value::Str(format!("#{:02x}{:02x}{:02x}", r, g, b))),
        None => Ok(Value::Str(String::new())),
    }
}
