//! Blocking dialogs for the egui backend.
//!
//! Message dialogs and file/folder pickers use `rfd`. Input dialogs run a
//! small eframe window on a helper thread and block the caller until an
//! answer arrives, so SEPL code stays synchronous.

use std::sync::mpsc;
use std::time::Duration;

use eframe::egui;
use sepl_vm::value::{SeplError, Value};

use crate::err;

fn message_dialog(title: &str, text: &str,
                  buttons: rfd::MessageButtons, icon: rfd::MessageLevel) -> rfd::MessageDialogResult {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(text)
        .set_buttons(buttons)
        .set_level(icon)
        .show()
}

pub fn msg_box(kind: &str, msg: &str) {
    let (buttons, level) = match kind {
        "warning" => (rfd::MessageButtons::Ok, rfd::MessageLevel::Warning),
        "error" => (rfd::MessageButtons::Ok, rfd::MessageLevel::Error),
        _ => (rfd::MessageButtons::Ok, rfd::MessageLevel::Info),
    };
    let _ = message_dialog("SEPL", msg, buttons, level);
}

enum Answer {
    Text(String),
    Number(Option<f64>),
    None,
}

fn blocking_input(title: &str, prompt: &str, password: bool, number: bool,
                  long: bool, choices: &[String]) -> Value {
    let (tx, rx) = mpsc::channel::<Answer>();
    let title = title.to_string();
    let prompt = prompt.to_string();
    let choices: Vec<String> = choices.to_vec();
    let _handle = std::thread::spawn(move || {
        let _ = run_input_dialog(&title, &prompt, password, number, long, &choices, tx);
    });
    let answer = rx.recv_timeout(Duration::from_secs(600)).unwrap_or(Answer::None);
    match answer {
        Answer::Number(Some(f)) => {
            if f.fract() == 0.0 { Value::Int(f as i64) } else { Value::Float(f) }
        }
        Answer::Number(None) => Value::Nothing,
        Answer::Text(s) => Value::Str(s),
        Answer::None => {
            if number { Value::Nothing } else { Value::Str(String::new()) }
        }
    }
}

fn run_input_dialog(title: &str, prompt: &str, password: bool, number: bool,
                    long: bool, choices: &[String], tx: mpsc::Sender<Answer>) -> Result<(), ()> {
    struct InputApp {
        prompt: String,
        password: bool,
        number: bool,
        long: bool,
        choices: Vec<String>,
        buffer: String,
        selection: i32,
        done: Option<Answer>,
        tx: mpsc::Sender<Answer>,
    }
    impl eframe::App for InputApp {
        fn update(&mut self, ctx: &eframe::egui::Context, _f: &mut eframe::Frame) {
            let mut open = true;
            egui::Window::new(egui::RichText::new(title_of(&self.prompt)))
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(self.prompt.clone());
                    ui.add_space(6.0);
                    if !self.choices.is_empty() {
                        for (i, c) in self.choices.iter().enumerate() {
                            if ui.selectable_label(self.selection == i as i32, c.clone()).clicked() {
                                self.selection = i as i32;
                            }
                        }
                        if ui.button("OK").clicked() {
                            let pick = self.choices.get(self.selection.max(0) as usize)
                                .cloned().unwrap_or_default();
                            self.done = Some(Answer::Text(pick));
                        }
                    } else {
                        if self.long {
                            ui.add(egui::TextEdit::multiline(&mut self.buffer)
                                .desired_width(360.0).desired_rows(6)
                                .password(self.password));
                        } else {
                            let resp = ui.add(egui::TextEdit::singleline(&mut self.buffer)
                                .desired_width(360.0)
                                .password(self.password));
                            if resp.lost_focus()
                                && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                                self.done = Some(finish(&self.buffer, self.number));
                            }
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("OK").clicked() {
                                self.done = Some(finish(&self.buffer, self.number));
                            }
                            if ui.button("Cancel").clicked() {
                                self.done = Some(Answer::None);
                            }
                        });
                    }
                });
            if let Some(v) = self.done.take() {
                let _ = self.tx.send(v);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if !open {
                let _ = self.tx.send(Answer::None);
            }
        }
    }
    fn title_of(_p: &str) -> String { "SEPL".into() }
    fn finish(buffer: &str, number: bool) -> Answer {
        if number {
            Answer::Number(buffer.trim().parse::<f64>().ok())
        } else {
            Answer::Text(buffer.to_string())
        }
    }
    let app = InputApp {
        prompt: prompt.to_string(),
        password, number, long,
        choices: choices.to_vec(),
        buffer: String::new(),
        selection: 0,
        done: None,
        tx,
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([420.0, long.then_some(320.0).unwrap_or(170.0)]),
        ..Default::default()
    };
    eframe::run_native("SEPL", options, Box::new(|_cc| Ok(Box::new(app))))
        .map_err(|_| ())
}

fn ask_buttons(kind: &str) -> (rfd::MessageButtons, rfd::MessageLevel) {
    match kind {
        "question" => (rfd::MessageButtons::YesNo, rfd::MessageLevel::Info),
        "okcancel" => (rfd::MessageButtons::OkCancel, rfd::MessageLevel::Info),
        "yesnocancel" => (rfd::MessageButtons::YesNoCancel, rfd::MessageLevel::Info),
        "retrycancel" => (rfd::MessageButtons::OkCancelCustom("Retry".into(), "Cancel".into()), rfd::MessageLevel::Warning),
        "warning" => (rfd::MessageButtons::Ok, rfd::MessageLevel::Warning),
        "error" => (rfd::MessageButtons::Ok, rfd::MessageLevel::Error),
        _ => (rfd::MessageButtons::Ok, rfd::MessageLevel::Info),
    }
}

fn ask_answer(kind: &str, result: rfd::MessageDialogResult) -> Value {
    use rfd::MessageDialogResult as R;
    match kind {
        "question" => Value::Bool(matches!(result, R::Yes)),
        "okcancel" => Value::Bool(matches!(result, R::Ok)),
        "yesnocancel" => match result {
            R::Yes => Value::Str("yes".into()),
            R::No => Value::Str("no".into()),
            _ => Value::Str("cancel".into()),
        },
        "retrycancel" => match result {
            R::Ok | R::Yes | R::Custom(_) => Value::Str("retry".into()),
            _ => Value::Str("cancel".into()),
        },
        _ => Value::Nothing,
    }
}

pub fn ask_dialog(kind: &str, prompt: &str, choices: &[String]) -> Result<Value, SeplError> {
    match kind {
        "question" | "okcancel" | "yesnocancel" | "retrycancel" => {
            let (buttons, level) = ask_buttons(kind);
            let answer = message_dialog("SEPL", prompt, buttons, level);
            Ok(ask_answer(kind, answer))
        }
        "warning" | "error" | "information" => {
            let (buttons, level) = ask_buttons(kind);
            let _ = message_dialog("SEPL", prompt, buttons, level);
            Ok(Value::Nothing)
        }
        "input:text" => Ok(blocking_input("SEPL", prompt, false, false, false, &[])),
        "input:number" => Ok(blocking_input("SEPL", prompt, false, true, false, &[])),
        "password" => Ok(blocking_input("SEPL", prompt, true, false, false, &[])),
        "longtext" => Ok(blocking_input("SEPL", prompt, false, false, true, &[])),
        "choice" => Ok(blocking_input("SEPL", prompt, false, false, false, choices)),
        _ => Err(err(format!("Unknown dialog kind '{}'", kind), 0)),
    }
}


pub fn file_dialog(save: bool) -> Result<Value, SeplError> {
    let picked = if save {
        rfd::FileDialog::new().save_file()
    } else {
        rfd::FileDialog::new().pick_file()
    };
    Ok(Value::Str(picked.map(|p| p.display().to_string()).unwrap_or_default()))
}

pub fn folder_dialog() -> Result<Value, SeplError> {
    Ok(Value::Str(rfd::FileDialog::new().pick_folder()
        .map(|p| p.display().to_string()).unwrap_or_default()))
}

pub fn color_dialog() -> Result<Value, SeplError> {
    let (tx, rx) = mpsc::channel::<Option<[u8; 3]>>();
    let handle = std::thread::spawn(move || {
        struct ColorApp {
            color: [u8; 3],
            done: bool,
            tx: mpsc::Sender<Option<[u8; 3]>>,
        }
        impl eframe::App for ColorApp {
            fn update(&mut self, ctx: &eframe::egui::Context, _f: &mut eframe::Frame) {
                egui::Window::new("Pick a color")
                    .resizable(false).collapsible(false)
                    .show(ctx, |ui| {
                        let mut c = egui::Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
                        ui.color_edit_button_srgb(&mut [self.color[0], self.color[1], self.color[2]]);
                        let _ = c;
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("OK").clicked() {
                                let _ = self.tx.send(Some(self.color));
                                self.done = true;
                            }
                            if ui.button("Cancel").clicked() {
                                let _ = self.tx.send(None);
                                self.done = true;
                            }
                        });
                    });
                if self.done {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        let options = eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_title("SEPL").with_inner_size([300.0, 140.0]),
            ..Default::default()
        };
        let _ = eframe::run_native("SEPL", options, Box::new(|_cc| Ok(Box::new(ColorApp {
            color: [255, 255, 255],
            done: false,
            tx,
        }))));
    });
    let color: Option<Option<[u8; 3]>> = rx.recv_timeout(Duration::from_secs(600)).ok();
    let color = color.flatten();
    let _ = handle;
    Ok(match color {
        Some([r, g, b]) => Value::Str(format!("#{:02x}{:02x}{:02x}", r, g, b)),
        None => Value::Str(String::new()),
    })
}
