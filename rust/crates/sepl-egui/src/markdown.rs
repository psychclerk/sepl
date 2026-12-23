//! Minimal markdown rendering for the egui markdown viewer widget:
//! headings, bullet lists, code blocks, bold/inline code.

use eframe::egui;

pub fn render(ui: &mut egui::Ui, source: &str) {
    let mut in_code = false;
    let mut code = String::new();
    for raw in source.lines() {
        if raw.trim_start().starts_with("```") {
            if in_code {
                ui.add(egui::Label::new(egui::RichText::new(code.trim_end())
                    .family(egui::FontFamily::Monospace)
                    .background_color(ui.visuals().faint_bg_color)));
                ui.add_space(4.0);
                code.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code.push_str(raw);
            code.push('\n');
            continue;
        }
        let trimmed = raw.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = rest.chars().take_while(|c| *c == '#').count();
            let text = rest.trim_start_matches('#').trim();
            let mut rt = egui::RichText::new(text).strong();
            rt = match level {
                1 => rt.heading(),
                2 => rt.size(19.0),
                _ => rt.size(16.0),
            };
            ui.add(egui::Label::new(rt));
            continue;
        }
        if (trimmed.starts_with("- ") || trimmed.starts_with("* "))
            && !trimmed.starts_with("**") {
            let text = &trimmed[2..];
            ui.horizontal(|ui| {
                ui.label("•");
                ui.label(rich_inline(text));
            });
            continue;
        }
        if trimmed.is_empty() {
            ui.add_space(4.0);
            continue;
        }
        ui.add(egui::Label::new(rich_inline(trimmed)));
    }
    if in_code && !code.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(code.trim_end())
            .family(egui::FontFamily::Monospace)
            .background_color(ui.visuals().faint_bg_color)));
    }
}

fn rich_inline(text: &str) -> egui::RichText {
    egui::RichText::new(strip_inline(text))
}

/// Strip `**bold**` and `` `code` `` markers (egui cannot mix styles inside a
/// single label).
fn strip_inline(text: &str) -> String {
    let mut out = String::new();
    let mut in_bold = false;
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            in_bold = !in_bold;
            i += 2;
            continue;
        }
        if chars[i] == '`' {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    let _ = in_bold;
    out
}
