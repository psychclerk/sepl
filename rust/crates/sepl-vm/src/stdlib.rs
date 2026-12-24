//! SEPL built-in library: text, math, dates, files, folders, system.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::value::{num, Value};
use crate::{PResult, Interpreter};

type Args<'a> = &'a [Value];

fn want(args: Args, i: usize, name: &str, line: usize) -> PResult<Value> {
    args.get(i).cloned().ok_or_else(|| {
        crate::value::SeplError::runtime(format!("Missing argument for '{}'", name), line)
            .with_code("E2000", None)
    })
}

fn text(v: &Value) -> String {
    v.to_text()
}

fn number(v: &Value, line: usize) -> PResult<f64> {
    v.as_f64().ok_or_else(|| {
        crate::value::SeplError::runtime(
            format!("'{}' expects a number, got {}", "argument", v.to_text()), line)
            .with_code("E2020", None)
    })
}

pub fn call(
    interp: &Interpreter,
    name: &str,
    _node_args: &[sepl_ast::Expr],
    _kwargs: &[(String, sepl_ast::Expr)],
    _env: &mut HashMap<String, Value>,
    line: usize,
) -> PResult<Option<Value>> {
    if !is_builtin(name) {
        return Ok(None);
    }
    let mut args: Vec<Value> = Vec::new();
    for a in _node_args {
        let mut env2 = _env.clone();
        args.push(interp.eval(a, &mut env2)?);
    }
    let v = dispatch(interp, name, &args, line)?;
    Ok(Some(v))
}


fn is_builtin(name: &str) -> bool {
    match name {
        "absolute" => true,
        "round" => true,
        "minimum" => true,
        "maximum" => true,
        "squareRoot" => true,
        "clock" => true,
        "length" => true,
        "uppercase" => true,
        "lowercase" => true,
        "replace" => true,
        "contains" => true,
        "newline" => true,
        "trim" => true,
        "split" => true,
        "startsWith" => true,
        "endsWith" => true,
        "position" => true,
        "substring" => true,
        "lineAt" => true,
        "indexOf" => true,
        "first" => true,
        "last" => true,
        "count" => true,
        "today" => true,
        "currentTime" => true,
        "addDays" => true,
        "readFile" => true,
        "writeFile" => true,
        "fileExists" => true,
        "wait" => true,
        "exit" => true,
        "getEnvironment" => true,
        "listDirectory" => true,
        "makeDirectory" => true,
        "removeDirectory" => true,
        "currentDirectory" => true,
        "changeDirectory" => true,
        "copyFile" => true,
        "moveFile" => true,
        "deleteFile" => true,
        "fileSize" => true,
        "isDirectory" => true,
        "isFile" => true,
        "baseName" => true,
        "runProgram" => true,
        _ => false,
    }
}
fn dispatch(interp: &Interpreter, name: &str, args: Args, line: usize) -> PResult<Value> {
    match name {
        // ---- math ----
        "absolute" => Ok(num(number(&want(args, 0, "absolute", line)?, line)?.abs())),
        "round" => Ok(num(number(&want(args, 0, "round", line)?, line)?.round())),
        "minimum" => Ok(num(number(&want(args, 0, "minimum", line)?, line)?
            .min(number(&want(args, 1, "minimum", line)?, line)?))),
        "maximum" => Ok(num(number(&want(args, 0, "maximum", line)?, line)?
            .max(number(&want(args, 1, "maximum", line)?, line)?))),
        "squareRoot" => Ok(num(number(&want(args, 0, "squareRoot", line)?, line)?.sqrt())),
        "clock" => Ok(Value::Float(
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default().as_secs_f64())),
        // ---- text ----
        "length" => {
            let v = want(args, 0, "length", line)?;
            Ok(Value::Int(match &v {
                Value::Str(s) => s.chars().count() as i64,
                Value::List(l) => l.borrow().len() as i64,
                Value::Dict(d) => d.borrow().len() as i64,
                other => other.to_text().chars().count() as i64,
            }))
        }
        "uppercase" => Ok(Value::Str(text(&want(args, 0, "uppercase", line)?).to_uppercase())),
        "lowercase" => Ok(Value::Str(text(&want(args, 0, "lowercase", line)?).to_lowercase())),
        "replace" => Ok(Value::Str(text(&want(args, 0, "replace", line)?)
            .replace(&text(&want(args, 1, "replace", line)?), &text(&want(args, 2, "replace", line)?)))),
        "contains" => Ok(Value::Bool(text(&want(args, 0, "contains", line)?)
            .contains(&text(&want(args, 1, "contains", line)?)))),
        "newline" => Ok(Value::Str("\n".into())),
        "trim" => Ok(Value::Str(text(&want(args, 0, "trim", line)?).trim().to_string())),
        "split" => {
            let s = text(&want(args, 0, "split", line)?);
            let sep = text(&want(args, 1, "split", line)?);
            Ok(Value::list(s.split(sep.as_str()).map(|p| Value::Str(p.to_string())).collect()))
        }
        "startsWith" => Ok(Value::Bool(text(&want(args, 0, "startsWith", line)?)
            .starts_with(&text(&want(args, 1, "startsWith", line)?)))),
        "endsWith" => Ok(Value::Bool(text(&want(args, 0, "endsWith", line)?)
            .ends_with(&text(&want(args, 1, "endsWith", line)?)))),
        "position" => {
            let s = text(&want(args, 0, "position", line)?);
            let sub = text(&want(args, 1, "position", line)?);
            Ok(Value::Int(s.find(&sub).map(|i| i + 1).unwrap_or(0) as i64))
        }
        "substring" => {
            let s = text(&want(args, 0, "substring", line)?);
            let start = number(&want(args, 1, "substring", line)?, line)?.max(1.0) as usize;
            let count = number(&want(args, 2, "substring", line)?, line)?.max(0.0) as usize;
            let chars: Vec<char> = s.chars().collect();
            let end = (start - 1 + count).min(chars.len());
            let out: String = chars[(start - 1)..end].iter().collect();
            Ok(Value::Str(out))
        }
        "lineAt" => {
            let s = text(&want(args, 0, "lineAt", line)?);
            let pos = number(&want(args, 1, "lineAt", line)?, line)? as usize;
            Ok(Value::Int(s[..pos.min(s.len())].matches('\n').count() as i64 + 1))
        }
        "indexOf" => {
            let l = match want(args, 0, "indexOf", line)? {
                Value::List(l) => l,
                other => return Err(crate::value::SeplError::runtime(
                    format!("indexOf expects a list, got {}", other.to_text()), line)
                    .with_code("E2020", None)),
            };
            let v = want(args, 1, "indexOf", line)?;
            let lb = l.borrow();
            Ok(Value::Int(lb.iter().position(|x| crate::values_eq_pub(x, &v))
                .map(|i| i as i64 + 1).unwrap_or(0)))
        }
        "first" => {
            match want(args, 0, "first", line)? {
                Value::List(l) => {
                    let lb = l.borrow();
                    lb.first().cloned().ok_or_else(|| {
                        crate::value::SeplError::runtime("The list is empty", line)
                            .with_code("E2100", None)
                    })
                }
                other => Err(crate::value::SeplError::runtime(
                    format!("first expects a list, got {}", other.to_text()), line)
                    .with_code("E2020", None)),
            }
        }
        "last" => {
            match want(args, 0, "last", line)? {
                Value::List(l) => {
                    let lb = l.borrow();
                    lb.last().cloned().ok_or_else(|| {
                        crate::value::SeplError::runtime("The list is empty", line)
                            .with_code("E2100", None)
                    })
                }
                other => Err(crate::value::SeplError::runtime(
                    format!("last expects a list, got {}", other.to_text()), line)
                    .with_code("E2020", None)),
            }
        }
        "count" => {
            let v = want(args, 0, "count", line)?;
            Ok(Value::Int(match v {
                Value::List(l) => l.borrow().len() as i64,
                Value::Dict(d) => d.borrow().len() as i64,
                Value::Str(s) => s.chars().count() as i64,
                _ => 0,
            }))
        }
        // ---- dates ----
        "today" => Ok(Value::Str(chrono::Local::now().format("%Y-%m-%d").to_string())),
        "currentTime" => Ok(Value::Str(chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string())),
        "addDays" => {
            let d = text(&want(args, 0, "addDays", line)?);
            let n = number(&want(args, 1, "addDays", line)?, line)? as i64;
            let date = chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|_| {
                crate::value::SeplError::runtime(
                    format!("'{}' is not a date (YYYY-MM-DD)", d), line)
                    .with_code("E2020", None)
            })?;
            let out = date + chrono::Duration::days(n);
            Ok(Value::Str(out.format("%Y-%m-%d").to_string()))
        }
        // ---- files ----
        "readFile" => {
            let p = text(&want(args, 0, "readFile", line)?);
            std::fs::read_to_string(&p).map(Value::Str).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot read '{}': {}", p, e), line)
            })
        }
        "writeFile" => {
            let p = text(&want(args, 0, "writeFile", line)?);
            let c = text(&want(args, 1, "writeFile", line)?);
            std::fs::write(&p, c).map(|_| Value::Nothing).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot write '{}': {}", p, e), line)
            })
        }
        "fileExists" => Ok(Value::Bool(std::path::Path::new(&text(&want(args, 0, "fileExists", line)?)).exists())),
        // ---- system ----
        "wait" => {
            let secs = number(&want(args, 0, "wait", line)?, line)?;
            std::thread::sleep(std::time::Duration::from_secs_f64(secs.max(0.0)));
            Ok(Value::Nothing)
        }
        "exit" => std::process::exit(0),
        "getEnvironment" => {
            let name = text(&want(args, 0, "getEnvironment", line)?);
            Ok(Value::Str(std::env::var(&name).unwrap_or_default()))
        }
        // ---- folders ----
        "listDirectory" => {
            let p = text(&want(args, 0, "listDirectory", line)?);
            let mut out = Vec::new();
            let rd = std::fs::read_dir(&p).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot list '{}': {}", p, e), line)
            })?;
            for entry in rd.flatten() {
                out.push(Value::Str(entry.file_name().to_string_lossy().to_string()));
            }
            out.sort_by(|a, b| a.to_text().cmp(&b.to_text()));
            Ok(Value::list(out))
        }
        "makeDirectory" => {
            let p = text(&want(args, 0, "makeDirectory", line)?);
            std::fs::create_dir_all(&p).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot create '{}': {}", p, e), line)
            })?;
            Ok(Value::Nothing)
        }
        "removeDirectory" => {
            let p = text(&want(args, 0, "removeDirectory", line)?);
            std::fs::remove_dir_all(&p).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot remove '{}': {}", p, e), line)
            })?;
            Ok(Value::Nothing)
        }
        "currentDirectory" => Ok(Value::Str(
            std::env::current_dir().unwrap_or_default().to_string_lossy().to_string())),
        "changeDirectory" => {
            let p = text(&want(args, 0, "changeDirectory", line)?);
            std::env::set_current_dir(&p).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot change to '{}': {}", p, e), line)
            })?;
            Ok(Value::Nothing)
        }
        "copyFile" => {
            let a = text(&want(args, 0, "copyFile", line)?);
            let b = text(&want(args, 1, "copyFile", line)?);
            std::fs::copy(&a, &b).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot copy '{}': {}", a, e), line)
            })?;
            Ok(Value::Nothing)
        }
        "moveFile" => {
            let a = text(&want(args, 0, "moveFile", line)?);
            let b = text(&want(args, 1, "moveFile", line)?);
            std::fs::rename(&a, &b).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot move '{}': {}", a, e), line)
            })?;
            Ok(Value::Nothing)
        }
        "deleteFile" => {
            let p = text(&want(args, 0, "deleteFile", line)?);
            let _ = std::fs::remove_file(&p);
            Ok(Value::Nothing)
        }
        "fileSize" => {
            let p = text(&want(args, 0, "fileSize", line)?);
            let meta = std::fs::metadata(&p).map_err(|e| {
                crate::value::SeplError::runtime(format!("Cannot size '{}': {}", p, e), line)
            })?;
            Ok(Value::Int(meta.len() as i64))
        }
        "isDirectory" => Ok(Value::Bool(
            std::path::Path::new(&text(&want(args, 0, "isDirectory", line)?)).is_dir())),
        "isFile" => Ok(Value::Bool(
            std::path::Path::new(&text(&want(args, 0, "isFile", line)?)).is_file())),
        "baseName" => {
            let p = text(&want(args, 0, "baseName", line)?);
            Ok(Value::Str(std::path::Path::new(&p)
                .file_name().and_then(|s| s.to_str()).unwrap_or(&p).to_string()))
        }
        // ---- run other programs ----
        "runProgram" => {
            let p = text(&want(args, 0, "runProgram", line)?);
            interp.run_program(&p, line)?;
            Ok(Value::Nothing)
        }
        "runJIT" | "runBytecode" => {
            let p = text(&want(args, 0, "runJIT", line)?);
            interp.run_program(&p, line)?;
            Ok(Value::Nothing)
        }
        _ => Err(crate::value::SeplError::runtime("__unhandled_builtin__", line)
            .with_code("__unhandled__", None)), // the VM falls through to user tasks
    }
}

impl Interpreter {
    /// Run another SEPL file in-process with a fresh interpreter; the child
    /// inherits this interpreter's stdout/stdin and cannot touch our windows.
    pub fn run_program(&self, path: &str, line: usize) -> PResult<()> {
        let source = std::fs::read_to_string(path).map_err(|_| {
            crate::value::SeplError::runtime(format!("Program '{}' not found", path), line)
                .with_code("E2001", Some("Check the path (it is relative to this program's folder)"))
        })?;
        let program = sepl_ast::parse(&source).map_err(crate::ast_err)?;
        let child = Interpreter {
            globals: self.globals.clone(),
            tasks: RefCell::new(HashMap::new()),
            classes: RefCell::new(HashMap::new()),
            constants: RefCell::new(HashMap::new()),
            sepl_modules: RefCell::new(HashMap::new()),
            databases: RefCell::new(HashMap::new()),
            current_db: RefCell::new(None),
            source_lines: RefCell::new(source.lines().map(String::from).collect()),
            task_stack: RefCell::new(Vec::new()),
            return_slot: RefCell::new(None),
            scope_depth: std::cell::Cell::new(0),
            stdout_fn: Box::new(child_out(self)),
            stdin_fn: Box::new(child_in(self)),
            source_path: RefCell::new(Some(path.to_string())),
            id: std::cell::Cell::new(0),
            #[cfg(feature = "bridge")]
            bridge: self.bridge.clone(),
        };
        let child = Rc::new(child);
        crate::keep_interpreter_alive(child.clone());
        child.run(&program)?;
        Ok(())
    }
}

fn child_out(parent: &Interpreter) -> Box<dyn Fn(&str)> {
    let sink = parent.stdout_clone();
    Box::new(move |s: &str| (sink)(s))
}

fn child_in(parent: &Interpreter) -> Box<dyn Fn() -> String> {
    let input = parent.stdin_clone();
    Box::new(move || input())
}
