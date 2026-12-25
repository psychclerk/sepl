//! Binary serialization for compiled SEPL modules (`.sebc` files):
//! "SEBC1" magic, const pool, name table, instruction stream, task table
//! and the AST fallback tables the tree-walker needs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use sepl_ast::{ClassDef, Expr, Stmt, TaskDef};
use crate::value::{DictData, SeplError, Value};
use crate::bytecode::{Instr, Module, TaskCode};
use crate::PResult;

const MAGIC: &[u8; 5] = b"SEBC2";
const VERSION: u8 = 1;

fn file_err(message: impl Into<String>) -> SeplError {
    SeplError::runtime(message, 0).with_code("E1001",
        Some("Recompile the program with 'sepl --compile'"))
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Writer { buf: Vec::with_capacity(4096) }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn i64(&mut self, v: i64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_bits().to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }
    fn str(&mut self, v: &str) {
        self.u32(v.len() as u32);
        self.buf.extend_from_slice(v.as_bytes());
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8, SeplError> {
        let b = self.buf.get(self.pos).copied()
            .ok_or_else(|| file_err("Truncated bytecode file"))?;
        self.pos += 1;
        Ok(b)
    }
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], SeplError> {
        if self.pos + n > self.buf.len() {
            return Err(file_err("Truncated bytecode file"));
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, SeplError> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, SeplError> {
        let b = self.bytes(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3],
            b[4], b[5], b[6], b[7]]))
    }
    fn i64(&mut self) -> Result<i64, SeplError> {
        Ok(self.u64()? as i64)
    }
    fn f64(&mut self) -> Result<f64, SeplError> {
        Ok(f64::from_bits(self.u64()?))
    }
    fn bool(&mut self) -> Result<bool, SeplError> {
        Ok(self.u8()? != 0)
    }
    fn str(&mut self) -> Result<String, SeplError> {
        let n = self.u32()? as usize;
        let b = self.bytes(n)?;
        String::from_utf8(b.to_vec())
            .map_err(|_| file_err("Corrupt bytecode file (bad text)"))
    }
}

fn write_value(w: &mut Writer, v: &Value) -> Result<(), SeplError> {
    match v {
        Value::Nothing => w.u8(0),
        Value::Bool(b) => { w.u8(1); w.bool(*b); }
        Value::Int(i) => { w.u8(2); w.i64(*i); }
        Value::Float(f) => { w.u8(3); w.f64(*f); }
        Value::Str(s) => { w.u8(4); w.str(s); }
        Value::List(l) => {
            w.u8(5);
            let lb = l.borrow();
            w.u32(lb.len() as u32);
            for x in lb.iter() {
                write_value(w, x)?;
            }
        }
        Value::Dict(d) => {
            w.u8(6);
            let db = d.borrow();
            w.u32(db.entries.len() as u32);
            for (k, val) in db.entries.iter() {
                write_value(w, k)?;
                write_value(w, val)?;
            }
        }
        _ => {
            return Err(file_err(
                "This program's constants include a value that cannot be saved to bytecode"));
        }
    }
    Ok(())
}

fn read_value(r: &mut Reader) -> Result<Value, SeplError> {
    Ok(match r.u8()? {
        0 => Value::Nothing,
        1 => Value::Bool(r.bool()?),
        2 => Value::Int(r.i64()?),
        3 => Value::Float(r.f64()?),
        4 => Value::Str(r.str()?),
        5 => {
            let n = r.u32()? as usize;
            let mut items = Vec::with_capacity(n);
            for _ in 0..n {
                items.push(read_value(r)?);
            }
            Value::list(items)
        }
        6 => {
            let n = r.u32()? as usize;
            let mut data = DictData::new();
            for _ in 0..n {
                let k = read_value(r)?;
                let v = read_value(r)?;
                data.set(k, v);
            }
            Value::Dict(Rc::new(RefCell::new(data)))
        }
        _ => return Err(file_err("Corrupt bytecode file (bad constant)")),
    })
}

fn write_expr(w: &mut Writer, e: &Expr) -> Result<(), SeplError> {
    match e {
        Expr::Num(n, line) => { w.u8(0); w.f64(*n); w.u32(*line as u32); }
        Expr::Str(s, line) => { w.u8(1); w.str(s); w.u32(*line as u32); }
        Expr::Bool(b, line) => { w.u8(2); w.bool(*b); w.u32(*line as u32); }
        Expr::Nothing(line) => { w.u8(3); w.u32(*line as u32); }
        Expr::Ident(n, line) => { w.u8(4); w.str(n); w.u32(*line as u32); }
        Expr::List(items, line) => {
            w.u8(5); w.u32(*line as u32);
            w.u32(items.len() as u32);
            for x in items { write_expr(w, x)?; }
        }
        Expr::Dict(pairs, line) => {
            w.u8(6); w.u32(*line as u32);
            w.u32(pairs.len() as u32);
            for (k, v) in pairs {
                write_expr(w, k)?;
                write_expr(w, v)?;
            }
        }
        Expr::Unary { op, operand, line } => {
            w.u8(7); w.str(op); w.u32(*line as u32);
            write_expr(w, operand)?;
        }
        Expr::BinOp { op, left, right, line } => {
            w.u8(8); w.str(op); w.u32(*line as u32);
            write_expr(w, left)?;
            write_expr(w, right)?;
        }
        Expr::Call { name, args, kwargs, module, line } => {
            w.u8(9); w.str(name); w.u32(*line as u32);
            w.bool(module.is_some());
            if let Some(m) = module { w.str(m); }
            w.u32(args.len() as u32);
            for a in args { write_expr(w, a)?; }
            w.u32(kwargs.len() as u32);
            for (k, v) in kwargs {
                w.str(k);
                write_expr(w, v)?;
            }
        }
        Expr::MethodCall { obj, attr, args, kwargs, line } => {
            w.u8(10); w.str(attr); w.u32(*line as u32);
            write_expr(w, obj)?;
            w.u32(args.len() as u32);
            for a in args { write_expr(w, a)?; }
            w.u32(kwargs.len() as u32);
            for (k, v) in kwargs {
                w.str(k);
                write_expr(w, v)?;
            }
        }
        Expr::Attr { obj, attr, line } => {
            w.u8(11); w.str(attr); w.u32(*line as u32);
            write_expr(w, obj)?;
        }
        Expr::ItemIn { index, list, line } => {
            w.u8(12); w.str(list); w.u32(*line as u32);
            write_expr(w, index)?;
        }
        Expr::FirstItemIn { target, line } => {
            w.u8(13); w.u32(*line as u32);
            write_expr(w, target)?;
        }
        Expr::LastItemIn { target, line } => {
            w.u8(63); w.u32(*line as u32);
            write_expr(w, target)?;
        }
        Expr::KeysOf { target, line } => {
            w.u8(14); w.u32(*line as u32);
            write_expr(w, target)?;
        }
        Expr::ValuesOf { target, line } => {
            w.u8(15); w.u32(*line as u32);
            write_expr(w, target)?;
        }
        Expr::FindAllExpr { table, db, cond, line } => {
            w.u8(16); w.str(table); w.str(db); w.u32(*line as u32);
            w.bool(cond.is_some());
            if let Some(c) = cond { write_expr(w, c)?; }
        }
        Expr::OpenDbExpr { path, alias, line } => {
            w.u8(17); w.u32(*line as u32);
            w.bool(alias.is_some());
            if let Some(a) = alias { w.str(a); }
            write_expr(w, path)?;
        }
        Expr::FileRead { path, line } => {
            w.u8(18); w.u32(*line as u32);
            write_expr(w, path)?;
        }
        Expr::AskDialog { kind, prompt, choices, line } => {
            w.u8(19); w.str(kind); w.u32(*line as u32);
            write_expr(w, prompt)?;
            w.bool(choices.is_some());
            if let Some(c) = choices { write_expr(w, c)?; }
        }
        Expr::AskConsole { prompt, line } => {
            w.u8(20); w.u32(*line as u32);
            write_expr(w, prompt)?;
        }
        Expr::FileExists { path, line } => {
            w.u8(21); w.u32(*line as u32);
            write_expr(w, path)?;
        }
        Expr::MenuLabelText(line) => { w.u8(22); w.u32(*line as u32); }
        Expr::FolderDialog(line) => { w.u8(23); w.u32(*line as u32); }
        Expr::ColorDialog(line) => { w.u8(24); w.u32(*line as u32); }
        Expr::CountIn { target, line } => {
            w.u8(25); w.u32(*line as u32);
            write_expr(w, target)?;
        }
        Expr::DictRead { key, dict, line } => {
            w.u8(26); w.str(dict); w.u32(*line as u32);
            write_expr(w, key)?;
        }
        Expr::TextIn { control, line } => {
            w.u8(27); w.str(control); w.u32(*line as u32);
        }
        Expr::ValueIn { control, line } => {
            w.u8(28); w.str(control); w.u32(*line as u32);
        }
        Expr::SelectionIn { control, line } => {
            w.u8(29); w.str(control); w.u32(*line as u32);
        }
        Expr::CaretIn { control, part, line } => {
            w.u8(30); w.str(control); w.str(part); w.u32(*line as u32);
        }
        Expr::FileOpenDialog(line) => { w.u8(31); w.u32(*line as u32); }
        Expr::FileSaveDialog(line) => { w.u8(32); w.u32(*line as u32); }
        Expr::Convert { value, target, line } => {
            w.u8(33); w.str(target); w.u32(*line as u32);
            write_expr(w, value)?;
        }
    }
    Ok(())
}

fn read_expr(r: &mut Reader) -> Result<Expr, SeplError> {
    let __t = r.u8()?;
    Ok(match __t {
        0 => Expr::Num(r.f64()?, r.u32()? as usize),
        1 => Expr::Str(r.str()?, r.u32()? as usize),
        2 => Expr::Bool(r.bool()?, r.u32()? as usize),
        3 => Expr::Nothing(r.u32()? as usize),
        4 => Expr::Ident(r.str()?, r.u32()? as usize),
        5 => {
            let line = r.u32()? as usize;
            let n = r.u32()? as usize;
            let mut items = Vec::with_capacity(n);
            for _ in 0..n { items.push(read_expr(r)?); }
            Expr::List(items, line)
        }
        6 => {
            let line = r.u32()? as usize;
            let n = r.u32()? as usize;
            let mut pairs = Vec::with_capacity(n);
            for _ in 0..n {
                let k = read_expr(r)?;
                let v = read_expr(r)?;
                pairs.push((k, v));
            }
            Expr::Dict(pairs, line)
        }
        7 => {
            let op = r.str()?;
            let line = r.u32()? as usize;
            Expr::Unary { op, operand: Box::new(read_expr(r)?), line }
        }
        8 => {
            let op = r.str()?;
            let line = r.u32()? as usize;
            let left = Box::new(read_expr(r)?);
            let right = Box::new(read_expr(r)?);
            Expr::BinOp { op, left, right, line }
        }
        9 => {
            let name = r.str()?;
            let line = r.u32()? as usize;
            let module = if r.bool()? { Some(r.str()?) } else { None };
            let na = r.u32()? as usize;
            let mut args = Vec::with_capacity(na);
            for _ in 0..na { args.push(read_expr(r)?); }
            let nk = r.u32()? as usize;
            let mut kwargs = Vec::with_capacity(nk);
            for _ in 0..nk {
                let k = r.str()?;
                kwargs.push((k, read_expr(r)?));
            }
            Expr::Call { name, args, kwargs, module, line }
        }
        10 => {
            let attr = r.str()?;
            let line = r.u32()? as usize;
            let obj = Box::new(read_expr(r)?);
            let na = r.u32()? as usize;
            let mut args = Vec::with_capacity(na);
            for _ in 0..na { args.push(read_expr(r)?); }
            let nk = r.u32()? as usize;
            let mut kwargs = Vec::with_capacity(nk);
            for _ in 0..nk {
                let k = r.str()?;
                kwargs.push((k, read_expr(r)?));
            }
            Expr::MethodCall { obj, attr, args, kwargs, line }
        }
        11 => {
            let attr = r.str()?;
            let line = r.u32()? as usize;
            Expr::Attr { obj: Box::new(read_expr(r)?), attr, line }
        }
        12 => {
            let list = r.str()?;
            let line = r.u32()? as usize;
            Expr::ItemIn { index: Box::new(read_expr(r)?), list, line }
        }
        13 => {
            let line = r.u32()? as usize;
            Expr::FirstItemIn { target: Box::new(read_expr(r)?), line }
        }
        63 => {
            let line = r.u32()? as usize;
            Expr::LastItemIn { target: Box::new(read_expr(r)?), line }
        }
        14 => {
            let line = r.u32()? as usize;
            Expr::KeysOf { target: Box::new(read_expr(r)?), line }
        }
        15 => {
            let line = r.u32()? as usize;
            Expr::ValuesOf { target: Box::new(read_expr(r)?), line }
        }
        16 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let cond = if r.bool()? { Some(Box::new(read_expr(r)?)) } else { None };
            Expr::FindAllExpr { table, db, cond, line }
        }
        17 => {
            let line = r.u32()? as usize;
            let alias = if r.bool()? { Some(r.str()?) } else { None };
            Expr::OpenDbExpr { path: Box::new(read_expr(r)?), alias, line }
        }
        18 => {
            let line = r.u32()? as usize;
            Expr::FileRead { path: Box::new(read_expr(r)?), line }
        }
        19 => {
            let kind = r.str()?;
            let line = r.u32()? as usize;
            let prompt = Box::new(read_expr(r)?);
            let choices = if r.bool()? { Some(Box::new(read_expr(r)?)) } else { None };
            Expr::AskDialog { kind, prompt, choices, line }
        }
        20 => {
            let line = r.u32()? as usize;
            Expr::AskConsole { prompt: Box::new(read_expr(r)?), line }
        }
        21 => {
            let line = r.u32()? as usize;
            Expr::FileExists { path: Box::new(read_expr(r)?), line }
        }
        22 => Expr::MenuLabelText(r.u32()? as usize),
        23 => Expr::FolderDialog(r.u32()? as usize),
        24 => Expr::ColorDialog(r.u32()? as usize),
        25 => {
            let line = r.u32()? as usize;
            Expr::CountIn { target: Box::new(read_expr(r)?), line }
        }
        26 => {
            let dict = r.str()?;
            let line = r.u32()? as usize;
            Expr::DictRead { key: Box::new(read_expr(r)?), dict, line }
        }
        27 => Expr::TextIn { control: r.str()?, line: r.u32()? as usize },
        28 => Expr::ValueIn { control: r.str()?, line: r.u32()? as usize },
        29 => Expr::SelectionIn { control: r.str()?, line: r.u32()? as usize },
        30 => Expr::CaretIn {
            control: r.str()?, part: r.str()?, line: r.u32()? as usize,
        },
        31 => Expr::FileOpenDialog(r.u32()? as usize),
        32 => Expr::FileSaveDialog(r.u32()? as usize),
        33 => {
            let target = r.str()?;
            let line = r.u32()? as usize;
            Expr::Convert { value: Box::new(read_expr(r)?), target, line }
        }
        _ => return Err(file_err("Corrupt bytecode file (bad expression)")),
    })
}

fn write_task_def(w: &mut Writer, t: &TaskDef) -> Result<(), SeplError> {
    w.str(&t.name);
    w.u32(t.line as u32);
    w.u32(t.params.len() as u32);
    for (p, d) in &t.params {
        w.str(p);
        w.bool(d.is_some());
        if let Some(e) = d { write_expr(w, e)?; }
    }
    w.u32(t.body.len() as u32);
    for s in &t.body {
        write_stmt(w, s)?;
    }
    Ok(())
}

fn read_task_def(r: &mut Reader) -> Result<TaskDef, SeplError> {
    let name = r.str()?;
    let line = r.u32()? as usize;
    let np = r.u32()? as usize;
    let mut params = Vec::with_capacity(np);
    for _ in 0..np {
        let p = r.str()?;
        let d = if r.bool()? { Some(read_expr(r)?) } else { None };
        params.push((p, d));
    }
    let nb = r.u32()? as usize;
    let mut body = Vec::with_capacity(nb);
    for _ in 0..nb { body.push(read_stmt(r)?); }
    Ok(TaskDef { name, params, body, line })
}

fn write_stmt(w: &mut Writer, s: &Stmt) -> Result<(), SeplError> {
    match s {
        Stmt::Say { value, color, color_expr, ending, line } => {
            w.u8(0); w.u32(*line as u32);
            write_expr(w, value)?;
            w.bool(color.is_some());
            if let Some(c) = color { w.str(c); }
            w.bool(color_expr.is_some());
            if let Some(e) = color_expr { write_expr(w, e)?; }
            w.bool(ending.is_some());
            if let Some(e) = ending { write_expr(w, e)?; }
        }
        Stmt::Cls(line) => { w.u8(1); w.u32(*line as u32); }
        Stmt::Assign { target, value, line } => {
            w.u8(2); w.u32(*line as u32);
            write_expr(w, target)?;
            write_expr(w, value)?;
        }
        Stmt::Constant { value, name, line } => {
            w.u8(3); w.str(name); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::If { branches, otherwise, line } => {
            w.u8(4); w.u32(*line as u32);
            w.u32(branches.len() as u32);
            for (cond, body) in branches {
                write_expr(w, cond)?;
                w.u32(body.len() as u32);
                for x in body { write_stmt(w, x)?; }
            }
            w.bool(otherwise.is_some());
            if let Some(b) = otherwise {
                w.u32(b.len() as u32);
                for x in b { write_stmt(w, x)?; }
            }
        }
        Stmt::RepeatTimes { count, body, line } => {
            w.u8(5); w.u32(*line as u32);
            write_expr(w, count)?;
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::RepeatWhile { cond, body, line } => {
            w.u8(6); w.u32(*line as u32);
            write_expr(w, cond)?;
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::RepeatUntil { cond, body, line } => {
            w.u8(7); w.u32(*line as u32);
            write_expr(w, cond)?;
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::ForEach { var, coll, body, line } => {
            w.u8(8); w.str(var); w.u32(*line as u32);
            write_expr(w, coll)?;
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::Skip(line) => { w.u8(9); w.u32(*line as u32); }
        Stmt::StopLoop(line) => { w.u8(10); w.u32(*line as u32); }
        Stmt::TaskDef(t) => { w.u8(11); write_task_def(w, t)?; }
        Stmt::ClassDef(c) => {
            w.u8(12);
            w.str(&c.name); w.u32(c.line as u32);
            w.bool(c.parent.is_some());
            if let Some(p) = &c.parent { w.str(p); }
            w.u32(c.properties.len() as u32);
            for p in &c.properties { w.str(p); }
            w.u32(c.methods.len() as u32);
            for m in &c.methods { write_task_def(w, m)?; }
            w.bool(c.constructor.is_some());
            if let Some(ctor) = &c.constructor { write_task_def(w, ctor)?; }
        }
        Stmt::CreateObject { cls, var, args, kwargs, line } => {
            w.u8(13); w.str(cls); w.str(var); w.u32(*line as u32);
            w.u32(args.len() as u32);
            for a in args { write_expr(w, a)?; }
            w.u32(kwargs.len() as u32);
            for (k, v) in kwargs {
                w.str(k);
                write_expr(w, v)?;
            }
        }
        Stmt::Call { expr, line } => {
            w.u8(14); w.u32(*line as u32);
            write_expr(w, expr)?;
        }
        Stmt::Try { body, handler_var, handler, line } => {
            w.u8(15); w.u32(*line as u32);
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
            w.bool(handler_var.is_some());
            if let Some(v) = handler_var { w.str(v); }
            w.u32(handler.len() as u32);
            for x in handler { write_stmt(w, x)?; }
        }
        Stmt::Raise { message, line } => {
            w.u8(16); w.u32(*line as u32);
            write_expr(w, message)?;
        }
        Stmt::UseModule { name, line } => {
            w.u8(17); w.str(name); w.u32(*line as u32);
        }
        Stmt::Import { module, alias, line } => {
            w.u8(18); w.str(module); w.u32(*line as u32);
            w.bool(alias.is_some());
            if let Some(a) = alias { w.str(a); }
        }
        Stmt::FromImport { module, names, line } => {
            w.u8(19); w.str(module); w.u32(*line as u32);
            w.u32(names.len() as u32);
            for (n, a) in names {
                w.str(n);
                w.bool(a.is_some());
                if let Some(a) = a { w.str(a); }
            }
        }
        Stmt::FileWrite { value, path, append, line } => {
            w.u8(20); w.bool(*append); w.u32(*line as u32);
            write_expr(w, value)?;
            write_expr(w, path)?;
        }
        Stmt::ListAddS { value, list, line } => {
            w.u8(21); w.str(list); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::ListRemoveS { value, list, line } => {
            w.u8(22); w.str(list); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::ListSetItemS { index, list, value, line } => {
            w.u8(23); w.str(list); w.u32(*line as u32);
            write_expr(w, index)?;
            write_expr(w, value)?;
        }
        Stmt::DictSetKeyS { key, dict, value, line } => {
            w.u8(24); w.str(dict); w.u32(*line as u32);
            write_expr(w, key)?;
            write_expr(w, value)?;
        }
        Stmt::DictAddEntryS { key, dict, value, line } => {
            w.u8(25); w.str(dict); w.u32(*line as u32);
            write_expr(w, key)?;
            write_expr(w, value)?;
        }
        Stmt::RemoveKeyS { key, dict, line } => {
            w.u8(26); w.str(dict); w.u32(*line as u32);
            write_expr(w, key)?;
        }
        Stmt::SortS { name, reverse, line } => {
            w.u8(27); w.str(name); w.bool(*reverse); w.u32(*line as u32);
        }
        Stmt::ClearS { name, line } => {
            w.u8(28); w.str(name); w.u32(*line as u32);
        }
        Stmt::CreateProgram { name, line } => {
            w.u8(29); w.str(name); w.u32(*line as u32);
        }
        Stmt::OpenDatabase { name, path, line } => {
            w.u8(30); w.str(name); w.u32(*line as u32);
            write_expr(w, path)?;
        }
        Stmt::CreateTable { table, db, columns, line } => {
            w.u8(31); w.str(table); w.str(db); w.u32(*line as u32);
            w.u32(columns.len() as u32);
            for (n, t, pk) in columns {
                w.str(n);
                w.str(t);
                w.bool(*pk);
            }
        }
        Stmt::InsertRow { table, db, fields, line } => {
            w.u8(32); w.str(table); w.str(db); w.u32(*line as u32);
            w.u32(fields.len() as u32);
            for (n, e) in fields {
                w.str(n);
                write_expr(w, e)?;
            }
        }
        Stmt::Query { db, sql, params, line } => {
            w.u8(33); w.str(db); w.u32(*line as u32);
            write_expr(w, sql)?;
            w.bool(params.is_some());
            if let Some(ps) = params {
                w.u32(ps.len() as u32);
                for e in ps { write_expr(w, e)?; }
            }
        }
        Stmt::FindAll { table, db, cond, line } => {
            w.u8(34); w.str(table); w.str(db); w.u32(*line as u32);
            w.bool(cond.is_some());
            if let Some(c) = cond { write_expr(w, c)?; }
        }
        Stmt::UpdateRow { table, field, value, line } => {
            w.u8(35); w.str(table); w.str(field); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::CreateWindow { name, line } => {
            w.u8(36); w.str(name); w.u32(*line as u32);
        }
        Stmt::CreateLayout { kind, name, parent, line } => {
            w.u8(37); w.str(kind); w.str(name); w.u32(*line as u32);
            w.bool(parent.is_some());
            if let Some(p) = parent { w.str(p); }
        }
        Stmt::AddControl { kind, name, target, text, align, line } => {
            w.u8(38); w.str(kind); w.str(target); w.u32(*line as u32);
            w.bool(name.is_some());
            if let Some(n) = name { w.str(n); }
            w.bool(text.is_some());
            if let Some(t) = text { write_expr(w, t)?; }
            w.bool(align.is_some());
            if let Some(a) = align { w.str(a); }
        }
        Stmt::AddMenu { name, label, line } => {
            w.u8(39); w.str(name); w.u32(*line as u32);
            w.bool(label.is_some());
            if let Some(l) = label { write_expr(w, l)?; }
        }
        Stmt::AddMenuItem { menu, label, shortcut, body, line } => {
            w.u8(40); w.str(menu); w.u32(*line as u32);
            write_expr(w, label)?;
            w.bool(shortcut.is_some());
            if let Some(s) = shortcut { write_expr(w, s)?; }
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::AddSubmenu { name, label, parent, line } => {
            w.u8(41); w.str(name); w.str(parent); w.u32(*line as u32);
            w.bool(label.is_some());
            if let Some(l) = label { write_expr(w, l)?; }
        }
        Stmt::MenuSeparator { menu, line } => {
            w.u8(42); w.str(menu); w.u32(*line as u32);
        }
        Stmt::MsgBox { kind, message, line } => {
            w.u8(43); w.str(kind); w.u32(*line as u32);
            write_expr(w, message)?;
        }
        Stmt::RemoveTab { tab, notebook, line } => {
            w.u8(44); w.str(tab); w.str(notebook); w.u32(*line as u32);
        }
        Stmt::ClearMenu { menu, line } => {
            w.u8(45); w.str(menu); w.u32(*line as u32);
        }
        Stmt::AddTool { toolbar, name, label, icon, shortcut, body, line } => {
            w.u8(46); w.str(toolbar); w.str(name); w.u32(*line as u32);
            w.bool(label.is_some());
            if let Some(l) = label { write_expr(w, l)?; }
            w.bool(icon.is_some());
            if let Some(i) = icon { write_expr(w, i)?; }
            w.bool(shortcut.is_some());
            if let Some(s) = shortcut { write_expr(w, s)?; }
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::CreateStatusbar { name, win, fields, line } => {
            w.u8(47); w.str(name); w.u32(*fields as u32); w.u32(*line as u32);
            w.bool(win.is_some());
            if let Some(w2) = win { w.str(w2); }
        }
        Stmt::SetWindowProp { window, prop, value, line } => {
            w.u8(48); w.str(window); w.str(prop); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::SetControlProp { control, prop, value, line } => {
            w.u8(49); w.str(control); w.str(prop); w.u32(*line as u32);
            write_expr(w, value)?;
        }
        Stmt::ShowWindow { name, line } => {
            w.u8(50); w.str(name); w.u32(*line as u32);
        }
        Stmt::CloseWindow { name, line } => {
            w.u8(51); w.str(name); w.u32(*line as u32);
        }
        Stmt::CenterWindow { name, line } => {
            w.u8(52); w.str(name); w.u32(*line as u32);
        }
        Stmt::AutofitWindow { name, line } => {
            w.u8(53); w.str(name); w.u32(*line as u32);
        }
        Stmt::CancelClose(line) => { w.u8(54); w.u32(*line as u32); }
        Stmt::BindEvent { widget, event, body, line } => {
            w.u8(55); w.str(widget); w.str(event); w.u32(*line as u32);
            w.u32(body.len() as u32);
            for x in body { write_stmt(w, x)?; }
        }
        Stmt::EditorEditOp { widget, op, line } => {
            w.u8(56); w.str(widget); w.str(op); w.u32(*line as u32);
        }
        Stmt::GoToLine { widget, line_no, line } => {
            w.u8(57); w.str(widget); w.u32(*line as u32);
            write_expr(w, line_no)?;
        }
        Stmt::EditorSelectRange { widget, start, end, line } => {
            w.u8(64); w.str(widget); w.u32(*line as u32);
            write_expr(w, start)?;
            write_expr(w, end)?;
        }
        Stmt::RunEventLoop { name, line } => {
            w.u8(58); w.u32(*line as u32);
            w.bool(name.is_some());
            if let Some(n) = name { w.str(n); }
        }
        Stmt::AddColumn { table, db, name, ty, primary_key, line } => {
            w.u8(59); w.str(table); w.str(db); w.str(name); w.str(ty);
            w.bool(*primary_key); w.u32(*line as u32);
        }
        Stmt::UpdateRows { table, db, sets, line } => {
            w.u8(60); w.str(table); w.str(db); w.u32(*line as u32);
            w.u32(sets.len() as u32);
            for (f, v, c) in sets {
                w.str(f);
                write_expr(w, v)?;
                w.bool(c.is_some());
                if let Some(c) = c { write_expr(w, c)?; }
            }
        }
        Stmt::DeleteRows { table, db, cond, line } => {
            w.u8(61); w.str(table); w.str(db); w.u32(*line as u32);
            w.bool(cond.is_some());
            if let Some(c) = cond { write_expr(w, c)?; }
        }
        Stmt::CloseDatabase { name, line } => {
            w.u8(62); w.str(name); w.u32(*line as u32);
        }
    }
    Ok(())
}

fn read_stmt(r: &mut Reader) -> Result<Stmt, SeplError> {
    let __t = r.u8()?;
    Ok(match __t {
        0 => {
            let line = r.u32()? as usize;
            let value = read_expr(r)?;
            let color = if r.bool()? { Some(r.str()?) } else { None };
            let color_expr = if r.bool()? { Some(read_expr(r)?) } else { None };
            let ending = if r.bool()? { Some(read_expr(r)?) } else { None };
            Stmt::Say { value, color, color_expr, ending, line }
        }
        1 => Stmt::Cls(r.u32()? as usize),
        2 => {
            let line = r.u32()? as usize;
            let target = read_expr(r)?;
            let value = read_expr(r)?;
            Stmt::Assign { target, value, line }
        }
        3 => {
            let name = r.str()?;
            let line = r.u32()? as usize;
            Stmt::Constant { value: read_expr(r)?, name, line }
        }
        4 => {
            let line = r.u32()? as usize;
            let nb = r.u32()? as usize;
            let mut branches = Vec::with_capacity(nb);
            for _ in 0..nb {
                let cond = read_expr(r)?;
                let n = r.u32()? as usize;
                let mut body = Vec::with_capacity(n);
                for _ in 0..n { body.push(read_stmt(r)?); }
                branches.push((cond, body));
            }
            let otherwise = if r.bool()? {
                let n = r.u32()? as usize;
                let mut body = Vec::with_capacity(n);
                for _ in 0..n { body.push(read_stmt(r)?); }
                Some(body)
            } else {
                None
            };
            Stmt::If { branches, otherwise, line }
        }
        5 => {
            let line = r.u32()? as usize;
            let count = read_expr(r)?;
            let n = r.u32()? as usize;
            let mut body = Vec::with_capacity(n);
            for _ in 0..n { body.push(read_stmt(r)?); }
            Stmt::RepeatTimes { count, body, line }
        }
        6 => {
            let line = r.u32()? as usize;
            let cond = read_expr(r)?;
            let n = r.u32()? as usize;
            let mut body = Vec::with_capacity(n);
            for _ in 0..n { body.push(read_stmt(r)?); }
            Stmt::RepeatWhile { cond, body, line }
        }
        7 => {
            let line = r.u32()? as usize;
            let cond = read_expr(r)?;
            let n = r.u32()? as usize;
            let mut body = Vec::with_capacity(n);
            for _ in 0..n { body.push(read_stmt(r)?); }
            Stmt::RepeatUntil { cond, body, line }
        }
        8 => {
            let var = r.str()?;
            let line = r.u32()? as usize;
            let coll = read_expr(r)?;
            let n = r.u32()? as usize;
            let mut body = Vec::with_capacity(n);
            for _ in 0..n { body.push(read_stmt(r)?); }
            Stmt::ForEach { var, coll, body, line }
        }
        9 => Stmt::Skip(r.u32()? as usize),
        10 => Stmt::StopLoop(r.u32()? as usize),
        11 => Stmt::TaskDef(read_task_def(r)?),
        12 => {
            let name = r.str()?;
            let line = r.u32()? as usize;
            let parent = if r.bool()? { Some(r.str()?) } else { None };
            let np = r.u32()? as usize;
            let mut properties = Vec::with_capacity(np);
            for _ in 0..np { properties.push(r.str()?); }
            let nm = r.u32()? as usize;
            let mut methods = Vec::with_capacity(nm);
            for _ in 0..nm { methods.push(read_task_def(r)?); }
            let constructor = if r.bool()? { Some(read_task_def(r)?) } else { None };
            Stmt::ClassDef(ClassDef { name, parent, properties, methods, constructor, line })
        }
        13 => {
            let cls = r.str()?;
            let var = r.str()?;
            let line = r.u32()? as usize;
            let na = r.u32()? as usize;
            let mut args = Vec::with_capacity(na);
            for _ in 0..na { args.push(read_expr(r)?); }
            let nk = r.u32()? as usize;
            let mut kwargs = Vec::with_capacity(nk);
            for _ in 0..nk {
                let k = r.str()?;
                kwargs.push((k, read_expr(r)?));
            }
            Stmt::CreateObject { cls, var, args, kwargs, line }
        }
        14 => {
            let line = r.u32()? as usize;
            Stmt::Call { expr: read_expr(r)?, line }
        }
        15 => {
            let line = r.u32()? as usize;
            let nb = r.u32()? as usize;
            let mut body = Vec::with_capacity(nb);
            for _ in 0..nb { body.push(read_stmt(r)?); }
            let handler_var = if r.bool()? { Some(r.str()?) } else { None };
            let nh = r.u32()? as usize;
            let mut handler = Vec::with_capacity(nh);
            for _ in 0..nh { handler.push(read_stmt(r)?); }
            Stmt::Try { body, handler_var, handler, line }
        }
        16 => {
            let line = r.u32()? as usize;
            Stmt::Raise { message: read_expr(r)?, line }
        }
        17 => Stmt::UseModule { name: r.str()?, line: r.u32()? as usize },
        18 => {
            let module = r.str()?;
            let line = r.u32()? as usize;
            let alias = if r.bool()? { Some(r.str()?) } else { None };
            Stmt::Import { module, alias, line }
        }
        19 => {
            let module = r.str()?;
            let line = r.u32()? as usize;
            let nn = r.u32()? as usize;
            let mut names = Vec::with_capacity(nn);
            for _ in 0..nn {
                let n = r.str()?;
                let a = if r.bool()? { Some(r.str()?) } else { None };
                names.push((n, a));
            }
            Stmt::FromImport { module, names, line }
        }
        20 => {
            let append = r.bool()?;
            let line = r.u32()? as usize;
            let value = read_expr(r)?;
            let path = read_expr(r)?;
            Stmt::FileWrite { value, path, append, line }
        }
        21 => {
            let list = r.str()?;
            let line = r.u32()? as usize;
            Stmt::ListAddS { value: read_expr(r)?, list, line }
        }
        22 => {
            let list = r.str()?;
            let line = r.u32()? as usize;
            Stmt::ListRemoveS { value: read_expr(r)?, list, line }
        }
        23 => {
            let list = r.str()?;
            let line = r.u32()? as usize;
            let index = read_expr(r)?;
            let value = read_expr(r)?;
            Stmt::ListSetItemS { index, list, value, line }
        }
        24 => {
            let dict = r.str()?;
            let line = r.u32()? as usize;
            let key = read_expr(r)?;
            let value = read_expr(r)?;
            Stmt::DictSetKeyS { key, dict, value, line }
        }
        25 => {
            let dict = r.str()?;
            let line = r.u32()? as usize;
            let key = read_expr(r)?;
            let value = read_expr(r)?;
            Stmt::DictAddEntryS { key, dict, value, line }
        }
        26 => {
            let dict = r.str()?;
            let line = r.u32()? as usize;
            Stmt::RemoveKeyS { key: read_expr(r)?, dict, line }
        }
        27 => {
            let name = r.str()?;
            let reverse = r.bool()?;
            let line = r.u32()? as usize;
            Stmt::SortS { name, reverse, line }
        }
        28 => Stmt::ClearS { name: r.str()?, line: r.u32()? as usize },
        29 => Stmt::CreateProgram { name: r.str()?, line: r.u32()? as usize },
        30 => {
            let name = r.str()?;
            let line = r.u32()? as usize;
            Stmt::OpenDatabase { name, path: read_expr(r)?, line }
        }
        31 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let nc = r.u32()? as usize;
            let mut columns = Vec::with_capacity(nc);
            for _ in 0..nc {
                let n = r.str()?;
                let t = r.str()?;
                let pk = r.bool()?;
                columns.push((n, t, pk));
            }
            Stmt::CreateTable { table, db, columns, line }
        }
        32 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let nf = r.u32()? as usize;
            let mut fields = Vec::with_capacity(nf);
            for _ in 0..nf {
                let n = r.str()?;
                fields.push((n, read_expr(r)?));
            }
            Stmt::InsertRow { table, db, fields, line }
        }
        33 => {
            let db = r.str()?;
            let line = r.u32()? as usize;
            let sql = read_expr(r)?;
            let params = if r.bool()? {
                let np = r.u32()? as usize;
                let mut ps = Vec::with_capacity(np);
                for _ in 0..np { ps.push(read_expr(r)?); }
                Some(ps)
            } else {
                None
            };
            Stmt::Query { db, sql, params, line }
        }
        34 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let cond = if r.bool()? { Some(read_expr(r)?) } else { None };
            Stmt::FindAll { table, db, cond, line }
        }
        35 => {
            let table = r.str()?;
            let field = r.str()?;
            let line = r.u32()? as usize;
            Stmt::UpdateRow { table, field, value: read_expr(r)?, line }
        }
        36 => Stmt::CreateWindow { name: r.str()?, line: r.u32()? as usize },
        37 => {
            let kind = r.str()?;
            let name = r.str()?;
            let line = r.u32()? as usize;
            let parent = if r.bool()? { Some(r.str()?) } else { None };
            Stmt::CreateLayout { kind, name, parent, line }
        }
        38 => {
            let kind = r.str()?;
            let target = r.str()?;
            let line = r.u32()? as usize;
            let name = if r.bool()? { Some(r.str()?) } else { None };
            let text = if r.bool()? { Some(read_expr(r)?) } else { None };
            let align = if r.bool()? { Some(r.str()?) } else { None };
            Stmt::AddControl { kind, name, target, text, align, line }
        }
        39 => {
            let name = r.str()?;
            let line = r.u32()? as usize;
            let label = if r.bool()? { Some(read_expr(r)?) } else { None };
            Stmt::AddMenu { name, label, line }
        }
        40 => {
            let menu = r.str()?;
            let line = r.u32()? as usize;
            let label = read_expr(r)?;
            let shortcut = if r.bool()? { Some(read_expr(r)?) } else { None };
            let nb = r.u32()? as usize;
            let mut body = Vec::with_capacity(nb);
            for _ in 0..nb { body.push(read_stmt(r)?); }
            Stmt::AddMenuItem { menu, label, shortcut, body, line }
        }
        41 => {
            let name = r.str()?;
            let parent = r.str()?;
            let line = r.u32()? as usize;
            let label = if r.bool()? { Some(read_expr(r)?) } else { None };
            Stmt::AddSubmenu { name, label, parent, line }
        }
        42 => Stmt::MenuSeparator { menu: r.str()?, line: r.u32()? as usize },
        43 => {
            let kind = r.str()?;
            let line = r.u32()? as usize;
            Stmt::MsgBox { kind, message: read_expr(r)?, line }
        }
        44 => Stmt::RemoveTab {
            tab: r.str()?, notebook: r.str()?, line: r.u32()? as usize,
        },
        45 => Stmt::ClearMenu { menu: r.str()?, line: r.u32()? as usize },
        46 => {
            let toolbar = r.str()?;
            let name = r.str()?;
            let line = r.u32()? as usize;
            let label = if r.bool()? { Some(read_expr(r)?) } else { None };
            let icon = if r.bool()? { Some(read_expr(r)?) } else { None };
            let shortcut = if r.bool()? { Some(read_expr(r)?) } else { None };
            let nb = r.u32()? as usize;
            let mut body = Vec::with_capacity(nb);
            for _ in 0..nb { body.push(read_stmt(r)?); }
            Stmt::AddTool { toolbar, name, label, icon, shortcut, body, line }
        }
        47 => {
            let name = r.str()?;
            let fields = r.u32()? as usize;
            let line = r.u32()? as usize;
            let win = if r.bool()? { Some(r.str()?) } else { None };
            Stmt::CreateStatusbar { name, win, fields, line }
        }
        48 => {
            let window = r.str()?;
            let prop = r.str()?;
            let line = r.u32()? as usize;
            Stmt::SetWindowProp { window, prop, value: read_expr(r)?, line }
        }
        49 => {
            let control = r.str()?;
            let prop = r.str()?;
            let line = r.u32()? as usize;
            Stmt::SetControlProp { control, prop, value: read_expr(r)?, line }
        }
        50 => Stmt::ShowWindow { name: r.str()?, line: r.u32()? as usize },
        51 => Stmt::CloseWindow { name: r.str()?, line: r.u32()? as usize },
        52 => Stmt::CenterWindow { name: r.str()?, line: r.u32()? as usize },
        53 => Stmt::AutofitWindow { name: r.str()?, line: r.u32()? as usize },
        54 => Stmt::CancelClose(r.u32()? as usize),
        55 => {
            let widget = r.str()?;
            let event = r.str()?;
            let line = r.u32()? as usize;
            let nb = r.u32()? as usize;
            let mut body = Vec::with_capacity(nb);
            for _ in 0..nb { body.push(read_stmt(r)?); }
            Stmt::BindEvent { widget, event, body, line }
        }
        56 => {
            let widget = r.str()?;
            let op = r.str()?;
            let line = r.u32()? as usize;
            Stmt::EditorEditOp { widget, op, line }
        }
        57 => {
            let widget = r.str()?;
            let line = r.u32()? as usize;
            Stmt::GoToLine { widget, line_no: read_expr(r)?, line }
        }
        64 => {
            let widget = r.str()?;
            let line = r.u32()? as usize;
            let start = read_expr(r)?;
            let end = read_expr(r)?;
            Stmt::EditorSelectRange { widget, start, end, line }
        }
        58 => {
            let line = r.u32()? as usize;
            let name = if r.bool()? { Some(r.str()?) } else { None };
            Stmt::RunEventLoop { name, line }
        }
        59 => {
            let table = r.str()?;
            let db = r.str()?;
            let name = r.str()?;
            let ty = r.str()?;
            let primary_key = r.bool()?;
            let line = r.u32()? as usize;
            Stmt::AddColumn { table, db, name, ty, primary_key, line }
        }
        60 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let ns = r.u32()? as usize;
            let mut sets = Vec::with_capacity(ns);
            for _ in 0..ns {
                let f = r.str()?;
                let v = read_expr(r)?;
                let c = if r.bool()? { Some(read_expr(r)?) } else { None };
                sets.push((f, v, c));
            }
            Stmt::UpdateRows { table, db, sets, line }
        }
        61 => {
            let table = r.str()?;
            let db = r.str()?;
            let line = r.u32()? as usize;
            let cond = if r.bool()? { Some(read_expr(r)?) } else { None };
            Stmt::DeleteRows { table, db, cond, line }
        }
        62 => Stmt::CloseDatabase { name: r.str()?, line: r.u32()? as usize },
        _ => return Err(file_err("Corrupt bytecode file (bad statement)")),
    })
}

fn write_instr(w: &mut Writer, i: &Instr) -> Result<(), SeplError> {
    fn tag(w: &mut Writer, t: u8, a: u32) {
        w.u8(t);
        w.u32(a);
    }
    match i {
        Instr::Const(c) => tag(w, 0, *c),
        Instr::Null => w.u8(1),
        Instr::LoadSlot(s) => tag(w, 2, *s),
        Instr::LoadName(n) => tag(w, 3, *n),
        Instr::StoreSlot(s) => tag(w, 4, *s),
        Instr::SetSlot(s) => tag(w, 5, *s),
        Instr::StoreName(n) => tag(w, 6, *n),
        Instr::StoreTop(n) => tag(w, 7, *n),
        Instr::StoreEnv(n) => tag(w, 8, *n),
        Instr::Pop => w.u8(9),
        Instr::BinOp(op) => { w.u8(10); w.u8(*op); }
        Instr::Not => w.u8(11),
        Instr::Neg => w.u8(12),
        Instr::Jump(t) => tag(w, 13, *t),
        Instr::JumpIfFalse(t) => tag(w, 14, *t),
        Instr::JumpIfFalsePushFalse(t) => tag(w, 15, *t),
        Instr::JumpIfTruePushTrue(t) => tag(w, 16, *t),
        Instr::RepeatEnter(e) => tag(w, 17, *e),
        Instr::RepeatNext(s, e) => { w.u8(18); w.u32(*s); w.u32(*e); }
        Instr::LoopPop => w.u8(19),
        Instr::ForInit(e) => tag(w, 20, *e),
        Instr::ForNext(e, n) => { w.u8(21); w.u32(*e); w.u32(*n); }
        Instr::UntilCheck(e) => tag(w, 22, *e),
        Instr::CallTask(t, a) => { w.u8(23); w.u32(*t); w.u8(*a); }
        Instr::CallNamed(n, a) => { w.u8(24); w.u32(*n); w.u8(*a); }
        Instr::MethodCall(n, a) => { w.u8(25); w.u32(*n); w.u8(*a); }
        Instr::GetAttr(n) => tag(w, 26, *n),
        Instr::MakeList(n) => tag(w, 27, *n),
        Instr::MakeDict(n) => tag(w, 28, *n),
        Instr::ItemRead(o) => tag(w, 29, *o),
        Instr::ItemWrite(o) => tag(w, 30, *o),
        Instr::CountIn => w.u8(31),
        Instr::KeysOf => w.u8(32),
        Instr::ValuesOf => w.u8(33),
        Instr::DictReadKey(o) => tag(w, 34, *o),
        Instr::DictSetKey(o) => tag(w, 35, *o),
        Instr::ListAdd(o) => tag(w, 36, *o),
        Instr::ListRemove(o) => tag(w, 37, *o),
        Instr::RemoveKey(o) => tag(w, 38, *o),
        Instr::SortAsc(o) => tag(w, 39, *o),
        Instr::SortReverse(o) => tag(w, 40, *o),
        Instr::ClearName(o) => tag(w, 41, *o),
        Instr::FirstItem(o) => tag(w, 42, *o),
        Instr::LastItem(o) => tag(w, 51, *o),
        Instr::Say => w.u8(43),
        Instr::FileExists => w.u8(44),
        Instr::FileRead => w.u8(45),
        Instr::TryBegin(c) => tag(w, 46, *c),
        Instr::TryEnd => w.u8(47),
        Instr::Return => w.u8(48),
        Instr::ExecStmt(s) => tag(w, 49, *s),
        Instr::EvalNode(e) => tag(w, 50, *e),
    }
    Ok(())
}

fn read_instr(r: &mut Reader) -> Result<Instr, SeplError> {
    let t = r.u8()?;
    Ok(match t {
        0 => Instr::Const(r.u32()?),
        1 => Instr::Null,
        2 => Instr::LoadSlot(r.u32()?),
        3 => Instr::LoadName(r.u32()?),
        4 => Instr::StoreSlot(r.u32()?),
        5 => Instr::SetSlot(r.u32()?),
        6 => Instr::StoreName(r.u32()?),
        7 => Instr::StoreTop(r.u32()?),
        8 => Instr::StoreEnv(r.u32()?),
        9 => Instr::Pop,
        10 => Instr::BinOp(r.u8()?),
        11 => Instr::Not,
        12 => Instr::Neg,
        13 => Instr::Jump(r.u32()?),
        14 => Instr::JumpIfFalse(r.u32()?),
        15 => Instr::JumpIfFalsePushFalse(r.u32()?),
        16 => Instr::JumpIfTruePushTrue(r.u32()?),
        17 => Instr::RepeatEnter(r.u32()?),
        18 => Instr::RepeatNext(r.u32()?, r.u32()?),
        19 => Instr::LoopPop,
        20 => Instr::ForInit(r.u32()?),
        21 => Instr::ForNext(r.u32()?, r.u32()?),
        22 => Instr::UntilCheck(r.u32()?),
        23 => Instr::CallTask(r.u32()?, r.u8()?),
        24 => Instr::CallNamed(r.u32()?, r.u8()?),
        25 => Instr::MethodCall(r.u32()?, r.u8()?),
        26 => Instr::GetAttr(r.u32()?),
        27 => Instr::MakeList(r.u32()?),
        28 => Instr::MakeDict(r.u32()?),
        29 => Instr::ItemRead(r.u32()?),
        30 => Instr::ItemWrite(r.u32()?),
        31 => Instr::CountIn,
        32 => Instr::KeysOf,
        33 => Instr::ValuesOf,
        34 => Instr::DictReadKey(r.u32()?),
        35 => Instr::DictSetKey(r.u32()?),
        36 => Instr::ListAdd(r.u32()?),
        37 => Instr::ListRemove(r.u32()?),
        38 => Instr::RemoveKey(r.u32()?),
        39 => Instr::SortAsc(r.u32()?),
        40 => Instr::SortReverse(r.u32()?),
        41 => Instr::ClearName(r.u32()?),
        42 => Instr::FirstItem(r.u32()?),
        51 => Instr::LastItem(r.u32()?),
        43 => Instr::Say,
        44 => Instr::FileExists,
        45 => Instr::FileRead,
        46 => Instr::TryBegin(r.u32()?),
        47 => Instr::TryEnd,
        48 => Instr::Return,
        49 => Instr::ExecStmt(r.u32()?),
        50 => Instr::EvalNode(r.u32()?),
        _ => return Err(file_err("Corrupt bytecode file (bad instruction)")),
    })
}

pub fn save_module(module: &Module, path: &str) -> PResult<()> {
    let mut w = Writer::new();
    w.buf.extend_from_slice(MAGIC);
    w.u8(VERSION);
    w.u32(module.consts.len() as u32);
    for v in &module.consts {
        write_value(&mut w, v)?;
    }
    w.u32(module.names.len() as u32);
    for n in &module.names {
        w.str(n);
    }
    w.u32(module.code.len() as u32);
    for i in &module.code {
        write_instr(&mut w, i)?;
    }
    w.u32(module.tasks.len() as u32);
    for t in &module.tasks {
        w.str(&t.name);
        w.u32(t.params.len() as u32);
        for (p, d) in &t.params {
            w.str(p);
            match d {
                Some(e) => { w.bool(true); w.u32(*e); }
                None => w.bool(false),
            }
        }
        w.u32(t.slot_names.len() as u32);
        for s in t.slot_names.iter() {
            w.str(s);
        }
        w.u32(t.code.len() as u32);
        for i in t.code.iter() {
            write_instr(&mut w, i)?;
        }
    }
    w.u32(module.stmts.len() as u32);
    for s in &module.stmts {
        write_stmt(&mut w, s)?;
    }
    w.u32(module.exprs.len() as u32);
    for e in &module.exprs {
        write_expr(&mut w, e)?;
    }
    w.u32(module.tree_stmts.len() as u32);
    for s in &module.tree_stmts {
        write_stmt(&mut w, s)?;
    }
    w.u32(module.top_slots.len() as u32);
    for n in &module.top_slots {
        w.str(n);
    }
    w.u32(module.top_env_names.len() as u32);
    for n in &module.top_env_names {
        w.str(n);
    }
    std::fs::write(path, &w.buf)
        .map_err(|e| file_err(format!("Cannot write '{}': {}", path, e)))?;
    Ok(())
}

pub fn load_module(path: &str) -> PResult<Module> {
    let bytes = std::fs::read(path)
        .map_err(|e| file_err(format!("Cannot read '{}': {}", path, e)))?;
    if bytes.len() < 6 || &bytes[0..5] != MAGIC {
        return Err(file_err(format!("'{}' is not a SEPL bytecode file", path)));
    }
    if bytes[5] != VERSION {
        return Err(file_err(format!(
            "'{}' was compiled by a different SEPL version", path)));
    }
    let mut r = Reader { buf: &bytes, pos: 6 };
    let nconsts = r.u32()? as usize;
    let mut consts = Vec::with_capacity(nconsts);
    for _ in 0..nconsts {
        consts.push(read_value(&mut r)?);
    }
    let nnames = r.u32()? as usize;
    let mut names = Vec::with_capacity(nnames);
    for _ in 0..nnames {
        names.push(r.str()?);
    }
    let ncode = r.u32()? as usize;
    let mut code = Vec::with_capacity(ncode);
    for _ in 0..ncode {
        code.push(read_instr(&mut r)?);
    }
    let ntasks = r.u32()? as usize;
    let mut tasks: Vec<Rc<TaskCode>> = Vec::with_capacity(ntasks);
    let mut task_index = HashMap::new();
    for _ in 0..ntasks {
        let name = r.str()?;
        let np = r.u32()? as usize;
        let mut params = Vec::with_capacity(np);
        for _ in 0..np {
            let p = r.str()?;
            let d = if r.bool()? { Some(r.u32()?) } else { None };
            params.push((p, d));
        }
        let ns = r.u32()? as usize;
        let mut slot_names = Vec::with_capacity(ns);
        for _ in 0..ns {
            slot_names.push(r.str()?);
        }
        let nc = r.u32()? as usize;
        let mut tcode = Vec::with_capacity(nc);
        for _ in 0..nc {
            tcode.push(read_instr(&mut r)?);
        }
        task_index.insert(name.clone(), tasks.len() as u32);
        tasks.push(Rc::new(TaskCode {
            name,
            params,
            slot_names: Rc::new(slot_names),
            code: Rc::new(tcode),
        }));
    }
    let nstmts = r.u32()? as usize;
    let mut stmts = Vec::with_capacity(nstmts);
    for _ in 0..nstmts {
        stmts.push(read_stmt(&mut r)?);
    }
    let nexprs = r.u32()? as usize;
    let mut exprs = Vec::with_capacity(nexprs);
    for _ in 0..nexprs {
        exprs.push(read_expr(&mut r)?);
    }
    let ntree = r.u32()? as usize;
    let mut tree_stmts = Vec::with_capacity(ntree);
    for _ in 0..ntree {
        tree_stmts.push(read_stmt(&mut r)?);
    }
    let ntop = r.u32()? as usize;
    let mut top_slots = Vec::with_capacity(ntop);
    for _ in 0..ntop {
        top_slots.push(r.str()?);
    }
    let nenv = r.u32()? as usize;
    let mut top_env_names = Vec::with_capacity(nenv);
    for _ in 0..nenv {
        top_env_names.push(r.str()?);
    }
    Ok(Module {
        consts,
        names,
        code,
        tasks,
        task_index,
        stmts,
        exprs,
        tree_stmts,
        top_slots,
        top_env_names,
    })
}
