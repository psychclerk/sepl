//! SEPL command line interface.

use std::cell::RefCell;
use std::rc::Rc;

use sepl_vm::{errors, Interpreter};

fn main() {
    sepl_rrgui::install();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut debug = false;
    let mut bytecode = false;
    let mut compile_only = false;
    let mut files: Vec<String> = Vec::new();
    for a in &args {
        match a.as_str() {
            "--version" => {
                println!("SEPL {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "--jit" | "--bytecode" | "--debug" | "--compile" => {
                if a == "--debug" {
                    debug = true;
                }
                if a == "--bytecode" {
                    bytecode = true;
                }
                if a == "--compile" {
                    compile_only = true;
                    bytecode = true;
                }
            }
            _ => files.push(a.clone()),
        }
    }
    if files.is_empty() {
        eprintln!("Usage: sepl [--bytecode] [--compile] [--debug] <program.se | program.sebc>");
        std::process::exit(1);
    }
    let path = &files[0];
    let is_sebc = path.ends_with(".sebc");

    let program = if is_sebc {
        if let Some(dir) = std::path::Path::new(path).parent() {
            let _ = std::env::set_current_dir(dir);
        }
        Vec::new()
    } else {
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

        match sepl_ast::parse(&source) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("{}", e);
                errors::log_error(&e.to_string());
                std::process::exit(1);
            }
        }
    };

    let interp = std::rc::Rc::new(Interpreter::new());
    // (the main interpreter stays findable for GUI event handlers)
    sepl_vm::keep_interpreter_alive(interp.clone());
    if !is_sebc {
        let source = std::fs::read_to_string(path).unwrap_or_default();
        *interp.source_lines.borrow_mut() = source.lines().map(String::from).collect();
    }
    *interp.source_path.borrow_mut() = Some(path.clone());

    if is_sebc {
        let module = match sepl_vm::serialize::load_module(path) {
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

    if compile_only {
        let module = match sepl_vm::bytecode::compile(&program) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{}", e);
                errors::log_error(&e.to_string());
                std::process::exit(1);
            }
        };
        let out = std::path::Path::new(path).with_extension("sebc");
        match sepl_vm::serialize::save_module(&module, out.to_str().unwrap_or("out.sebc")) {
            Ok(_) => println!("Saved {}", out.display()),
            Err(e) => {
                eprintln!("{}", e);
                errors::log_error(&e.to_string());
                std::process::exit(1);
            }
        }
        return;
    }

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
