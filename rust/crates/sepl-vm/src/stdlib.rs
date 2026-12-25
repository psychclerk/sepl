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
        "runProgramNewCli" | "runJITNewCli" | "runProgramSilent" => true,
        "integer" | "float" | "floor" | "ceiling" | "truncate" | "clamp" => true,
        "randomInteger" | "randomDecimal" | "randomFrom" => true,
        "tostring" | "tointeger" | "tofloat" => true,
        "join" | "reverseText" | "repeated" | "leftOf" | "rightOf" => true,
        "padLeft" | "padRight" | "countOf" | "chars" | "charCode" | "character" => true,
        "titleCase" | "lines" => true,
        "sum" | "average" | "minimumOf" | "maximumOf" | "sorted" | "reversed" => true,
        "typeOf" | "isNumber" | "isText" | "isList" | "isBoolean" | "isNumeric" => true,
        "isDictionary" | "isNothing" => true,
        "weekday" | "daysBetween" | "addMonths" | "addYears" | "startOfMonth"
        | "daysInMonth" => true,
        "osName" | "homeDir" | "tempDir" | "pathJoin" | "commandArgs"
        | "openInBrowser" => true,
        _ => false,
    }
}
fn dispatch(interp: &Interpreter, name: &str, args: Args, line: usize) -> PResult<Value> {
    match name {
        // ---- math ----
        "absolute" => Ok(num(number(&want(args, 0, "absolute", line)?, line)?.abs())),
        "round" => {
            let x = number(&want(args, 0, "round", line)?, line)?;
            Ok(num(python_round(x)))
        }
        "minimum" => Ok(num(number(&want(args, 0, "minimum", line)?, line)?
            .min(number(&want(args, 1, "minimum", line)?, line)?))),
        "maximum" => Ok(num(number(&want(args, 0, "maximum", line)?, line)?
            .max(number(&want(args, 1, "maximum", line)?, line)?))),
        "squareRoot" => {
            let v = want(args, 0, "squareRoot", line)?;
            let n = match &v {
                Value::Str(s) => s.trim().parse::<f64>().map_err(|_| {
                    crate::value::SeplError::runtime(
                        format!("Cannot take the square root of {}", v.to_text()), line)
                        .with_code("E2100", Some("Use a non-negative number"))
                })?,
                other => other.as_f64().ok_or_else(|| {
                    crate::value::SeplError::runtime(
                        format!("Cannot take the square root of {}", other.to_text()), line)
                        .with_code("E2100", Some("Use a non-negative number"))
                })?,
            };
            if n < 0.0 {
                return Err(crate::value::SeplError::runtime(
                    format!("Cannot take the square root of {}", v.to_text()), line)
                    .with_code("E2100", Some("Use a non-negative number")));
            }
            Ok(num(n.sqrt()))
        }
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
        "substring" => {
            let s = text(&want(args, 0, "substring", line)?);
            let start = number(&want(args, 1, "substring", line)?, line)?.max(1.0) as usize;
            let count = number(&want(args, 2, "substring", line)?, line)?.max(0.0) as usize;
            let chars: Vec<char> = s.chars().collect();
            let from = (start - 1).min(chars.len());
            let end = (from + count).min(chars.len());
            let out: String = chars[from..end].iter().collect();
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
        // ---- run other programs in their own console / silently ----
        "runProgramNewCli" | "runJITNewCli" | "runProgramSilent" => {
            let p = text(&want(args, 0, name_of(name), line)?);
            let target = std::path::Path::new(&p).canonicalize().map_err(|_| {
                crate::value::SeplError::runtime(
                    format!("Cannot run '{}': the file does not exist", p), line)
                    .with_code("E2001", None)
            })?;
            if name == "runProgramSilent" {
                spawn_silent(&target, false, line)?;
                return Ok(Value::Nothing);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let jit = name == "runJITNewCli";
                let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("sepl"));
                let mut cmd = std::process::Command::new("cmd");
                cmd.args(["/K"]).arg(&exe);
                if jit {
                    cmd.arg("--jit");
                }
                cmd.arg(&target);
                if let Some(dir) = target.parent() {
                    cmd.current_dir(dir);
                }
                cmd.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
                cmd.spawn().map_err(|e| spawn_err(&p, e, line))?;
                return Ok(Value::Nothing);
            }
            #[cfg(not(windows))]
            {
                let _ = name;
                interp.run_program(&p, line)?;
                return Ok(Value::Nothing);
            }
        }
        // ---- math conversions and helpers ----
        "integer" | "tointeger" => to_integer(&want(args, 0, name_of(name), line)?, line),
        "float" | "tofloat" => to_float(&want(args, 0, name_of(name), line)?, line),
        "tostring" => Ok(Value::Str(text(&want(args, 0, "tostring", line)?))),
        "floor" => Ok(num(number(&want(args, 0, "floor", line)?, line)?.floor())),
        "ceiling" => Ok(num(number(&want(args, 0, "ceiling", line)?, line)?.ceil())),
        "truncate" => Ok(Value::Int(
            number(&want(args, 0, "truncate", line)?, line)?.trunc() as i64)),
        "clamp" => {
            let x = number(&want(args, 0, "clamp", line)?, line)?;
            let lo = number(&want(args, 1, "clamp", line)?, line)?;
            let hi = number(&want(args, 2, "clamp", line)?, line)?;
            Ok(num(x.max(lo.min(hi)).min(hi.max(lo))))
        }
        "randomInteger" => {
            let lo = number(&want(args, 0, "randomInteger", line)?, line)? as i64;
            let hi = number(&want(args, 1, "randomInteger", line)?, line)? as i64;
            let (lo, hi) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            Ok(Value::Int(lo + (rand_u64() % (hi - lo + 1).max(1) as u64) as i64))
        }
        "randomDecimal" => {
            Ok(Value::Float((rand_u64() % 1_000_000) as f64 / 1_000_000.0))
        }
        "randomFrom" => {
            match want(args, 0, "randomFrom", line)? {
                Value::List(l) => {
                    let lb = l.borrow();
                    if lb.is_empty() {
                        return Err(crate::value::SeplError::runtime(
                            "randomFrom of an empty list", line).with_code("E2100", None));
                    }
                    let idx = (rand_u64() % lb.len() as u64) as usize;
                    Ok(lb[idx].clone())
                }
                other => Err(crate::value::SeplError::runtime(
                    format!("randomFrom expects a list, got {}", other.to_text()), line)
                    .with_code("E2020", None)),
            }
        }
        // ---- text helpers ----
        "join" => {
            let l = match want(args, 0, "join", line)? {
                Value::List(l) => l,
                other => return Err(crate::value::SeplError::runtime(
                    format!("join expects a list, got {}", other.to_text()), line)
                    .with_code("E2020", None)),
            };
            let sep = text(&want(args, 1, "join", line)?);
            let lb = l.borrow();
            let parts: Vec<String> = lb.iter().map(|v| v.to_text()).collect();
            Ok(Value::Str(parts.join(&sep)))
        }
        "reverseText" => Ok(Value::Str(
            text(&want(args, 0, "reverseText", line)?).chars().rev().collect())),
        "repeated" => {
            let s = text(&want(args, 0, "repeated", line)?);
            let n = number(&want(args, 1, "repeated", line)?, line)?.max(0.0) as usize;
            Ok(Value::Str(s.repeat(n)))
        }
        "leftOf" => {
            let s = text(&want(args, 0, "leftOf", line)?);
            let sub = text(&want(args, 1, "leftOf", line)?);
            Ok(Value::Str(match s.find(&sub) {
                Some(i) => s[..i].to_string(),
                None => String::new(),
            }))
        }
        "rightOf" => {
            let s = text(&want(args, 0, "rightOf", line)?);
            let sub = text(&want(args, 1, "rightOf", line)?);
            Ok(Value::Str(match s.find(&sub) {
                Some(i) => s[i + sub.len()..].to_string(),
                None => String::new(),
            }))
        }
        "padLeft" => {
            let s = text(&want(args, 0, "padLeft", line)?);
            let n = number(&want(args, 1, "padLeft", line)?, line)?.max(0.0) as usize;
            let ch = pad_char(&args, 2, line)?;
            Ok(Value::Str(pad_str(&s, n, &ch, true)))
        }
        "padRight" => {
            let s = text(&want(args, 0, "padRight", line)?);
            let n = number(&want(args, 1, "padRight", line)?, line)?.max(0.0) as usize;
            let ch = pad_char(&args, 2, line)?;
            Ok(Value::Str(pad_str(&s, n, &ch, false)))
        }
        "countOf" => {
            let s = text(&want(args, 0, "countOf", line)?);
            let sub = text(&want(args, 1, "countOf", line)?);
            if sub.is_empty() {
                return Err(crate::value::SeplError::runtime(
                    "countOf needs a non-empty search text", line).with_code("E2100", None));
            }
            Ok(Value::Int(s.matches(&sub).count() as i64))
        }
        "chars" => {
            let s = text(&want(args, 0, "chars", line)?);
            Ok(Value::list(s.chars().map(|c| Value::Str(c.to_string())).collect()))
        }
        "charCode" => {
            let s = text(&want(args, 0, "charCode", line)?);
            match s.chars().next() {
                Some(c) => Ok(Value::Int(c as i64)),
                None => Err(crate::value::SeplError::runtime(
                    "charCode() needs a non-empty text", line)
                    .with_code("E2100", Some("Give one character, e.g. charCode(\"A\")"))),
            }
        }
        "character" => {
            let n = number(&want(args, 0, "character", line)?, line)? as u32;
            match char::from_u32(n) {
                Some(c) => Ok(Value::Str(c.to_string())),
                None => Err(crate::value::SeplError::runtime(
                    format!("'{}' is not a valid character code", n), line)
                    .with_code("E2100", None)),
            }
        }
        "titleCase" => {
            let s = text(&want(args, 0, "titleCase", line)?);
            let out = s.split_whitespace().map(|w| {
                let mut cs = w.chars();
                match cs.next() {
                    Some(c) => c.to_uppercase().collect::<String>()
                        + &cs.as_str().to_lowercase(),
                    None => String::new(),
                }
            }).collect::<Vec<String>>().join(" ");
            Ok(Value::Str(out))
        }
        "lines" => {
            let s = text(&want(args, 0, "lines", line)?);
            Ok(Value::list(s.split('\n').map(|p| Value::Str(p.to_string())).collect()))
        }
        "position" => {
            let s = text(&want(args, 0, "position", line)?);
            let sub = text(&want(args, 1, "position", line)?);
            let start = if args.len() > 2 {
                (number(&args[2], line)?.max(1.0) as usize).saturating_sub(1)
            } else {
                0
            };
            let start = start.min(s.len());
            Ok(Value::Int(s[start..].find(&sub).map(|i| i + start + 1).unwrap_or(0) as i64))
        }
        // ---- list helpers ----
        "sum" => {
            let items = list_of(&want(args, 0, "sum", line)?, line)?;
            let mut total = 0.0f64;
            for it in items {
                match it.as_f64() {
                    Some(v) => total += v,
                    None => return Err(crate::value::SeplError::runtime(
                        "sum() needs a list of numbers", line)
                        .with_code("E2100", Some("Remove non-number items from the list"))),
                }
            }
            Ok(num(total))
        }
        "average" => {
            let items = list_of(&want(args, 0, "average", line)?, line)?;
            if items.is_empty() {
                return Err(crate::value::SeplError::runtime(
                    "average() of an empty list", line)
                    .with_code("E2100", Some("Check the list has items before averaging")));
            }
            let mut total = 0.0f64;
            for it in &items {
                match it.as_f64() {
                    Some(v) => total += v,
                    None => return Err(crate::value::SeplError::runtime(
                        "average() needs a list of numbers", line)
                        .with_code("E2100", Some("Remove non-number items from the list"))),
                }
            }
            Ok(num(total / items.len() as f64))
        }
        "minimumOf" | "maximumOf" => {
            let items = list_of(&want(args, 0, name_of(name), line)?, line)?;
            if items.is_empty() {
                return Err(crate::value::SeplError::runtime(
                    format!("{} of an empty list", name), line).with_code("E2100", None));
            }
            let mut best = items[0].clone();
            for it in &items[1..] {
                let ord = crate::values_cmp(it, &best);
                if (name == "minimumOf" && ord == std::cmp::Ordering::Less)
                    || (name == "maximumOf" && ord == std::cmp::Ordering::Greater)
                {
                    best = it.clone();
                }
            }
            Ok(best)
        }
        "sorted" => {
            let items = list_of(&want(args, 0, "sorted", line)?, line)?;
            let kinds = items.iter().map(kind_rank).collect::<Vec<_>>();
            if kinds.iter().any(|k| *k != kinds[0]) {
                return Err(crate::value::SeplError::runtime(
                    "sorted() needs items that can be compared", line)
                    .with_code("E2100", Some("Mixing text and numbers cannot be sorted")));
            }
            let mut out = items.clone();
            out.sort_by(crate::values_cmp);
            Ok(Value::list(out))
        }
        "reversed" => {
            let items = list_of(&want(args, 0, "reversed", line)?, line)?;
            let mut out = items.clone();
            out.reverse();
            Ok(Value::list(out))
        }
        // ---- types ----
        "typeOf" => Ok(Value::Str(type_name(&want(args, 0, "typeOf", line)?)) ),
        "isNumber" => Ok(Value::Bool(
            matches!(want(args, 0, "isNumber", line)?, Value::Int(_) | Value::Float(_)))),
        "isText" => Ok(Value::Bool(
            matches!(want(args, 0, "isText", line)?, Value::Str(_)))),
        "isList" => Ok(Value::Bool(
            matches!(want(args, 0, "isList", line)?, Value::List(_)))),
        "isBoolean" => Ok(Value::Bool(
            matches!(want(args, 0, "isBoolean", line)?, Value::Bool(_)))),
        "isDictionary" => Ok(Value::Bool(
            matches!(want(args, 0, "isDictionary", line)?, Value::Dict(_)))),
        "isNothing" => Ok(Value::Bool(
            matches!(want(args, 0, "isNothing", line)?, Value::Nothing))),
        "isNumeric" => {
            let v = want(args, 0, "isNumeric", line)?;
            let ok = match &v {
                Value::Int(_) | Value::Float(_) => true,
                Value::Bool(_) => false,
                Value::Str(s) => s.trim().parse::<f64>().is_ok(),
                _ => false,
            };
            Ok(Value::Bool(ok))
        }
        // ---- dates ----
        "weekday" => {
            let d = parse_date(&text(&want(args, 0, "weekday", line)?), line)?;
            Ok(Value::Str(d.format("%A").to_string()))
        }
        "daysBetween" => {
            let d1 = parse_date(&text(&want(args, 0, "daysBetween", line)?), line)?;
            let d2 = parse_date(&text(&want(args, 1, "daysBetween", line)?), line)?;
            Ok(Value::Int((d2 - d1).num_days()))
        }
        "addMonths" => {
            let d = parse_date(&text(&want(args, 0, "addMonths", line)?), line)?;
            let n = number(&want(args, 1, "addMonths", line)?, line)? as i64;
            Ok(Value::Str(add_months(d, n).format("%Y-%m-%d").to_string()))
        }
        "addYears" => {
            let d = parse_date(&text(&want(args, 0, "addYears", line)?), line)?;
            let n = number(&want(args, 1, "addYears", line)?, line)? as i64;
            Ok(Value::Str(add_months(d, n * 12).format("%Y-%m-%d").to_string()))
        }
        "startOfMonth" => {
            let d = parse_date(&text(&want(args, 0, "startOfMonth", line)?), line)?;
            use chrono::Datelike;
            Ok(Value::Str(
                chrono::NaiveDate::from_ymd_opt(d.year(), d.month(), 1)
                    .map(|d| d.format("%Y-%m-%d").to_string())
                    .unwrap_or_default()))
        }
        "daysInMonth" => {
            let s = text(&want(args, 0, "daysInMonth", line)?);
            let y: i32 = s.get(0..4).and_then(|p| p.parse().ok()).ok_or_else(|| {
                crate::value::SeplError::runtime(
                    format!("'{}' is not a date (YYYY-MM-DD)", s), line)
                    .with_code("E2020", None)
            })?;
            let m: u32 = s.get(5..7).and_then(|p| p.parse().ok()).ok_or_else(|| {
                crate::value::SeplError::runtime(
                    format!("'{}' is not a date (YYYY-MM-DD)", s), line)
                    .with_code("E2020", None)
            })?;
            let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            let cur = chrono::NaiveDate::from_ymd_opt(y, m, 1).ok_or_else(|| {
                crate::value::SeplError::runtime(
                    format!("'{}' is not a valid date", s), line).with_code("E2020", None)
            })?;
            let nxt = chrono::NaiveDate::from_ymd_opt(ny, nm, 1).ok_or_else(|| {
                crate::value::SeplError::runtime(
                    format!("'{}' is not a valid date", s), line).with_code("E2020", None)
            })?;
            Ok(Value::Int((nxt - cur).num_days()))
        }
        // ---- system ----
        "osName" => Ok(Value::Str(
            if cfg!(target_os = "windows") { "windows" }
            else if cfg!(target_os = "macos") { "mac" }
            else { "linux" }.into())),
        "homeDir" => Ok(Value::Str(
            std::env::var("USERPROFILE")
                .or_else(|_| std::env::var("HOME"))
                .unwrap_or_default())),
        "tempDir" => Ok(Value::Str(std::env::temp_dir().to_string_lossy().to_string())),
        "pathJoin" => {
            let parts: Vec<String> = args.iter().map(|v| v.to_text()).collect();
            let joined = parts.join("/");
            Ok(Value::Str(joined.replace("\\/", "/")))
        }
        "commandArgs" => {
            let argv: Vec<String> = std::env::args().skip(1).collect();
            let mut out: Vec<Value> = Vec::new();
            let mut after = false;
            for a in argv {
                if after {
                    out.push(Value::Str(a));
                } else if a.ends_with(".se") || a.ends_with(".sepl") {
                    after = true;
                }
            }
            Ok(Value::list(out))
        }
        "openInBrowser" => {
            let url = text(&want(args, 0, "openInBrowser", line)?);
            let result = if cfg!(target_os = "windows") {
                std::process::Command::new("cmd").args(["/C", "start", "", &url]).spawn()
            } else if cfg!(target_os = "macos") {
                std::process::Command::new("open").arg(&url).spawn()
            } else {
                std::process::Command::new("xdg-open").arg(&url).spawn()
            };
            match result {
                Ok(_) => Ok(Value::Bool(true)),
                Err(_) => Ok(Value::Bool(false)),
            }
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

/// Spawn this interpreter's own binary detached, with no visible console
/// and all standard streams discarded (the silent counterpart of
/// `runProgramNewCli`).
fn spawn_silent(target: &std::path::Path, jit: bool,
                line: usize) -> PResult<()> {
    let exe = std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("sepl"));
    let mut cmd = std::process::Command::new(&exe);
    if jit {
        cmd.arg("--jit");
    }
    cmd.arg(target);
    if let Some(dir) = target.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::null());
    cmd.stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.spawn().map_err(|e| spawn_err(&target.display().to_string(), e, line))?;
    Ok(())
}

fn spawn_err(p: &str, e: std::io::Error, line: usize) -> crate::value::SeplError {
    crate::value::SeplError::runtime(format!("Cannot run '{}': {}", p, e), line)
        .with_code("E2100", None)
}

fn child_out(parent: &Interpreter) -> Box<dyn Fn(&str)> {
    let sink = parent.stdout_clone();
    Box::new(move |s: &str| (sink)(s))
}

fn child_in(parent: &Interpreter) -> Box<dyn Fn() -> String> {
    let input = parent.stdin_clone();
    Box::new(move || input())
}

fn name_of(name: &str) -> &str {
    name
}

fn python_round(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 && r % 2.0 != 0.0 {
        r - x.signum()
    } else {
        r
    }
}

fn to_integer(v: &Value, line: usize) -> PResult<Value> {
    match v {
        Value::Int(i) => Ok(Value::Int(*i)),
        Value::Float(f) => Ok(Value::Int(f.trunc() as i64)),
        Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
        Value::Str(s) => {
            if let Ok(i) = s.trim().parse::<i64>() {
                return Ok(Value::Int(i));
            }
            if let Ok(f) = s.trim().parse::<f64>() {
                return Ok(Value::Int(f.trunc() as i64));
            }
            Err(crate::value::SeplError::runtime(
                format!("Cannot convert {} to a whole number", v.to_text()), line)
                .with_code("E2100", Some("Use a number or numeric text like \"42\"")))
        }
        other => Err(crate::value::SeplError::runtime(
            format!("Cannot convert {} to a whole number", other.to_text()), line)
            .with_code("E2100", Some("Use a number or numeric text like \"42\""))),
    }
}

fn to_float(v: &Value, line: usize) -> PResult<Value> {
    match v {
        Value::Int(i) => Ok(Value::Float(*i as f64)),
        Value::Float(f) => Ok(Value::Float(*f)),
        Value::Bool(b) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
        Value::Str(s) => {
            if let Ok(f) = s.trim().parse::<f64>() {
                return Ok(Value::Float(f));
            }
            Err(crate::value::SeplError::runtime(
                format!("Cannot convert {} to a number", v.to_text()), line)
                .with_code("E2100", Some("Use a number or numeric text like \"3.5\"")))
        }
        other => Err(crate::value::SeplError::runtime(
            format!("Cannot convert {} to a number", other.to_text()), line)
            .with_code("E2100", Some("Use a number or numeric text like \"3.5\""))),
    }
}

fn list_of(v: &Value, line: usize) -> PResult<Vec<Value>> {
    match v {
        Value::List(l) => Ok(l.borrow().clone()),
        other => Err(crate::value::SeplError::runtime(
            format!("Expected a list, got {}", other.to_text()), line)
            .with_code("E2020", None)),
    }
}

fn type_name(v: &Value) -> String {
    match v {
        Value::Nothing => "nothing",
        Value::Bool(_) => "boolean",
        Value::Int(_) | Value::Float(_) => "number",
        Value::Str(_) => "text",
        Value::List(_) => "list",
        Value::Dict(_) => "dictionary",
        Value::Object(_) => "object",
        Value::Module(_) => "module",
        Value::Db(_) => "database",
        #[cfg(feature = "bridge")]
        Value::Py(_) => "object",
    }.to_string()
}

fn kind_rank(v: &Value) -> u8 {
    match v {
        Value::Int(_) | Value::Float(_) => 0,
        Value::Str(_) => 1,
        Value::Bool(_) => 2,
        _ => 3,
    }
}

fn pad_char(args: &[Value], i: usize, _line: usize) -> PResult<String> {
    if i >= args.len() {
        return Ok(" ".to_string());
    }
    let s = text(&args[i]);
    if s.is_empty() {
        return Ok(" ".to_string());
    }
    Ok(s.chars().next().unwrap().to_string())
}

fn pad_str(s: &str, n: usize, ch: &str, left: bool) -> String {
    let len = s.chars().count();
    if len >= n {
        return s.to_string();
    }
    let pad: String = ch.repeat(n - len);
    if left {
        pad + s
    } else {
        s.to_string() + &pad
    }
}

fn parse_date(s: &str, line: usize) -> PResult<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| {
        crate::value::SeplError::runtime(
            format!("'{}' is not a date (YYYY-MM-DD)", s), line)
            .with_code("E2020", None)
    })
}

fn add_months(d: chrono::NaiveDate, n: i64) -> chrono::NaiveDate {
    use chrono::Datelike;
    let total = d.year() as i64 * 12 + (d.month() as i64 - 1) + n;
    let y = total.div_euclid(12);
    let m = total.rem_euclid(12) + 1;
    let m = m as u32;
    let y = y as i32;
    let mdays = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 },
    };
    chrono::NaiveDate::from_ymd_opt(y, m, d.day().min(mdays))
        .unwrap_or(d)
}

thread_local! {
    static RAND_STATE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn rand_u64() -> u64 {
    RAND_STATE.with(|st| {
        let mut x = st.get();
        if x == 0 {
            x = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9E3779B97F4A7C15)
                | 1;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        st.set(x);
        x
    })
}
