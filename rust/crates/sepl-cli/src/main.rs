//! SEPL command line interface.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_vm::{errors, Interpreter};

fn main() {
    sepl_win::install();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut debug = false;
    let mut bytecode = false;
    let mut files: Vec<String> = Vec::new();
    for a in &args {
        match a.as_str() {
            "--jit" | "--bytecode" | "--debug" => {
                if a == "--debug" {
                    debug = true;
                }
                if a == "--bytecode" {
                    bytecode = true;
                }
            }
            _ => files.push(a.clone()),
        }
    }
    if files.is_empty() {
        eprintln!("Usage: sepl [--bytecode] [--debug] <program.se>");
        std::process::exit(1);
    }
    let path = &files[0];

    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Cannot read '{}': {}", path, e);
            std::process::exit(1);
        }
    };

    // A program's working folder is the folder the program file lives in.
    if let Some(dir) = std::path::Path::new(path).parent() {
        let _ = std::env::set_current_dir(dir);
    }

    let program = match sepl_ast::parse(&source) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{}", e);
            errors::log_error(&e.to_string());
            std::process::exit(1);
        }
    };

    let interp = Interpreter::new();
    *interp.source_lines.borrow_mut() = source.lines().map(String::from).collect();
    *interp.source_path.borrow_mut() = Some(path.clone());

    if bytecode {
        let module = match sepl_vm::bytecode::compile(&program) {

            Ok(m) => m,
            Err(e) => {
                eprintln!("{}", e);
                errors::log_error(&e.to_string());
                std::process::exit(1);
            }
        };
        match sepl_vm::bytecode::run(&interp, &module) {
            Ok(_) => return,
            Err(e) => {
                let report = interp.format_error(&e);
                eprintln!("{}", report);
                errors::log_error(&report);
                std::process::exit(1);
            }
        }
    }

    match interp.run(&program) {
        Ok(_) => {}
        Err(e) => {
            let report = interp.format_error(&e);
            eprintln!("{}", report);
            errors::log_error(&report);
            std::process::exit(1);
        }
    }
    let _ = (debug, RefCell::new(0), Rc::new(0));
}
