//! Built-in functions and the mini stdlib for the console runtime.

use crate::ast::TaskDef;
use crate::value::SeplModule;
use crate::interp::{Interp, SeplError};
use crate::value::{float_repr, to_text, type_name, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ansi_color(name: &str) -> Option<u8> {
    match name.to_lowercase().as_str() {
        "black" => Some(30),
        "red" => Some(31),
        "green" => Some(32),
        "yellow" => Some(33),
        "blue" => Some(34),
        "magenta" => Some(35),
        "cyan" => Some(36),
        "white" => Some(37),
        "gray" | "brightblack" => Some(90),
        "brightred" => Some(91),
        "brightgreen" => Some(92),
        "brightyellow" => Some(93),
        "brightblue" => Some(94),
        "brightmagenta" => Some(95),
        "brightcyan" => Some(96),
        "brightwhite" => Some(97),
        _ => None,
    }
}

fn need(args: &[Value], n: usize, name: &str) -> Result<(), SeplError> {
    if args.len() < n {
        Err(SeplError::runtime(format!(
            "{}() needs {} argument{}",
            name,
            n,
            if n == 1 { "" } else { "s" }
        )))
    } else {
        Ok(())
    }
}

fn as_num(v: &Value, who: &str) -> Result<f64, SeplError> {
    match v {
        Value::Int(i) => Ok(*i as f64),
        Value::Float(f) => Ok(*f),
        _ => Err(SeplError::runtime(format!(
            "{}() needs a number, not {}",
            who,
            type_name(v)
        ))),
    }
}

fn as_list<'a>(v: &'a Value, who: &str) -> Result<Rc<RefCell<Vec<Value>>>, SeplError> {
    match v {
        Value::List(l) => Ok(l.clone()),
        _ => Err(SeplError::runtime(format!(
            "{}() needs a list, not {}",
            who,
            type_name(v)
        ))),
    }
}

fn text_arg(v: &Value) -> String {
    to_text(v)
}

/// Python 3 round(): halves go to the nearest even number.
fn bankers_round(f: f64) -> i128 {
    let floor = f.floor();
    let diff = f - floor;
    let target = if diff > 0.5 {
        floor + 1.0
    } else if diff < 0.5 {
        floor
    } else if (floor as i128) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    };
    target as i128
}

fn int_of(v: &Value) -> Result<i128, SeplError> {
    match v {
        Value::Int(i) => Ok(*i),
        Value::Float(f) => Ok(f.trunc() as i128),
        other => Err(SeplError::runtime(format!(
            "Expected a whole number, got {}",
            type_name(other)
        ))),
    }
}

// ---- deterministic-enough PRNG (splitmix64) -------------------------------

fn prng_state() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut s = STATE.load(Ordering::Relaxed);
    if s == 0 {
        s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15)
            | 1;
    }
    s = s.wrapping_add(0x9E3779B97F4A7C15);
    STATE.store(s, Ordering::Relaxed);
    let mut z = s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

fn rand_u64() -> u64 {
    prng_state()
}

// ---- date helpers (UTC civil calendar, no external crates) -----------------

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn parse_iso_date(s: &str) -> Result<(i64, u32, u32), SeplError> {
    let date_part = s.split('T').next().unwrap_or(s);
    let parts: Vec<&str> = date_part.split('-').collect();
    if parts.len() != 3 {
        return Err(SeplError::runtime(format!(
            "Cannot read the date '{}': use YYYY-MM-DD",
            s
        )));
    }
    let y: i64 = parts[0]
        .parse()
        .map_err(|_| SeplError::runtime(format!("Cannot read the date '{}'", s)))?;
    let m: u32 = parts[1]
        .parse()
        .map_err(|_| SeplError::runtime(format!("Cannot read the date '{}'", s)))?;
    let d: u32 = parts[2]
        .parse()
        .map_err(|_| SeplError::runtime(format!("Cannot read the date '{}'", s)))?;
    Ok((y, m, d))
}

fn iso_of(y: i64, m: u32, d: u32) -> String {
    format!("{:04}-{:02}-{:02}", y, m, d)
}

fn weekday_name(y: i64, m: u32, d: u32) -> &'static str {
    let days = days_from_civil(y, m as i64, d as i64);
    // 1970-01-01 was a Thursday
    match ((days % 7) + 7) % 7 {
        0 => "Thursday",
        1 => "Friday",
        2 => "Saturday",
        3 => "Sunday",
        4 => "Monday",
        5 => "Tuesday",
        6 => "Wednesday",
        _ => unreachable!(),
    }
}

fn days_in_month_of(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn add_months(d: &str, months: i128) -> Result<Value, SeplError> {
    let (mut y, mut m, day) = parse_iso_date(d)?;
    let months = months as i64;
    let total = y * 12 + (m as i64 - 1) + months;
    y = total.div_euclid(12);
    m = (total.rem_euclid(12) + 1) as u32;
    let day = day.min(days_in_month_of(y, m));
    Ok(Value::Text(iso_of(y, m, day)))
}

fn now_local_iso() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let micros = dur.subsec_micros();
    let days = secs.div_euclid(86400);
    let sod = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{}T{:02}:{:02}:{:02}.{:06}",
        iso_of(y, m, d),
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60,
        micros
    )
}

// ---- module dispatch -------------------------------------------------------

pub fn call_builtin(_interp: &mut Interp, name: &str, args: &[Value]) -> Result<Value, SeplError> {
    match name {
        // math
        "absolute" => {
            need(args, 1, name)?;
            match &args[0] {
                Value::Int(i) => Ok(Value::Int(i.abs())),
                Value::Float(f) => Ok(Value::Float(f.abs())),
                other => {
                    let f = as_num(other, name)?;
                    Ok(Value::Float(f.abs()))
                }
            }
        }
        "round" => {
            need(args, 1, name)?;
            match &args[0] {
                Value::Int(i) => Ok(Value::Int(*i)),
                Value::Float(f) => Ok(Value::Int(bankers_round(*f))),
                other => {
                    let f = as_num(other, name)?;
                    Ok(Value::Int(bankers_round(f)))
                }
            }
        }
        "minimum" => {
            need(args, 2, name)?;
            if let (Value::Text(a), Value::Text(b)) = (&args[0], &args[1]) {
                return Ok(Value::Text(a.min(b).clone()));
            }
            if matches!(args[0], Value::Int(_)) && matches!(args[1], Value::Int(_)) {
                let (a, b) = (int_of(&args[0])?, int_of(&args[1])?);
                Ok(Value::Int(a.min(b)))
            } else {
                Ok(Value::Float(as_num(&args[0], name)?.min(as_num(&args[1], name)?)))
            }
        }
        "maximum" => {
            need(args, 2, name)?;
            if let (Value::Text(a), Value::Text(b)) = (&args[0], &args[1]) {
                return Ok(Value::Text(a.max(b).clone()));
            }
            if matches!(args[0], Value::Int(_)) && matches!(args[1], Value::Int(_)) {
                let (a, b) = (int_of(&args[0])?, int_of(&args[1])?);
                Ok(Value::Int(a.max(b)))
            } else {
                Ok(Value::Float(as_num(&args[0], name)?.max(as_num(&args[1], name)?)))
            }
        }
        "squareRoot" => {
            need(args, 1, name)?;
            let f = match &args[0] {
                Value::Text(s) => s.trim().parse::<f64>().map_err(|_| {
                    SeplError::runtime(format!(
                        "Cannot take the square root of '{}'",
                        s
                    ))
                })?,
                other => as_num(other, name)?,
            };
            if f < 0.0 {
                return Err(SeplError::runtime("Cannot take the square root of a negative number")
                    .with_correction("Use a non-negative number"));
            }
            Ok(Value::Float(f.sqrt()))
        }
        "integer" | "tointeger" => {
            need(args, 1, name)?;
            match &args[0] {
                Value::Int(i) => Ok(Value::Int(*i)),
                Value::Float(f) => Ok(Value::Int(f.trunc() as i128)),
                Value::Text(s) => {
                    let t = s.trim();
                    match t.parse::<i128>() {
                        Ok(i) => Ok(Value::Int(i)),
                        Err(_) => match t.parse::<f64>() {
                            Ok(f) => Ok(Value::Int(f.trunc() as i128)),
                            Err(_) => Err(SeplError::runtime(format!(
                                "Cannot convert '{}' to a whole number",
                                s
                            ))),
                        },
                    }
                }
                Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                other => Err(SeplError::runtime(format!(
                    "Cannot convert {} to a whole number",
                    type_name(other)
                ))),
            }
        }
        "float" | "tofloat" => {
            need(args, 1, name)?;
            match &args[0] {
                Value::Int(i) => Ok(Value::Float(*i as f64)),
                Value::Float(f) => Ok(Value::Float(*f)),
                Value::Text(s) => s.trim().parse::<f64>().map(Value::Float).map_err(|_| {
                    SeplError::runtime(format!("Cannot convert '{}' to a decimal", s))
                }),
                Value::Bool(b) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
                other => Err(SeplError::runtime(format!(
                    "Cannot convert {} to a decimal",
                    type_name(other)
                ))),
            }
        }
        "floor" => {
            need(args, 1, name)?;
            let f = as_num(&args[0], name)?;
            Ok(Value::Int(f.floor() as i128))
        }
        "ceiling" => {
            need(args, 1, name)?;
            let f = as_num(&args[0], name)?;
            Ok(Value::Int(f.ceil() as i128))
        }
        "truncate" => {
            need(args, 1, name)?;
            let f = as_num(&args[0], name)?;
            Ok(Value::Int(f.trunc() as i128))
        }
        "clamp" => {
            need(args, 3, name)?;
            let x = as_num(&args[0], name)?;
            let lo = as_num(&args[1], name)?;
            let hi = as_num(&args[2], name)?;
            Ok(Value::Float(x.max(lo.min(hi)).min(hi.max(lo))))
        }
        "randomInteger" => {
            need(args, 2, name)?;
            let lo = as_num(&args[0], name)? as i128;
            let hi = as_num(&args[1], name)? as i128;
            if hi < lo {
                return Ok(Value::Int(lo));
            }
            let span = (hi - lo + 1) as u128 as u64;
            Ok(Value::Int(lo + (rand_u64() % span) as i128))
        }
        "randomDecimal" => Ok(Value::Float((rand_u64() >> 11) as f64 / (1u64 << 53) as f64)),
        "randomFrom" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            if lb.is_empty() {
                return Err(SeplError::runtime("randomFrom() needs a list with items"));
            }
            let idx = (rand_u64() % lb.len() as u64) as usize;
            Ok(lb[idx].clone())
        }
        "tostring" => {
            need(args, 1, name)?;
            Ok(Value::Text(to_text(&args[0])))
        }
        "clock" => Ok(Value::Float(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0),
        )),
        // text
        "length" => {
            need(args, 1, name)?;
            match &args[0] {
                Value::Text(s) => Ok(Value::Int(s.chars().count() as i128)),
                Value::List(l) => Ok(Value::Int(l.borrow().len() as i128)),
                other => Ok(Value::Int(text_arg(other).chars().count() as i128)),
            }
        }
        "uppercase" => {
            need(args, 1, name)?;
            Ok(Value::Text(text_arg(&args[0]).to_uppercase()))
        }
        "lowercase" => {
            need(args, 1, name)?;
            Ok(Value::Text(text_arg(&args[0]).to_lowercase()))
        }
        "replace" => {
            need(args, 3, name)?;
            let s = text_arg(&args[0]);
            let old = text_arg(&args[1]);
            let new = text_arg(&args[2]);
            if old.is_empty() {
                return Ok(Value::Text(s));
            }
            Ok(Value::Text(s.replace(&old, &new)))
        }
        "contains" => {
            need(args, 2, name)?;
            match &args[0] {
                Value::Text(s) => Ok(Value::Bool(s.contains(&text_arg(&args[1])))),
                Value::Dict(d) => Ok(Value::Bool(
                    d.borrow()
                        .get(&crate::value::dict_key_value(&args[1]))
                        .is_some(),
                )),
                Value::List(l) => {
                    let lb = l.borrow();
                    Ok(Value::Bool(lb.iter().any(|i| crate::value::values_eq(i, &args[1]))))
                }
                other => Ok(Value::Bool(
                    text_arg(other).contains(&text_arg(&args[1])),
                )),
            }
        }
        "newline" => Ok(Value::Text("\n".into())),
        "trim" => {
            need(args, 1, name)?;
            Ok(Value::Text(text_arg(&args[0]).trim().to_string()))
        }
        "split" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let sep = text_arg(&args[1]);
            if sep.is_empty() {
                return Err(SeplError::runtime("split() needs a separator")
                    .with_correction("Use a character like \",\" - use chars() to split into single characters"));
            }
            let parts: Vec<Value> = s.split(&sep as &str).map(|p| Value::Text(p.to_string())).collect();
            Ok(Value::List(Rc::new(RefCell::new(parts))))
        }
        "startsWith" => {
            need(args, 2, name)?;
            Ok(Value::Bool(text_arg(&args[0]).starts_with(&text_arg(&args[1]))))
        }
        "endsWith" => {
            need(args, 2, name)?;
            Ok(Value::Bool(text_arg(&args[0]).ends_with(&text_arg(&args[1]))))
        }
        "position" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let sub = text_arg(&args[1]);
            let start = if args.len() > 2 {
                (as_num(&args[2], name)?.max(1.0) as usize).saturating_sub(1)
            } else {
                0
            };
            let start = start.min(s.len());
            let pos = s[start.min(s.len())..].find(&sub).map(|p| p + start);
            Ok(Value::Int(pos.map(|p| p as i128 + 1).unwrap_or(0)))
        }
        "substring" => {
            need(args, 3, name)?;
            let s = text_arg(&args[0]);
            let start = (as_num(&args[1], name)?.max(1.0) as usize).saturating_sub(1);
            let count = as_num(&args[2], name)?.max(0.0) as usize;
            let chars: Vec<char> = s.chars().collect();
            let end = (start + count).min(chars.len());
            let start = start.min(chars.len());
            Ok(Value::Text(chars[start..end].iter().collect()))
        }
        "lineAt" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let pos = as_num(&args[1], name)? as usize;
            let cut = &s[..pos.min(s.len())];
            Ok(Value::Int(cut.matches('\n').count() as i128 + 1))
        }
        "fromJson" | "fromJSON" | "jsonDecode" => {
            need(args, 1, name)?;
            crate::value::json_decode(&text_arg(&args[0])).map_err(|e| {
                SeplError::runtime(format!("Cannot read the JSON: {}", e))
            })
        }
        "toJson" | "toJSON" | "jsonEncode" => {
            need(args, 1, name)?;
            Ok(Value::Text(crate::value::json_encode(&args[0])))
        }
        "passwordHash" => {
            need(args, 1, name)?;
            Ok(Value::Text(crate::hash::password_hash(&text_arg(&args[0]))))
        }
        "passwordOk" => {
            need(args, 2, name)?;
            Ok(Value::Bool(crate::hash::password_ok(
                &text_arg(&args[0]),
                &text_arg(&args[1]),
            )))
        }
        "join" => {
            need(args, 2, name)?;
            let lst = as_list(&args[0], name)?;
            let sep = text_arg(&args[1]);
            let parts: Vec<String> = lst.borrow().iter().map(to_text).collect();
            Ok(Value::Text(parts.join(&sep)))
        }
        "reverseText" => {
            need(args, 1, name)?;
            Ok(Value::Text(text_arg(&args[0]).chars().rev().collect()))
        }
        "repeated" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let n = as_num(&args[1], name)?.max(0.0) as usize;
            Ok(Value::Text(s.repeat(n)))
        }
        "leftOf" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let sub = text_arg(&args[1]);
            Ok(Value::Text(if sub.is_empty() || !s.contains(&sub) {
                String::new()
            } else {
                s.split(&sub as &str).next().unwrap_or("").to_string()
            }))
        }
        "rightOf" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let sub = text_arg(&args[1]);
            Ok(Value::Text(if sub.is_empty() || !s.contains(&sub) {
                String::new()
            } else {
                s.splitn(2, &sub as &str).nth(1).unwrap_or("").to_string()
            }))
        }
        "padLeft" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let n = as_num(&args[1], name)? as usize;
            let ch = if args.len() > 2 {
                let c = text_arg(&args[2]);
                c.chars().next().unwrap_or(' ')
            } else {
                ' '
            };
            let width = s.chars().count().max(n);
            Ok(Value::Text(format!("{:>width$}", s, width = width).replace(' ', &ch.to_string())))
        }
        "padRight" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let n = as_num(&args[1], name)? as usize;
            let ch = if args.len() > 2 {
                let c = text_arg(&args[2]);
                c.chars().next().unwrap_or(' ')
            } else {
                ' '
            };
            let width = s.chars().count().max(n);
            Ok(Value::Text(format!("{:<width$}", s, width = width).replace(' ', &ch.to_string())))
        }
        "countOf" => {
            need(args, 2, name)?;
            let s = text_arg(&args[0]);
            let sub = text_arg(&args[1]);
            if sub.is_empty() {
                return Ok(Value::Int(0));
            }
            Ok(Value::Int(s.matches(&sub as &str).count() as i128))
        }
        "chars" => {
            need(args, 1, name)?;
            let chars: Vec<Value> = text_arg(&args[0])
                .chars()
                .map(|c| Value::Text(c.to_string()))
                .collect();
            Ok(Value::List(Rc::new(RefCell::new(chars))))
        }
        "charCode" => {
            need(args, 1, name)?;
            let s = text_arg(&args[0]);
            match s.chars().next() {
                Some(c) => Ok(Value::Int(c as i128)),
                None => Err(SeplError::runtime("charCode() needs a non-empty text")
                    .with_correction("Give one character, e.g. charCode(\"A\")")),
            }
        }
        "character" => {
            need(args, 1, name)?;
            let n = as_num(&args[0], name)? as u32;
            Ok(Value::Text(char::from_u32(n).map(|c| c.to_string()).unwrap_or_default()))
        }
        "titleCase" => {
            need(args, 1, name)?;
            let s = text_arg(&args[0]);
            let words: Vec<String> = s
                .split_whitespace()
                .map(|w| {
                    let mut cs = w.chars();
                    match cs.next() {
                        Some(first) => {
                            first.to_uppercase().collect::<String>()
                                + &cs.as_str().to_lowercase()
                        }
                        None => String::new(),
                    }
                })
                .collect();
            Ok(Value::Text(words.join(" ")))
        }
        "lines" => {
            need(args, 1, name)?;
            let parts: Vec<Value> = text_arg(&args[0])
                .split('\n')
                .map(|p| Value::Text(p.to_string()))
                .collect();
            Ok(Value::List(Rc::new(RefCell::new(parts))))
        }
        "indexOf" => {
            need(args, 2, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            for (i, item) in lb.iter().enumerate() {
                if crate::value::values_eq(item, &args[1]) {
                    return Ok(Value::Int(i as i128 + 1));
                }
            }
            Ok(Value::Int(0))
        }
        // lists
        "first" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            match lb.first() {
                Some(v) => Ok(v.clone()),
                None => Err(SeplError::runtime("first() of an empty list")),
            }
        }
        "last" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            match lb.last() {
                Some(v) => Ok(v.clone()),
                None => Err(SeplError::runtime("last() of an empty list")),
            }
        }
        "count" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let n = lst.borrow().len() as i128;
            Ok(Value::Int(n))
        }
        "sum" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            let mut acc_i: i128 = 0;
            let mut acc_f: f64 = 0.0;
            let mut any_float = false;
            for item in lb.iter() {
                match item {
                    Value::Int(i) => acc_i += i,
                    Value::Float(f) => {
                        any_float = true;
                        acc_f += f;
                    }
                    _ => {
                        return Err(SeplError::runtime("sum() needs a list of numbers")
                            .with_correction("Remove non-number items from the list"))
                    }
                }
            }
            Ok(if any_float {
                Value::Float(acc_f + acc_i as f64)
            } else {
                Value::Int(acc_i)
            })
        }
        "average" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            if lb.is_empty() {
                return Err(SeplError::runtime("average() of an empty list")
                    .with_correction("Check the list has items before averaging"));
            }
            let mut total = 0.0;
            for item in lb.iter() {
                total += as_num(item, name)?;
            }
            Ok(Value::Float(total / lb.len() as f64))
        }
        "minimumOf" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            let mut best: Option<Value> = None;
            for item in lb.iter() {
                best = Some(match best {
                    None => item.clone(),
                    Some(b) => {
                        if crate::interp::compare_values(item, &b)
                            .map_err(|_| {
                                SeplError::runtime(
                                    "minimumOf() needs items that can be compared",
                                )
                            })?
                            == std::cmp::Ordering::Less
                        {
                            item.clone()
                        } else {
                            b
                        }
                    }
                });
            }
            best.ok_or_else(|| SeplError::runtime("minimumOf() of an empty list"))
        }
        "maximumOf" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let lb = lst.borrow();
            let mut best: Option<Value> = None;
            for item in lb.iter() {
                best = Some(match best {
                    None => item.clone(),
                    Some(b) => {
                        if crate::interp::compare_values(item, &b)
                            .map_err(|_| {
                                SeplError::runtime(
                                    "maximumOf() needs items that can be compared",
                                )
                            })?
                            == std::cmp::Ordering::Greater
                        {
                            item.clone()
                        } else {
                            b
                        }
                    }
                });
            }
            best.ok_or_else(|| SeplError::runtime("maximumOf() of an empty list"))
        }
        "typeOf" => {
            need(args, 1, name)?;
            Ok(Value::Text(type_name(&args[0])))
        }
        "isNumber" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::Int(_) | Value::Float(_))))
        }
        "isText" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::Text(_))))
        }
        "isList" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::List(_))))
        }
        "isBoolean" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::Bool(_))))
        }
        "isNumeric" => {
            need(args, 1, name)?;
            Ok(Value::Bool(match &args[0] {
                Value::Int(_) | Value::Float(_) => true,
                Value::Text(s) => s.trim().parse::<f64>().is_ok(),
                _ => false,
            }))
        }
        "sorted" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let mut items = lst.borrow().clone();
            let mut sort_err: Option<SeplError> = None;
            items.sort_by(|a, b| {
                match crate::interp::compare_values(a, b) {
                    Ok(o) => o,
                    Err(e) => {
                        if sort_err.is_none() {
                            sort_err = Some(e);
                        }
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if let Some(e) = sort_err {
                return Err(e.with_correction(
                    "Mixing text and numbers cannot be sorted",
                ));
            }
            Ok(Value::List(Rc::new(RefCell::new(items))))
        }
        "reversed" => {
            need(args, 1, name)?;
            let lst = as_list(&args[0], name)?;
            let mut items = lst.borrow().clone();
            items.reverse();
            Ok(Value::List(Rc::new(RefCell::new(items))))
        }
        "isDictionary" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::Dict(_))))
        }
        "isNothing" => {
            need(args, 1, name)?;
            Ok(Value::Bool(matches!(args[0], Value::Nothing)))
        }
        // dates
        "today" => {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i128)
                .unwrap_or(0);
            let (y, m, d) = crate::builtins::civil_from_days_pub(secs.div_euclid(86400) as i64);
            Ok(Value::Text(iso_of(y, m, d)))
        }
        "currentTime" => Ok(Value::Text(now_local_iso())),
        "addDays" => {
            need(args, 2, name)?;
            let d = text_arg(&args[0]);
            let n = as_num(&args[1], name)? as i64;
            let (y, m, dd) = parse_iso_date(&d)?;
            let days = days_from_civil(y, m as i64, dd as i64) + n;
            let (y2, m2, d2) = crate::builtins::civil_from_days_pub(days);
            Ok(Value::Text(iso_of(y2, m2, d2)))
        }
        "weekday" => {
            need(args, 1, name)?;
            let (y, m, d) = parse_iso_date(&text_arg(&args[0]))?;
            Ok(Value::Text(weekday_name(y, m, d).to_string()))
        }
        "daysBetween" => {
            need(args, 2, name)?;
            let (y1, m1, d1) = parse_iso_date(&text_arg(&args[0]))?;
            let (y2, m2, d2) = parse_iso_date(&text_arg(&args[1]))?;
            let diff =
                days_from_civil(y2, m2 as i64, d2 as i64) - days_from_civil(y1, m1 as i64, d1 as i64);
            Ok(Value::Int(diff as i128))
        }
        "addMonths" => {
            need(args, 2, name)?;
            add_months(&text_arg(&args[0]), as_num(&args[1], name)? as i128)
        }
        "addYears" => {
            need(args, 2, name)?;
            add_months(&text_arg(&args[0]), (as_num(&args[1], name)? * 12.0) as i128)
        }
        "startOfMonth" => {
            need(args, 1, name)?;
            let (y, m, _) = parse_iso_date(&text_arg(&args[0]))?;
            Ok(Value::Text(iso_of(y, m, 1)))
        }
        "daysInMonth" => {
            need(args, 1, name)?;
            let s = text_arg(&args[0]);
            let (y, m, _) = match parse_iso_date(&s) {
                Ok(v) => v,
                Err(_) => {
                    let parts: Vec<&str> = s.split('-').collect();
                    if parts.len() == 2 {
                        let y: i64 = parts[0].parse().map_err(|_| {
                            SeplError::runtime(format!("Cannot read the date '{}'", s))
                        })?;
                        let m: u32 = parts[1].parse().map_err(|_| {
                            SeplError::runtime(format!("Cannot read the date '{}'", s))
                        })?;
                        (y, m, 1)
                    } else {
                        return Err(SeplError::runtime(format!(
                            "Cannot read the date '{}': use YYYY-MM-DD",
                            s
                        )));
                    }
                }
            };
            Ok(Value::Int(days_in_month_of(y, m) as i128))
        }
        // files
        "readFile" => {
            need(args, 1, name)?;
            let p = text_arg(&args[0]);
            std::fs::read_to_string(&p).map(Value::Text).map_err(|_| {
                SeplError::runtime(format!("Cannot read the file '{}'", p))
            })
        }
        "writeFile" => {
            need(args, 2, name)?;
            let p = text_arg(&args[0]);
            std::fs::write(&p, text_arg(&args[1])).map_err(|_| {
                SeplError::runtime(format!("Cannot write the file '{}'", p))
            })?;
            Ok(Value::Nothing)
        }
        "fileExists" => {
            need(args, 1, name)?;
            Ok(Value::Bool(std::path::Path::new(&text_arg(&args[0])).exists()))
        }
        // system
        "wait" => {
            need(args, 1, name)?;
            let secs = as_num(&args[0], name)?;
            std::thread::sleep(std::time::Duration::from_secs_f64(secs.max(0.0)));
            Ok(Value::Nothing)
        }
        "exit" => {
            let code = if args.is_empty() {
                0
            } else {
                as_num(&args[0], name)? as i32
            };
            std::process::exit(code);
        }
        "getEnvironment" => {
            need(args, 1, name)?;
            Ok(Value::Text(
                std::env::var(text_arg(&args[0])).unwrap_or_default(),
            ))
        }
        "osName" => {
            let s = if cfg!(target_os = "windows") {
                "windows"
            } else if cfg!(target_os = "macos") {
                "mac"
            } else {
                "linux"
            };
            Ok(Value::Text(s.into()))
        }
        "homeDir" => Ok(Value::Text(
            std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default(),
        )),
        "tempDir" => Ok(Value::Text(std::env::temp_dir().to_string_lossy().to_string())),
        "pathJoin" => {
            let parts: Vec<String> = args.iter().map(text_arg).collect();
            Ok(Value::Text(parts.join("/")))
        }
        "commandArgs" => {
            let args: Vec<Value> = std::env::args().skip(2)
                .map(|a| Value::Text(a))
                .collect();
            Ok(Value::List(Rc::new(RefCell::new(args))))
        }
        "openInBrowser" => Err(SeplError::runtime(
            "openInBrowser() is not available in the console runtime",
        )),
        "baseName" => {
            need(args, 1, name)?;
            let p = text_arg(&args[0]);
            Ok(Value::Text(
                std::path::Path::new(&p)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or(p),
            ))
        }
        // directories
        "listDirectory" => {
            need(args, 1, name)?;
            let dir = text_arg(&args[0]);
            let mut names: Vec<Value> = Vec::new();
            match std::fs::read_dir(&dir) {
                Ok(rd) => {
                    for entry in rd.flatten() {
                        names.push(Value::Text(entry.file_name().to_string_lossy().to_string()));
                    }
                    names.sort_by(|a, b| match (a, b) {
                        (Value::Text(x), Value::Text(y)) => x.cmp(y),
                        _ => std::cmp::Ordering::Equal,
                    });
                    Ok(Value::List(Rc::new(RefCell::new(names))))
                }
                Err(_) => Err(SeplError::runtime(format!(
                    "Cannot list the directory '{}'",
                    dir
                ))),
            }
        }
        "makeDirectory" => {
            need(args, 1, name)?;
            std::fs::create_dir_all(text_arg(&args[0])).map_err(|_| {
                SeplError::runtime(format!(
                    "Cannot make the directory '{}'",
                    text_arg(&args[0])
                ))
            })?;
            Ok(Value::Nothing)
        }
        "removeDirectory" => {
            need(args, 1, name)?;
            std::fs::remove_dir_all(text_arg(&args[0])).map_err(|_| {
                SeplError::runtime(format!(
                    "Cannot remove the directory '{}'",
                    text_arg(&args[0])
                ))
            })?;
            Ok(Value::Nothing)
        }
        "currentDirectory" => Ok(Value::Text(
            std::env::current_dir()
                .map(|d| d.to_string_lossy().to_string())
                .unwrap_or_default(),
        )),
        "changeDirectory" => {
            need(args, 1, name)?;
            std::env::set_current_dir(text_arg(&args[0])).map_err(|_| {
                SeplError::runtime(format!(
                    "Cannot change to the directory '{}'",
                    text_arg(&args[0])
                ))
            })?;
            Ok(Value::Nothing)
        }
        "copyFile" => {
            need(args, 2, name)?;
            std::fs::copy(text_arg(&args[0]), text_arg(&args[1])).map_err(|_| {
                SeplError::runtime(format!(
                    "Cannot copy '{}' to '{}'",
                    text_arg(&args[0]),
                    text_arg(&args[1])
                ))
            })?;
            Ok(Value::Nothing)
        }
        "moveFile" => {
            need(args, 2, name)?;
            std::fs::rename(text_arg(&args[0]), text_arg(&args[1])).map_err(|_| {
                SeplError::runtime(format!(
                    "Cannot move '{}' to '{}'",
                    text_arg(&args[0]),
                    text_arg(&args[1])
                ))
            })?;
            Ok(Value::Nothing)
        }
        "deleteFile" => {
            need(args, 1, name)?;
            let p = text_arg(&args[0]);
            if std::path::Path::new(&p).exists() {
                std::fs::remove_file(&p)
                    .map_err(|_| SeplError::runtime(format!("Cannot delete the file '{}'", p)))?;
            }
            Ok(Value::Nothing)
        }
        "fileSize" => {
            need(args, 1, name)?;
            std::fs::metadata(text_arg(&args[0]))
                .map(|m| Value::Int(m.len() as i128))
                .map_err(|_| {
                    SeplError::runtime(format!(
                        "Cannot read the size of '{}'",
                        text_arg(&args[0])
                    ))
                })
        }
        "isDirectory" => {
            need(args, 1, name)?;
            Ok(Value::Bool(std::path::Path::new(&text_arg(&args[0])).is_dir()))
        }
        "isFile" => {
            need(args, 1, name)?;
            Ok(Value::Bool(std::path::Path::new(&text_arg(&args[0])).is_file()))
        }
        "sqrt" => {
            need(args, 1, name)?;
            Ok(Value::Float(as_num(&args[0], name)?.sqrt()))
        }
        "floorFn" => unreachable!(),
        _ => Err(SeplError::runtime(format!(
            "SEPL does not know a function called '{}'",
            name
        ))),
    }
}

pub fn civil_from_days_pub(days: i64) -> (i64, u32, u32) {
    civil_from_days(days)
}

/// Python-module emulation for `import math` and friends.
pub fn python_module(name: &str) -> Result<Value, SeplError> {
    let mut tasks: BTreeMap<String, Rc<TaskDef>> = BTreeMap::new();
    let mut values: BTreeMap<String, Value> = BTreeMap::new();
    match name {
        "math" => {
            values.insert("pi".into(), Value::Float(std::f64::consts::PI));
            values.insert("e".into(), Value::Float(std::f64::consts::E));
            for f in ["sqrt", "floor", "ceil", "trunc", "factorial", "gcd", "pow"] {
                tasks.insert(
                    f.to_string(),
                    Rc::new(TaskDef {
                        name: format!("math.{}", f),
                        params: vec![],
                        body: vec![],
                    }),
                );
            }
        }
        "string" => {
            for f in ["capwords"] {
                tasks.insert(
                    f.to_string(),
                    Rc::new(TaskDef {
                        name: format!("string.{}", f),
                        params: vec![],
                        body: vec![],
                    }),
                );
            }
        }
        "os" => {
            for f in ["getcwd"] {
                tasks.insert(
                    f.to_string(),
                    Rc::new(TaskDef {
                        name: format!("os.{}", f),
                        params: vec![],
                        body: vec![],
                    }),
                );
            }
        }
        "datetime" => {
            tasks.insert(
                "now".into(),
                Rc::new(TaskDef {
                    name: "datetime.now".into(),
                    params: vec![],
                    body: vec![],
                }),
            );
        }
        _ => {
            return Err(SeplError::runtime(format!(
                "The console runtime does not know the Python module '{}'",
                name
            )))
        }
    }
    Ok(Value::Module(Rc::new(SeplModule { name: name.to_string(), tasks, values })))
}

/// Handle calls into emulated Python modules and method-style calls.
pub fn call_python_member(
    module: &str,
    member: &str,
    args: &[Value],
) -> Result<Value, SeplError> {
    match (module, member) {
        ("math", "sqrt") => {
            let f = match &args[0] {
                Value::Int(i) => *i as f64,
                Value::Float(f) => *f,
                Value::Text(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
                _ => f64::NAN,
            };
            if f < 0.0 {
                return Err(SeplError::runtime("Cannot take the square root of a negative number"));
            }
            Ok(Value::Float(f.sqrt()))
        }
        ("math", "floor") => Ok(Value::Int(as_f64(&args[0])?.floor() as i128)),
        ("math", "ceil") => Ok(Value::Int(as_f64(&args[0])?.ceil() as i128)),
        ("math", "trunc") => Ok(Value::Int(as_f64(&args[0])?.trunc() as i128)),
        ("math", "factorial") => {
            let n = as_f64(&args[0])? as i128;
            let mut acc: i128 = 1;
            for i in 2..=n.max(0) {
                acc = acc.saturating_mul(i);
            }
            Ok(Value::Int(acc))
        }
        ("math", "gcd") => {
            let mut a = as_f64(&args[0])? as i128;
            let mut b = as_f64(&args[1])? as i128;
            while b != 0 {
                let t = b;
                b = a % b;
                a = t;
            }
            Ok(Value::Int(a.abs()))
        }
        ("math", "pow") => Ok(Value::Float(as_f64(&args[0])?.powf(as_f64(&args[1])?))),
        ("string", "capwords") => {
            let s = text_arg(&args[0]);
            let words: Vec<String> = s
                .split_whitespace()
                .map(|w| {
                    let mut cs = w.chars();
                    match cs.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + &cs.as_str().to_lowercase(),
                        None => String::new(),
                    }
                })
                .collect();
            Ok(Value::Text(words.join(" ")))
        }
        ("os", "getcwd") => Ok(Value::Text(
            std::env::current_dir()
                .map(|d| d.to_string_lossy().to_string())
                .unwrap_or_default(),
        )),
        ("datetime", "now") => Ok(Value::Text(now_local_iso())),
        _ => Err(SeplError::runtime(format!(
            "The module '{}' does not have '{}'",
            module, member
        ))),
    }
}

fn as_f64(v: &Value) -> Result<f64, SeplError> {
    match v {
        Value::Int(i) => Ok(*i as f64),
        Value::Float(f) => Ok(*f),
        other => Err(SeplError::runtime(format!(
            "Expected a number, got {}",
            float_repr(0.0).replace("0.0", &to_text(other))
        ))),
    }
}
