//! Error formatting: [Exxxx] reports with source caret and call stack.

use crate::{Interpreter, SeplError};

pub fn format_report(err: &SeplError, source_lines: &[String]) -> String {
    let mut out = String::new();
    out.push_str(&format!("[{}] SEPL Error: {}\n", err.code, err.message));
    if err.line > 0 {
        out.push_str(&format!("  Line: {}\n", err.line));
    }
    if err.col > 0 {
        out.push_str(&format!("  Column: {}\n", err.col));
    }
    if let Some(c) = &err.correction {
        out.push_str(&format!("  Expected: {}\n", c));
    }
    if err.line > 0 && !source_lines.is_empty() {
        let lo = err.line.saturating_sub(1).max(1);
        let hi = (err.line + 1).min(source_lines.len());
        let width = hi.to_string().len().max(err.line.to_string().len());
        out.push_str("  Source:\n");
        for n in lo..=hi {
            let text = source_lines.get(n - 1)
                .map(|s| s.trim_end_matches('\r').to_string())
                .unwrap_or_default();
            let marker = if n == err.line { ">" } else { " " };
            out.push_str(&format!("  {} {:>width$} | {}\n", marker, n, text, width = width));
            if n == err.line {
                let col = err.col.max(1);
                out.push_str(&format!(
                    "  {} {:>width$} | {}^\n",
                    " ", " ", " ".repeat(col - 1), width = width));
            }
        }
    }
    if !err.call_stack.is_empty() {
        out.push_str("  Call stack:\n");
        for (name, line) in err.call_stack.iter().rev() {
            if *line > 0 {
                out.push_str(&format!("    in task '{}' (line {})\n", name, line));
            } else {
                out.push_str(&format!("    in task '{}'\n", name));
            }
        }
    }
    out
}

pub fn log_error(text: &str) {
    use std::io::Write;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true)
        .open("errors.log") {
        let _ = writeln!(f, "[{}]\n{}\n", stamp, text);
    }
}

impl Interpreter {
    pub fn format_error(&self, err: &SeplError) -> String {
        let lines = self.source_lines.borrow();
        format_report(err, &lines)
    }
}
