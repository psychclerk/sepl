//! SEPL — standalone console runtime in Rust.
//!
//! Usage:
//!   sepl <script.se>          run a SEPL program (console language)
//!   sepl --http [port] [dir]  serve SEPL pages over plain HTTP (for trying)
//!   sepl --fcgi [port] [dir]  serve SEPL pages over FastCGI (for nginx/Apache)
//!   sepl --version            print the version

mod ast;
mod builtins;
mod hash;
mod interp;
mod interp_eval;
mod lexer;
mod parser;
mod parser_expr;
mod value;
mod web;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("SEPL console runtime (Rust)");
        eprintln!("Usage: sepl <script.se>");
        eprintln!("       sepl --http [port] [dir]");
        eprintln!("       sepl --fcgi [port] [dir]");
        eprintln!("       sepl --version");
        return ExitCode::from(2);
    }
    if args[0] == "--version" {
        println!("sepl console runtime {} (Rust)", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args[0] == "--http" || args[0] == "--fcgi" {
        let fastcgi = args[0] == "--fcgi";
        let port: u16 = args.get(1).map(|a| a.parse()).unwrap_or(Ok(if fastcgi { 9000 } else { 8080 })).unwrap_or(if fastcgi { 9000 } else { 8080 });
        let docroot = args
            .get(2)
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let result = if fastcgi {
            web::run_fcgi(port, docroot)
        } else {
            web::run_http(port, docroot)
        };
        if let Err(e) = result {
            eprintln!("SEPL cannot start the web server: {}", e);
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }
    let path = &args[0];
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => {
            eprintln!("SEPL cannot find the file '{}'", path);
            return ExitCode::from(1);
        }
    };
    let stmts = match parser::parse_source(&src) {
        Ok(s) => s,
        Err(e) => {
            println!();
            println!("SEPL cannot read that line.");
            if e.line > 0 {
                println!("  In {} on line {}", path, e.line);
            }
            println!("  {}", e.msg);
            if !e.correction.is_empty() {
                println!("  Did you mean: {}?", e.correction);
            }
            return ExitCode::from(1);
        }
    };
    let script_dir = PathBuf::from(path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut interp = interp::Interp::new(script_dir);
    match interp.run(&stmts) {
        Ok(()) => match interp.exit_code {
            Some(c) if c != 0 => ExitCode::from(c as u8),
            _ => ExitCode::SUCCESS,
        },
        Err(e) => {
            println!();
            println!("SEPL error.");
            if e.line > 0 {
                println!("  In {} on line {}", path, e.line);
            }
            println!("  {}", e.msg);
            if !e.correction.is_empty() {
                println!("  Did you mean: {}?", e.correction);
            }
            ExitCode::from(1)
        }
    }
}
