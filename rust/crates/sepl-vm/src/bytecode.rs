//! Bytecode compiler + stack VM (`--bytecode`): compiles a parsed program to
//! a flat instruction stream and executes it on slot-based frames. Names the
//! compiler cannot slot statically (dynamic globals, tree-walker fallbacks)
//! resolve through the interpreter's variable maps. Statements the compiler
//! does not lower (GUI, database, imports) fall back to the tree-walking
//! interpreter via `ExecStmt`, so full conformance is preserved.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use sepl_ast::{Expr, Stmt};
use crate::value::{SeplError, Value};
use crate::{Interpreter, PResult, Vars};

// ---------------------------------------------------------------- instructions

#[derive(Debug, Clone)]
pub enum Instr {
    Const(u32),
    Null,
    LoadSlot(u32),
    LoadName(u32),
    StoreSlot(u32),
    SetSlot(u32),
    StoreName(u32),
    StoreTop(u32),
    StoreEnv(u32),
    Pop,
    BinOp(u8),
    Not,
    Neg,
    Jump(u32),
    JumpIfFalse(u32),
    JumpIfFalsePushFalse(u32),
    JumpIfTruePushTrue(u32),
    RepeatEnter(u32),
    RepeatNext(u32, u32),
    LoopPop,
    ForInit(u32),
    ForNext(u32, u32),
    UntilCheck(u32),
    CallTask(u32, u8),
    CallNamed(u32, u8),
    MethodCall(u32, u8),
    GetAttr(u32),
    MakeList(u32),
    MakeDict(u32),
    ItemRead(u32),
    ItemWrite(u32),
    CountIn,
    KeysOf,
    ValuesOf,
    DictReadKey(u32),
    DictSetKey(u32),
    ListAdd(u32),
    ListRemove(u32),
    RemoveKey(u32),
    SortAsc(u32),
    SortReverse(u32),
    ClearName(u32),
    FirstItem(u32),
    LastItem(u32),
    Say,
    FileExists,
    FileRead,
    TryBegin(u32),
    TryEnd,
    Return,
    ExecStmt(u32),
    EvalNode(u32),
}

#[derive(Debug, Clone)]
pub struct TaskCode {
    pub name: String,
    pub params: Vec<(String, Option<u32>)>,
    pub slot_names: Rc<Vec<String>>,
    pub code: Rc<Vec<Instr>>,
}

#[derive(Debug, Clone, Default)]
pub struct Module {
    pub consts: Vec<Value>,
    pub names: Vec<String>,
    pub code: Vec<Instr>,
    pub tasks: Vec<Rc<TaskCode>>,
    pub task_index: HashMap<String, u32>,
    pub stmts: Vec<Stmt>,
    pub exprs: Vec<Expr>,
    pub tree_stmts: Vec<Stmt>,
    pub top_slots: Vec<String>,
    pub top_env_names: Vec<String>,
}

// ---------------------------------------------------------------- compiler

struct LoopCtx {
    patches: Vec<(u32, u8)>,
}

struct Compiler {
    module: Module,
    loops: Vec<LoopCtx>,
    in_task: bool,
    top_slot_index: HashMap<String, u32>,
    top_env_names: HashSet<String>,
    task_slot_index: Option<(Vec<String>, HashMap<String, u32>)>,
}

pub fn compile(program: &[Stmt]) -> Result<Module, SeplError> {
    let mut c = Compiler {
        module: Module::default(),
        loops: Vec::new(),
        in_task: false,
        top_slot_index: HashMap::new(),
        top_env_names: HashSet::new(),
        task_slot_index: None,
    };
    c.collect_top_names(program);
    c.pre_scan(program);
    c.stmts(program)?;
    Ok(c.module)
}

fn se(line: usize, message: impl Into<String>) -> SeplError {
    SeplError::runtime(message, line).with_code("E1000", None)
}

fn ident_of(e: &Expr) -> Option<&str> {
    match e {
        Expr::Ident(name, _) => Some(name),
        _ => None,
    }
}

fn collect_assigned(body: &[Stmt], env: &mut Vec<String>, assigned: &mut Vec<String>) {
    fn walk(s: &Stmt, env: &mut Vec<String>, assigned: &mut Vec<String>) {
        match s {
            Stmt::Assign { target: Expr::Ident(n, _), .. } => {
                if !assigned.contains(n) { assigned.push(n.clone()); }
            }
            Stmt::ForEach { var, body, .. } => {
                if !env.contains(var) { env.push(var.clone()); }
                for b in body { walk(b, env, assigned); }
            }
            Stmt::Try { handler_var: Some(hv), body, handler, .. } => {
                if !env.contains(hv) { env.push(hv.clone()); }
                for x in body { walk(x, env, assigned); }
                for x in handler { walk(x, env, assigned); }
            }
            Stmt::Try { handler_var: None, body, handler, .. } => {
                for x in body { walk(x, env, assigned); }
                for x in handler { walk(x, env, assigned); }
            }
            Stmt::If { branches, otherwise, .. } => {
                for (_, b) in branches { for x in b { walk(x, env, assigned); } }
                if let Some(b) = otherwise { for x in b { walk(x, env, assigned); } }
            }
            Stmt::RepeatTimes { body, .. }
            | Stmt::RepeatWhile { body, .. }
            | Stmt::RepeatUntil { body, .. } => {
                for x in body { walk(x, env, assigned); }
            }
            _ => {}
        }
    }
    for s in body { walk(s, env, assigned); }
}

impl Compiler {
    fn collect_top_names(&mut self, program: &[Stmt]) {
        let mut env = Vec::new();
        let mut assigned = Vec::new();
        collect_assigned(program, &mut env, &mut assigned);
        for (i, n) in assigned.iter().enumerate() {
            self.top_slot_index.insert(n.clone(), i as u32);
            self.module.top_slots.push(n.clone());
        }
        self.top_env_names = env.iter().cloned().collect();
        self.module.top_env_names = env;
    }

    fn pre_scan(&mut self, program: &[Stmt]) {
        for s in program {
            if let Stmt::TaskDef(t) = s {
                let ti = self.module.tasks.len() as u32;
                self.module.task_index.insert(t.name.clone(), ti);
                let mut params = Vec::new();
                for (p, d) in &t.params {
                    let di = d.as_ref().map(|e| self.intern_expr(e.clone()));
                    params.push((p.clone(), di));
                }
                let slot_names = Rc::new(Self::task_slots(&params, &t.body));
                self.module.tasks.push(Rc::new(TaskCode {
                    name: t.name.clone(),
                    params,
                    slot_names,
                    code: Rc::new(Vec::new()),
                }));
            }
        }
    }

    fn task_slots(params: &[(String, Option<u32>)], body: &[Stmt]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut env = Vec::new();
        let mut assigned = Vec::new();
        for (p, _) in params {
            assigned.push(p.clone());
        }
        collect_assigned(body, &mut env, &mut assigned);
        for n in assigned {
            if !out.contains(&n) { out.push(n); }
        }
        out
    }

    fn intern_name(&mut self, name: &str) -> u32 {
        if let Some(i) = self.module.names.iter().position(|n| n == name) {
            return i as u32;
        }
        self.module.names.push(name.to_string());
        self.module.names.len() as u32 - 1
    }

    fn intern_stmt(&mut self, s: Stmt) -> u32 {
        self.module.stmts.push(s);
        self.module.stmts.len() as u32 - 1
    }

    fn intern_expr(&mut self, e: Expr) -> u32 {
        self.module.exprs.push(e);
        self.module.exprs.len() as u32 - 1
    }

    fn const_of(&mut self, v: Value) -> u32 {
        self.module.consts.push(v);
        self.module.consts.len() as u32 - 1
    }

    fn emit(&mut self, i: Instr) -> u32 {
        self.module.code.push(i);
        self.module.code.len() as u32 - 1
    }

    fn here(&self) -> u32 {
        self.module.code.len() as u32
    }

    fn patch(&mut self, at: u32, operand: u32, which: u8) {
        let i = &mut self.module.code[at as usize];
        match which {
            1 => if let Instr::Jump(t) = i { *t = operand; }
            2 => if let Instr::JumpIfFalse(t) = i { *t = operand; }
            3 => if let Instr::JumpIfFalsePushFalse(t) = i { *t = operand; }
            4 => if let Instr::JumpIfTruePushTrue(t) = i { *t = operand; }
            5 => if let Instr::RepeatEnter(e) = i { *e = operand; }
            6 => if let Instr::ForInit(e) = i { *e = operand; }
            7 => if let Instr::TryBegin(t) = i { *t = operand; }
            8 => if let Instr::ForNext(e, _) = i { *e = operand; }
            9 => if let Instr::UntilCheck(e) = i { *e = operand; }
            10 => if let Instr::RepeatNext(_, e) = i { *e = operand; }
            _ => {}
        }
    }

    fn load_for(&mut self, name: &str) -> Instr {
        if self.in_task {
            if let Some((_, idx)) = &self.task_slot_index {
                if let Some(&si) = idx.get(name) {
                    return Instr::LoadSlot(si);
                }
            }
        } else if !self.top_env_names.contains(name) {
            if let Some(&si) = self.top_slot_index.get(name) {
                return Instr::LoadSlot(si);
            }
        }
        let ni = self.intern_name(name);
        Instr::LoadName(ni)
    }

    fn store_for(&mut self, name: &str) -> Instr {
        if self.in_task {
            if let Some((_, idx)) = &self.task_slot_index {
                if let Some(&si) = idx.get(name) {
                    return Instr::StoreSlot(si);
                }
            }
        } else if !self.top_env_names.contains(name) {
            if let Some(&si) = self.top_slot_index.get(name) {
                return Instr::StoreSlot(si);
            }
        }
        let ni = self.intern_name(name);
        if self.in_task {
            Instr::StoreName(ni)
        } else {
            Instr::StoreTop(ni)
        }
    }

    fn operand_of(&mut self, name: &str) -> u32 {
        match self.load_for(name) {
            Instr::LoadSlot(si) => 0xF000_0000u32 | si,
            Instr::LoadName(ni) => ni,
            _ => unreachable!(),
        }
    }

    fn stmts(&mut self, body: &[Stmt]) -> Result<(), SeplError> {
        for s in body {
            self.stmt(s)?;
        }
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), SeplError> {
        match s {
            Stmt::Assign { target: Expr::Ident(n, _), value, .. } => {
                if let Expr::Call { name, .. } = value {
                    if name.starts_with("__sepl_") {
                        let idx = self.intern_stmt(s.clone());
                        self.emit(Instr::ExecStmt(idx));
                        return Ok(());
                    }
                }
                self.expr(value)?;
                let i = self.store_for(n);
                self.emit(i);
                Ok(())
            }
            Stmt::Assign { .. } => {
                let idx = self.intern_stmt(s.clone());
                self.emit(Instr::ExecStmt(idx));
                Ok(())
            }
            Stmt::Constant { .. } => {
                let idx = self.intern_stmt(s.clone());
                self.emit(Instr::ExecStmt(idx));
                Ok(())
            }
            Stmt::Say { color: Some(_), .. }
            | Stmt::Say { color_expr: Some(_), .. }
            | Stmt::Say { ending: Some(_), .. } => {
                let idx = self.intern_stmt(s.clone());
                self.emit(Instr::ExecStmt(idx));
                Ok(())
            }
            Stmt::Say { value, .. } => {
                self.expr(value)?;
                self.emit(Instr::Say);
                Ok(())
            }
            Stmt::If { branches, otherwise, .. } => {
                let mut jumps: Vec<u32> = Vec::new();
                for (cond, body) in branches {
                    self.expr(cond)?;
                    let jf = self.emit(Instr::JumpIfFalse(0));
                    self.stmts(body)?;
                    let j = self.emit(Instr::Jump(0));
                    jumps.push(j);
                    self.patch(jf, self.here(), 2);
                }
                if let Some(body) = otherwise {
                    self.stmts(body)?;
                }
                let end = self.here();
                for j in jumps {
                    self.patch(j, end, 1);
                }
                Ok(())
            }
            Stmt::RepeatTimes { count, body, line } => {
                self.expr(count)?;
                let enter = self.emit(Instr::RepeatEnter(0));
                let start = self.here();
                self.loops.push(LoopCtx { patches: Vec::new() });
                self.stmts(body)?;
                let ctx = self.loops.pop().unwrap();
                let next = self.emit(Instr::RepeatNext(start, 0));
                let lp = self.emit(Instr::LoopPop);
                let end = lp + 1;
                self.patch(enter, end, 5);
                self.patch(next, end, 10);
                self.apply_patches(&ctx, next, end);
                let _ = line;
                Ok(())
            }
            Stmt::RepeatWhile { cond, body, .. } => {
                let cond_start = self.here();
                self.loops.push(LoopCtx { patches: Vec::new() });
                self.stmts(body)?;
                let ctx = self.loops.pop().unwrap();
                self.expr(cond)?;
                let jf = self.emit(Instr::JumpIfFalse(0));
                self.emit(Instr::Jump(cond_start));
                let end = self.here();
                self.patch(jf, end, 2);
                self.apply_patches(&ctx, cond_start, end);
                Ok(())
            }
            Stmt::RepeatUntil { cond, body, .. } => {
                let cond_start = self.here();
                self.loops.push(LoopCtx { patches: Vec::new() });
                self.stmts(body)?;
                let ctx = self.loops.pop().unwrap();
                self.expr(cond)?;
                let jt = self.emit(Instr::UntilCheck(0));
                self.emit(Instr::Jump(cond_start));
                let end = self.here();
                self.patch(jt, end, 9);
                self.apply_patches(&ctx, cond_start, end);
                Ok(())
            }
            Stmt::ForEach { var, coll, body, .. } => {
                self.expr(coll)?;
                let init = self.emit(Instr::ForInit(0));
                let loop_start = self.here();
                self.loops.push(LoopCtx { patches: Vec::new() });
                let op = self.operand_of(var);
                let next = self.emit(Instr::ForNext(0, op));
                self.stmts(body)?;
                self.emit(Instr::Jump(loop_start));
                let ctx = self.loops.pop().unwrap();
                let lp = self.emit(Instr::LoopPop);
                let end = lp + 1;
                self.patch(init, end, 6);
                self.patch(next, end, 8);
                self.apply_patches(&ctx, loop_start, end);
                Ok(())
            }
            Stmt::Skip(line) => {
                if self.loops.is_empty() {
                    return Err(se(*line, "skip this repetition outside a loop"));
                }
                let at = self.emit(Instr::Jump(0));
                let ctx = self.loops.last_mut().unwrap();
                ctx.patches.push((at, 1));
                Ok(())
            }
            Stmt::StopLoop(line) => {
                if self.loops.is_empty() {
                    return Err(se(*line, "stop repeating outside a loop"));
                }
                let at = self.emit(Instr::Jump(0));
                let ctx = self.loops.last_mut().unwrap();
                ctx.patches.push((at, 2));
                Ok(())
            }
            Stmt::Try { body, handler_var, handler, .. } => {
                let tb = self.emit(Instr::TryBegin(0));
                self.stmts(body)?;
                self.emit(Instr::TryEnd);
                let after = self.emit(Instr::Jump(0));
                let catch = self.here();
                self.patch(tb, catch, 7);
                match handler_var {
                    Some(v) => {
                        let i = self.store_for(v);
                        let instr = match i {
                            Instr::StoreSlot(si) => Instr::SetSlot(si),
                            other => other,
                        };
                        self.emit(instr);
                    }
                    None => { self.emit(Instr::Pop); }
                }
                self.stmts(handler)?;
                self.patch(after, self.here(), 1);
                Ok(())
            }
            Stmt::TaskDef(t) => {
                let task_idx = match self.module.task_index.get(&t.name) {
                    Some(&ti) => ti as usize,
                    None => {
                        let ti = self.module.tasks.len();
                        self.module.task_index.insert(t.name.clone(), ti as u32);
                        let mut params = Vec::new();
                        for (p, d) in &t.params {
                            let di = d.as_ref().map(|e| self.intern_expr(e.clone()));
                            params.push((p.clone(), di));
                        }
                        let slot_names = Rc::new(Self::task_slots(&params, &t.body));
                        self.module.tasks.push(Rc::new(TaskCode {
                            name: t.name.clone(),
                            params,
                            slot_names,
                            code: Rc::new(Vec::new()),
                        }));
                        ti
                    }
                };
                self.module.tree_stmts.push(Stmt::TaskDef(t.clone()));
                let saved_code = std::mem::replace(&mut self.module.code, Vec::new());
                let saved_task = self.in_task;
                let saved_slots = self.task_slot_index.take();
                let slot_names = self.module.tasks[task_idx].slot_names.clone();
                let mut slot_map: HashMap<String, u32> = HashMap::new();
                for (i, s) in slot_names.iter().enumerate() {
                    slot_map.insert(s.clone(), i as u32);
                }
                self.task_slot_index = Some(((*slot_names).clone(), slot_map));
                self.in_task = true;
                let r = self.stmts(&t.body);
                self.emit(Instr::Null);
                let task_code = std::mem::replace(&mut self.module.code, saved_code);
                self.in_task = saved_task;
                self.task_slot_index = saved_slots;
                r?;
                let slot_names = self.module.tasks[task_idx].slot_names.clone();
                let params = self.module.tasks[task_idx].params.clone();
                let name = self.module.tasks[task_idx].name.clone();
                self.module.tasks[task_idx] = Rc::new(TaskCode {
                    name,
                    params,
                    slot_names,
                    code: Rc::new(task_code),
                });
                Ok(())
            }
            Stmt::ListAddS { value, list, .. } => {
                self.expr(value)?;
                let op = self.operand_of(list);
                self.emit(Instr::ListAdd(op));
                Ok(())
            }
            Stmt::ListRemoveS { value, list, .. } => {
                self.expr(value)?;
                let op = self.operand_of(list);
                self.emit(Instr::ListRemove(op));
                Ok(())
            }
            Stmt::ListSetItemS { index, list, value, .. } => {
                self.expr(index)?;
                self.expr(value)?;
                let op = self.operand_of(list);
                self.emit(Instr::ItemWrite(op));
                Ok(())
            }
            Stmt::DictSetKeyS { key, dict, value, .. } => {
                self.expr(key)?;
                self.expr(value)?;
                let op = self.operand_of(dict);
                self.emit(Instr::DictSetKey(op));
                Ok(())
            }
            Stmt::DictAddEntryS { key, dict, value, .. } => {
                self.expr(key)?;
                self.expr(value)?;
                let op = self.operand_of(dict);
                self.emit(Instr::DictSetKey(op));
                Ok(())
            }
            Stmt::RemoveKeyS { key, dict, .. } => {
                self.expr(key)?;
                let op = self.operand_of(dict);
                self.emit(Instr::RemoveKey(op));
                Ok(())
            }
            Stmt::SortS { name, reverse, .. } => {
                let op = self.operand_of(name);
                self.emit(if *reverse { Instr::SortReverse(op) } else { Instr::SortAsc(op) });
                Ok(())
            }
            Stmt::ClearS { name, .. } => {
                let op = self.operand_of(name);
                self.emit(Instr::ClearName(op));
                Ok(())
            }
            Stmt::Call { expr, .. } => {
                if let Expr::Call { name, args, .. } = expr {
                    if name == "__sepl_return__" {
                        match args.first() {
                            Some(a) => self.expr(a)?,
                            None => { self.emit(Instr::Null); }
                        }
                        self.emit(Instr::Return);
                        return Ok(());
                    }
                }
                self.expr(expr)?;
                self.emit(Instr::Pop);
                Ok(())
            }
            other => {
                let idx = self.intern_stmt(other.clone());
                self.emit(Instr::ExecStmt(idx));
                Ok(())
            }
        }
    }

    fn apply_patches(&mut self, ctx: &LoopCtx, continue_target: u32, end: u32) {
        for (at, w) in &ctx.patches {
            if *w == 1 {
                self.patch(*at, continue_target, 1);
            } else {
                self.patch(*at, end, 1);
            }
        }
    }

    fn expr(&mut self, e: &Expr) -> Result<(), SeplError> {
        match e {
            Expr::Num(n, _) => {
                let c = self.const_of(crate::value::num(*n));
                self.emit(Instr::Const(c));
            }
            Expr::Str(s, _) => {
                let c = self.const_of(Value::Str(s.clone()));
                self.emit(Instr::Const(c));
            }
            Expr::Bool(b, _) => {
                let c = self.const_of(Value::Bool(*b));
                self.emit(Instr::Const(c));
            }
            Expr::Nothing(_) => { self.emit(Instr::Null); }
            Expr::Ident(n, _) => {
                let i = self.load_for(n);
                self.emit(i);
            }
            Expr::List(items, _) => {
                for i in items { self.expr(i)?; }
                self.emit(Instr::MakeList(items.len() as u32));
            }
            Expr::Dict(pairs, _) => {
                for (k, v) in pairs {
                    self.expr(k)?;
                    self.expr(v)?;
                }
                self.emit(Instr::MakeDict(pairs.len() as u32));
            }
            Expr::BinOp { op, left, right, .. } => {
                if op == "and" {
                    self.expr(left)?;
                    let j = self.emit(Instr::JumpIfFalsePushFalse(0));
                    self.expr(right)?;
                    let j2 = self.emit(Instr::JumpIfFalsePushFalse(0));
                    let c = self.const_of(Value::Bool(true));
                    self.emit(Instr::Const(c));
                    let endj = self.emit(Instr::Jump(0));
                    let end = self.here();
                    self.patch(j, end, 3);
                    self.patch(j2, end, 3);
                    self.patch(endj, end, 1);
                    return Ok(());
                }
                if op == "or" {
                    self.expr(left)?;
                    let j = self.emit(Instr::JumpIfTruePushTrue(0));
                    self.expr(right)?;
                    let j2 = self.emit(Instr::JumpIfTruePushTrue(0));
                    let c = self.const_of(Value::Bool(false));
                    self.emit(Instr::Const(c));
                    let endj = self.emit(Instr::Jump(0));
                    let end = self.here();
                    self.patch(j, end, 4);
                    self.patch(j2, end, 4);
                    self.patch(endj, end, 1);
                    return Ok(());
                }
                self.expr(left)?;
                self.expr(right)?;
                let code: Option<u8> = match op.as_str() {
                    "+" => Some(0), "-" => Some(1), "*" => Some(2), "/" => Some(3),
                    "%" => Some(4), "==" => Some(5), "!=" => Some(6), "<" => Some(7),
                    ">" => Some(8), "<=" => Some(9), ">=" => Some(10), "^" => Some(11),
                    "contains" => Some(12), "hasKey" => Some(13),
                    _ => None,
                };
                match code {
                    Some(c) => { self.emit(Instr::BinOp(c)); }
                    None => {
                        let idx = self.intern_expr(e.clone());
                        self.emit(Instr::EvalNode(idx));
                    }
                }
            }
            Expr::Unary { op, operand, .. } => {
                self.expr(operand)?;
                match op.as_str() {
                    "not" => { self.emit(Instr::Not); }
                    "-" => { self.emit(Instr::Neg); }
                    _ => {
                        let idx = self.intern_expr(e.clone());
                        self.emit(Instr::EvalNode(idx));
                    }
                }
            }
            Expr::Call { name, args, kwargs, module, .. } => {
                if name.starts_with("__sepl_") || kwargs.len() > 0 || module.is_some() {
                    let idx = self.intern_expr(e.clone());
                    self.emit(Instr::EvalNode(idx));
                    return Ok(());
                }
                for a in args { self.expr(a)?; }
                if let Some(&ti) = self.module.task_index.get(name) {
                    self.emit(Instr::CallTask(ti, args.len() as u8));
                } else {
                    let ni = self.intern_name(name);
                    self.emit(Instr::CallNamed(ni, args.len() as u8));
                }
            }
            Expr::MethodCall { obj, attr, args, kwargs, .. } => {
                if kwargs.len() > 0 {
                    let idx = self.intern_expr(e.clone());
                    self.emit(Instr::EvalNode(idx));
                    return Ok(());
                }
                self.expr(obj)?;
                for a in args { self.expr(a)?; }
                let ai = self.intern_name(attr);
                self.emit(Instr::MethodCall(ai, args.len() as u8));
            }
            Expr::Attr { obj, attr, .. } => {
                self.expr(obj)?;
                let ai = self.intern_name(attr);
                self.emit(Instr::GetAttr(ai));
            }
            Expr::ItemIn { index, list, .. } => {
                self.expr(index)?;
                let op = self.operand_of(list);
                self.emit(Instr::ItemRead(op));
            }
            Expr::FirstItemIn { target, .. } if ident_of(target).is_some() => {
                let op = self.operand_of(ident_of(target).unwrap());
                self.emit(Instr::FirstItem(op));
            }
            Expr::LastItemIn { target, .. } if ident_of(target).is_some() => {
                let op = self.operand_of(ident_of(target).unwrap());
                self.emit(Instr::LastItem(op));
            }
            Expr::CountIn { target, .. } => {
                self.expr(target)?;
                self.emit(Instr::CountIn);
            }
            Expr::KeysOf { target, .. } => {
                self.expr(target)?;
                self.emit(Instr::KeysOf);
            }
            Expr::ValuesOf { target, .. } => {
                self.expr(target)?;
                self.emit(Instr::ValuesOf);
            }
            Expr::DictRead { key, dict, .. } => {
                self.expr(key)?;
                let op = self.operand_of(dict);
                self.emit(Instr::DictReadKey(op));
            }
            Expr::FileExists { path, .. } => {
                self.expr(path)?;
                self.emit(Instr::FileExists);
            }
            Expr::FileRead { path, .. } => {
                self.expr(path)?;
                self.emit(Instr::FileRead);
            }
            other => {
                let idx = self.intern_expr(other.clone());
                self.emit(Instr::EvalNode(idx));
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- VM

enum VmErr {
    Sepl(SeplError),
    Skip,
    Stop,
    Ret(Value),
}

impl From<SeplError> for VmErr {
    fn from(e: SeplError) -> Self {
        match e.code.as_str() {
            "__skip__" => VmErr::Skip,
            "__stop__" => VmErr::Stop,
            "__return__" => VmErr::Ret(Value::Nothing),
            _ => VmErr::Sepl(e),
        }
    }
}

enum Flow {
    Next,
    Goto(u32),
}

type VmResult<T> = Result<T, VmErr>;

const SLOT_FLAG: u32 = 0xF000_0000;

struct Frame {
    slots: Vec<Option<Value>>,
    alias: Vec<bool>,
    env: Vars,
    slot_names: Rc<Vec<String>>,
}

enum LoopState {
    Times { left: i64 },
    Each { items: Vec<Value>, idx: usize },
}

struct Handler {
    catch_pc: u32,
    stack_depth: usize,
    loop_depth: usize,
    frame_depth: usize,
}

pub struct Vm<'a> {
    interp: &'a Interpreter,
    module: &'a Module,
    has_constants: bool,
    stack: Vec<Value>,
    frames: Vec<Frame>,
    loops: Vec<LoopState>,
    handlers: Vec<Handler>,
    top_slots: Vec<Option<Value>>,
    top_dirty: Vec<bool>,
    top_env: Vars,
    globals_written: Vec<String>,
}

pub fn run(interp: &Interpreter, module: &Module) -> PResult<()> {
    for s in &module.tree_stmts {
        interp.execute(s, &mut Vars::new())?;
    }
    let n = module.top_slots.len();
    let has_constants = !interp.constants.borrow().is_empty();
    let mut vm = Vm {
        interp,
        module,
        has_constants,
        stack: Vec::with_capacity(64),
        frames: Vec::new(),
        loops: Vec::new(),
        handlers: Vec::new(),
        top_slots: vec![None; n],
        top_dirty: vec![false; n],
        top_env: Vars::new(),
        globals_written: Vec::new(),
    };
    vm.execute_top()
}

fn split_operand(op: u32) -> (bool, u32) {
    (op & SLOT_FLAG != 0, op & !SLOT_FLAG)
}

impl<'a> Vm<'a> {
    fn name(&self, i: u32) -> &str {
        &self.module.names[i as usize]
    }

    fn operand_name(&self, op: u32) -> String {
        let (is_slot, i) = split_operand(op);
        if is_slot {
            if let Some(f) = self.frames.last() {
                if let Some(n) = f.slot_names.get(i as usize) {
                    return n.clone();
                }
            }
            self.module.top_slots.get(i as usize).cloned().unwrap_or_default()
        } else {
            self.module.names.get(i as usize).cloned().unwrap_or_default()
        }
    }

    fn read_slot(&self, si: u32, in_task: bool) -> PResult<Value> {
        if in_task {
            if let Some(f) = self.frames.last() {
                if let Some(v) = &f.slots[si as usize] {
                    return Ok(v.clone());
                }
                if f.alias[si as usize] {
                    let n = &f.slot_names[si as usize];
                    if let Some(v) = self.interp.globals.borrow().get(n) {
                        return Ok(v.clone());
                    }
                }
            }
            return Err(SeplError::runtime(
                "The name has not been defined", 0)
                .with_code("E2000", Some("Assign a value to the name before using it")));
        }
        if let Some(v) = &self.top_slots[si as usize] {
            return Ok(v.clone());
        }
        let n = &self.module.top_slots[si as usize];
        self.read_global(n)
    }

    fn read_global(&self, n: &str) -> PResult<Value> {
        if let Some(v) = self.interp.globals.borrow().get(n) {
            return Ok(v.clone());
        }
        if let Some(v) = self.interp.constants.borrow().get(n) {
            return Ok(v.clone());
        }
        if let Some(m) = self.interp.sepl_modules.borrow().get(n) {
            return Ok(Value::Module(m.clone()));
        }
        Err(SeplError::runtime(
            format!("The name '{}' has not been defined", n), 0)
            .with_code("E2000", Some("Assign a value to the name before using it")))
    }

    fn read_name(&self, ni: u32, in_task: bool) -> PResult<Value> {
        let n = self.name(ni);
        if in_task {
            if let Some(f) = self.frames.last() {
                if let Some(v) = f.env.get(n) {
                    return Ok(v.clone());
                }
            }
        } else if let Some(v) = self.top_env.get(n) {
            return Ok(v.clone());
        }
        self.read_global(n)
    }

    fn env_write(&mut self, n: &str, v: Value) {
        if let Some(f) = self.frames.last_mut() {
            f.env.insert(n.to_string(), v);
        } else {
            self.top_env.insert(n.to_string(), v);
        }
    }

    fn register_db(&mut self, n: &str, v: &Value) {
        if let Value::Db(h) = v {
            self.interp.databases.borrow_mut().insert(n.to_string(), h.clone());
            *self.interp.current_db.borrow_mut() = Some(h.name.clone());
        }
    }

    fn check_constant(&self, n: &str) -> PResult<()> {
        if self.has_constants
            && self.interp.constants.borrow().contains_key(n) {
            return Err(SeplError::runtime(
                format!("Cannot reassign constant '{}'", n), 0)
                .with_code("E2000", None));
        }
        Ok(())
    }

    fn write_name(&mut self, ni: u32, v: Value, in_task: bool) -> PResult<()> {
        let n = self.name(ni).to_string();
        self.store_value(&n, v, in_task, false)
    }

    fn store_value(&mut self, n: &str, v: Value, in_task: bool, unconditional: bool)
        -> PResult<()>
    {
        self.check_constant(n)?;
        self.register_db(n, &v);
        if !in_task {
            self.interp.globals.borrow_mut().insert(n.to_string(), v);
            return Ok(());
        }
        if !unconditional {
            let is_global = self.interp.globals.borrow().contains_key(n);
            let in_frame = self.frames.last().map(|f| f.env.contains_key(n)).unwrap_or(false);
            if is_global && !in_frame {
                self.interp.globals.borrow_mut().insert(n.to_string(), v);
                self.globals_written.push(n.to_string());
                return Ok(());
            }
        }
        self.env_write(n, v);
        Ok(())
    }

    fn store_slot(&mut self, si: u32, v: Value, in_task: bool, unconditional: bool)
        -> PResult<()>
    {
        if in_task {
            let (slot_is_global, was_empty) = {
                let f = self.frames.last().ok_or_else(|| {
                    SeplError::runtime("No task frame", 0).with_code("E1000", None)
                })?;
                (f.alias[si as usize], f.slots[si as usize].is_none())
            };
            if !unconditional && slot_is_global && was_empty {
                let n = self.frames.last().unwrap().slot_names[si as usize].clone();
                self.check_constant(&n)?;
                self.register_db(&n, &v);
                self.interp.globals.borrow_mut().insert(n.clone(), v);
                self.globals_written.push(n);
                return Ok(());
            }
            let name = self.frames.last().unwrap().slot_names.get(si as usize).cloned();
            if let Some(name) = &name {
                self.register_db(name, &v);
            }
            let f = self.frames.last_mut().unwrap();
            f.slots[si as usize] = Some(v);
            return Ok(());
        }
        let n = self.module.top_slots[si as usize].clone();
        self.check_constant(&n)?;
        self.register_db(&n, &v);
        self.top_slots[si as usize] = Some(v);
        self.top_dirty[si as usize] = true;
        Ok(())
    }

    fn sync_top(&mut self) {
        for i in 0..self.top_slots.len() {
            if self.top_dirty[i] {
                if let Some(v) = self.top_slots[i].clone() {
                    let n = self.module.top_slots[i].clone();
                    self.register_db(&n, &v);
                    self.interp.globals.borrow_mut().insert(n, v);
                }
                self.top_dirty[i] = false;
            }
        }
    }

    fn invalidate_written(&mut self, written: &[String]) {
        if written.is_empty() { return; }
        for name in written {
            if let Some(i) = self.module.top_slots.iter().position(|s| s == name) {
                self.top_slots[i] = None;
                self.top_dirty[i] = false;
            }
        }
    }

    fn invalidate_top(&mut self) {
        for i in 0..self.top_slots.len() {
            let n = &self.module.top_slots[i];
            if self.interp.globals.borrow().contains_key(n) {
                self.top_slots[i] = None;
                self.top_dirty[i] = false;
            }
        }
    }

    fn env_view(&self) -> Vars {
        let mut env = self.interp.globals.borrow().clone();
        if let Some(f) = self.frames.last() {
            for (i, s) in f.slot_names.iter().enumerate() {
                if let Some(v) = &f.slots[i] {
                    env.insert(s.clone(), v.clone());
                }
            }
            for (k, v) in &f.env {
                env.insert(k.clone(), v.clone());
            }
        } else {
            for (i, n) in self.module.top_slots.iter().enumerate() {
                if let Some(v) = &self.top_slots[i] {
                    env.insert(n.clone(), v.clone());
                }
            }
            for (k, v) in &self.top_env {
                env.insert(k.clone(), v.clone());
            }
        }
        env
    }

    fn merge_env(&mut self, before: &Vars, env: Vars, in_task: bool) -> PResult<()> {
        for (k, v) in env {
            let changed = match (before.get(&k), &v) {
                (Some(Value::List(a)), Value::List(b)) => !Rc::ptr_eq(a, b),
                (Some(Value::Dict(a)), Value::Dict(b)) => !Rc::ptr_eq(a, b),
                (Some(old), v) => !crate::values_eq_pub(old, v),
                (None, _) => true,
            };
            if !changed { continue; }
            let _ = self.store_value(&k, v, in_task, false);
        }
        Ok(())
    }

    fn pop(&mut self) -> Result<Value, VmErr> {
        self.stack.pop().ok_or_else(|| {
            VmErr::Sepl(SeplError::runtime("Bytecode stack underflow", 0)
                .with_code("E1000", None))
        })
    }

    fn read_operand(&self, op: u32, in_task: bool) -> PResult<Value> {
        let (is_slot, i) = split_operand(op);
        if is_slot {
            self.read_slot(i, in_task)
        } else {
            self.read_name(i, in_task)
        }
    }

    fn execute_top(&mut self) -> PResult<()> {
        let code = Rc::new(self.module.code.clone());
        let r = self.run_code(code, false, 0);
        self.sync_top();
        match r {
            Ok(_) => Ok(()),
            Err(VmErr::Sepl(e)) => Err(e),
            Err(VmErr::Ret(_)) | Err(VmErr::Skip) | Err(VmErr::Stop) => Ok(()),
        }
    }

    fn run_code(&mut self, code: Rc<Vec<Instr>>, in_task: bool, start: u32)
        -> VmResult<Value>
    {
        let mut pc = start;
        loop {
            let Some(instr) = code.get(pc as usize) else {
                return Ok(Value::Nothing);
            };
            match instr {
                Instr::Const(c) => {
                    self.stack.push(self.module.consts[*c as usize].clone());
                    pc += 1;
                    continue;
                }
                Instr::LoadSlot(si) => {
                    match self.read_slot(*si, in_task) {
                        Ok(v) => {
                            self.stack.push(v);
                            pc += 1;
                            continue;
                        }
                        Err(_) => {}
                    }
                }
                Instr::StoreSlot(si) => {
                    let n = self.stack.len();
                    if n >= 1 {
                        let v = self.stack[n - 1].clone();
                        match self.store_slot(*si, v, in_task, false) {
                            Ok(()) => {
                                self.stack.truncate(n - 1);
                                pc += 1;
                                continue;
                            }
                            Err(_) => {}
                        }
                    }
                }
                Instr::BinOp(op) => {
                    let n = self.stack.len();
                    if n >= 2 {
                        let r = &self.stack[n - 1];
                        let l = &self.stack[n - 2];
                        let fast_v = match (op, l, r) {
                            (0, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Int(a.wrapping_add(*b)))
                            }
                            (1, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Int(a.wrapping_sub(*b)))
                            }
                            (2, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Int(a.wrapping_mul(*b)))
                            }
                            (5, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a == b))
                            }
                            (6, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a != b))
                            }
                            (7, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a < b))
                            }
                            (8, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a > b))
                            }
                            (9, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a <= b))
                            }
                            (10, Value::Int(a), Value::Int(b)) => {
                                Some(Value::Bool(a >= b))
                            }
                            (3, Value::Int(a), Value::Int(b)) if *b != 0 => {
                                Some(crate::value::num(*a as f64 / *b as f64))
                            }
                            (4, Value::Int(a), Value::Int(b)) if *b != 0 => {
                                Some(crate::value::num(*a as f64 % *b as f64))
                            }
                            (13, Value::Dict(a), _) => {
                                Some(Value::Bool(a.borrow().find(r).is_some()))
                            }
                            _ => None,
                        };
                        if let Some(v) = fast_v {
                            self.stack.truncate(n - 2);
                            self.stack.push(v);
                            pc += 1;
                            continue;
                        }
                    }
                }
                Instr::Jump(t) => { pc = *t; continue; }
                Instr::RepeatNext(start, end) => {
                    let cont = match self.loops.last_mut() {
                        Some(LoopState::Times { left }) => {
                            *left -= 1;
                            *left > 0
                        }
                        _ => false,
                    };
                    pc = if cont {
                        *start
                    } else {
                        self.loops.pop();
                        *end
                    };
                    continue;
                }
                _ => {}
            }
            match self.step(instr, in_task) {
                Ok(Flow::Next) => pc += 1,
                Ok(Flow::Goto(t)) => pc = t,
                Err(VmErr::Sepl(e)) if crate::is_sepl_error(&e) => {
                    loop {
                        let stale = self.handlers.last()
                            .map(|h| h.frame_depth > self.frames.len())
                            .unwrap_or(false);
                        if !stale { break; }
                        self.handlers.pop();
                    }
                    let catch = self.handlers.last()
                        .filter(|h| h.frame_depth == self.frames.len())
                        .map(|h| (h.catch_pc, h.stack_depth, h.loop_depth));
                    if let Some((catch_pc, stack_depth, loop_depth)) = catch {
                        self.handlers.pop();
                        self.stack.truncate(stack_depth);
                        self.loops.truncate(loop_depth);
                        self.stack.push(Value::Str(e.message.clone()));
                        pc = catch_pc;
                    } else {
                        return Err(VmErr::Sepl(e));
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn step(&mut self, instr: &Instr, in_task: bool) -> VmResult<Flow> {
        match instr {
            Instr::Const(c) => {
                self.stack.push(self.module.consts[*c as usize].clone());
                Ok(Flow::Next)
            }
            Instr::Null => {
                self.stack.push(Value::Nothing);
                Ok(Flow::Next)
            }
            Instr::LoadSlot(si) => {
                let v = self.read_slot(*si, in_task).map_err(VmErr::from)?;
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::LoadName(ni) => {
                let v = self.read_name(*ni, in_task).map_err(VmErr::from)?;
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::StoreSlot(si) => {
                let v = self.pop()?;
                self.store_slot(*si, v, in_task, false).map_err(VmErr::from)?;
                Ok(Flow::Next)
            }
            Instr::SetSlot(si) => {
                let v = self.pop()?;
                self.store_slot(*si, v, in_task, true).map_err(VmErr::from)?;
                Ok(Flow::Next)
            }
            Instr::StoreName(ni) => {
                let v = self.pop()?;
                self.write_name(*ni, v, in_task).map_err(VmErr::from)?;
                Ok(Flow::Next)
            }
            Instr::StoreTop(ni) => {
                let v = self.pop()?;
                self.write_name(*ni, v, false).map_err(VmErr::from)?;
                Ok(Flow::Next)
            }
            Instr::StoreEnv(ni) => {
                let v = self.pop()?;
                let n = self.name(*ni).to_string();
                self.env_write(&n, v);
                Ok(Flow::Next)
            }
            Instr::Pop => {
                let _ = self.pop()?;
                Ok(Flow::Next)
            }
            Instr::BinOp(op) => {
                let r = self.pop()?;
                let l = self.pop()?;
                let v = match (op, &l, &r) {
                    (0, Value::Int(a), Value::Int(b)) => {
                        Value::Int(a.wrapping_add(*b))
                    }
                    (1, Value::Int(a), Value::Int(b)) => {
                        Value::Int(a.wrapping_sub(*b))
                    }
                    (2, Value::Int(a), Value::Int(b)) => {
                        Value::Int(a.wrapping_mul(*b))
                    }
                    (4, Value::Int(a), Value::Int(b)) => {
                        if *b == 0 {
                            self.interp.binop("%", l, r, 0).map_err(VmErr::from)?
                        } else {
                            crate::value::num(*a as f64 % *b as f64)
                        }
                    }
                    (5, Value::Int(a), Value::Int(b)) => Value::Bool(a == b),
                    (6, Value::Int(a), Value::Int(b)) => Value::Bool(a != b),
                    (7, Value::Int(a), Value::Int(b)) => Value::Bool(a < b),
                    (8, Value::Int(a), Value::Int(b)) => Value::Bool(a > b),
                    (9, Value::Int(a), Value::Int(b)) => Value::Bool(a <= b),
                    (10, Value::Int(a), Value::Int(b)) => Value::Bool(a >= b),
                    _ => {
                        let op_s = match op {
                            0 => "+", 1 => "-", 2 => "*", 3 => "/", 4 => "%",
                            5 => "==", 6 => "!=", 7 => "<", 8 => ">", 9 => "<=",
                            10 => ">=", 11 => "^", 12 => "contains", 13 => "hasKey",
                            _ => "+",
                        };
                        self.interp.binop(op_s, l, r, 0).map_err(VmErr::from)?
                    }
                };
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::Not => {
                let v = self.pop()?;
                self.stack.push(Value::Bool(!v.truthy()));
                Ok(Flow::Next)
            }
            Instr::Neg => {
                let v = self.pop()?;
                let n = match v {
                    Value::Int(i) => Value::Int(-i),
                    other => {
                        let f = other.as_f64().ok_or_else(|| VmErr::Sepl(
                            SeplError::runtime("Cannot negate this value", 0)
                                .with_code("E2020", None)))?;
                        Value::Float(-f)
                    }
                };
                self.stack.push(n);
                Ok(Flow::Next)
            }
            Instr::Jump(t) => Ok(Flow::Goto(*t)),
            Instr::JumpIfFalse(t) => {
                let v = self.pop()?;
                if v.truthy() { Ok(Flow::Next) } else { Ok(Flow::Goto(*t)) }
            }
            Instr::JumpIfFalsePushFalse(t) => {
                let v = self.pop()?;
                if v.truthy() {
                    self.stack.push(v);
                    Ok(Flow::Next)
                } else {
                    self.stack.push(Value::Bool(false));
                    Ok(Flow::Goto(*t))
                }
            }
            Instr::JumpIfTruePushTrue(t) => {
                let v = self.pop()?;
                if v.truthy() {
                    self.stack.push(Value::Bool(true));
                    Ok(Flow::Goto(*t))
                } else {
                    self.stack.push(v);
                    Ok(Flow::Next)
                }
            }
            Instr::RepeatEnter(end) => {
                let v = self.pop()?;
                let n = v.as_f64().ok_or_else(|| VmErr::Sepl(SeplError::runtime(
                    "repeat expects a number of times", 0).with_code("E2020", None)))?;
                let n = n.max(0.0) as i64;
                if n > 0 {
                    self.loops.push(LoopState::Times { left: n });
                    Ok(Flow::Next)
                } else {
                    Ok(Flow::Goto(*end))
                }
            }
            Instr::RepeatNext(start, end) => {
                let cont = match self.loops.last_mut() {
                    Some(LoopState::Times { left }) => {
                        *left -= 1;
                        *left > 0
                    }
                    _ => false,
                };
                if cont {
                    Ok(Flow::Goto(*start))
                } else {
                    self.loops.pop();
                    Ok(Flow::Goto(*end))
                }
            }
            Instr::LoopPop => {
                self.loops.pop();
                Ok(Flow::Next)
            }
            Instr::ForInit(end) => {
                let v = self.pop()?;
                let items = match v {
                    Value::List(l) => l.borrow().clone(),
                    Value::Dict(d) => d.borrow().iter().map(|(k, _)| k.clone()).collect(),
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("for each expects a list or dictionary, got {}",
                                other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                };
                if items.is_empty() {
                    Ok(Flow::Goto(*end))
                } else {
                    self.loops.push(LoopState::Each { items, idx: 0 });
                    Ok(Flow::Next)
                }
            }
            Instr::ForNext(end, op) => {
                let next_val = match self.loops.last_mut() {
                    Some(LoopState::Each { items, idx }) => {
                        if *idx < items.len() {
                            let v = items[*idx].clone();
                            *idx += 1;
                            Some(v)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                match next_val {
                    Some(v) => {
                        let (is_slot, si) = split_operand(*op);
                        if is_slot {
                            self.store_slot(si, v, in_task, true).map_err(VmErr::from)?;
                        } else {
                            let n = self.name(si).to_string();
                            self.env_write(&n, v);
                        }
                        Ok(Flow::Next)
                    }
                    None => {
                        self.loops.pop();
                        Ok(Flow::Goto(*end))
                    }
                }
            }
            Instr::UntilCheck(end) => {
                let v = self.pop()?;
                if v.truthy() { Ok(Flow::Goto(*end)) } else { Ok(Flow::Next) }
            }
            Instr::CallTask(ti, argc) => {
                let mut args = Vec::with_capacity(*argc as usize);
                for _ in 0..*argc {
                    args.push(self.pop()?);
                }
                args.reverse();
                if !in_task {
                    self.sync_top();
                    self.globals_written.clear();
                }
                let v = self.call_task(*ti as usize, &args)?;
                if !in_task {
                    let written = std::mem::take(&mut self.globals_written);
                    self.invalidate_written(&written);
                }
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::CallNamed(ni, argc) => {
                let mut args = Vec::with_capacity(*argc as usize);
                for _ in 0..*argc {
                    args.push(self.pop()?);
                }
                args.reverse();
                let name = self.module.names[*ni as usize].clone();
                if let Some(&ti) = self.module.task_index.get(&name) {
                    if !in_task {
                        self.sync_top();
                        self.globals_written.clear();
                    }
                    let v = self.call_task(ti as usize, &args)?;
                    if !in_task {
                        let written = std::mem::take(&mut self.globals_written);
                        self.invalidate_written(&written);
                    }
                    self.stack.push(v);
                } else {
                    let exprs: Vec<Expr> = args.iter()
                        .map(crate::value_literal)
                        .collect();
                    if !in_task { self.sync_top(); }
                    let before = self.env_view();
                    let mut env = before.clone();
                    let v = self.interp
                        .call_named(&name, &exprs, &[], None, &mut env, 0)
                        .map_err(VmErr::from)?;
                    self.merge_env(&before, env, in_task).map_err(VmErr::from)?;
                    if !in_task { self.invalidate_top(); }
                    self.stack.push(v);
                }
                Ok(Flow::Next)
            }
            Instr::MethodCall(ai, argc) => {
                let mut args = Vec::with_capacity(*argc as usize);
                for _ in 0..*argc {
                    args.push(self.pop()?);
                }
                args.reverse();
                let obj = self.pop()?;
                let attr = self.module.names[*ai as usize].clone();
                if !in_task { self.sync_top(); }
                let before = self.env_view();
                let mut env = before.clone();
                let v = self.interp
                    .call_method_values(&obj, &attr, &args, &[], &mut env, 0)
                    .map_err(VmErr::from)?;
                self.merge_env(&before, env, in_task).map_err(VmErr::from)?;
                if !in_task { self.invalidate_top(); }
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::GetAttr(ai) => {
                let obj = self.pop()?;
                let attr = self.module.names[*ai as usize].clone();
                let v = self.interp.get_attr(&obj, &attr, 0).map_err(VmErr::from)?;
                self.stack.push(v);
                Ok(Flow::Next)
            }
            Instr::MakeList(n) => {
                let mut items = Vec::with_capacity(*n as usize);
                for _ in 0..*n {
                    items.push(self.pop()?);
                }
                items.reverse();
                self.stack.push(Value::list(items));
                Ok(Flow::Next)
            }
            Instr::MakeDict(n) => {
                let mut pairs = Vec::with_capacity(*n as usize);
                for _ in 0..*n {
                    let v = self.pop()?;
                    let k = self.pop()?;
                    pairs.push((k, v));
                }
                pairs.reverse();
                self.stack.push(Value::dict(pairs));
                Ok(Flow::Next)
            }
            Instr::ItemRead(op) => {
                let idx_v = self.pop()?;
                let coll = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                let idx = idx_v.as_f64().ok_or_else(|| VmErr::Sepl(SeplError::runtime(
                    "item index must be a number", 0).with_code("E2020", None)))?
                    as usize;
                match coll {
                    Value::List(l) => {
                        let lb = l.borrow();
                        if idx == 0 || idx > lb.len() {
                            return Err(VmErr::Sepl(SeplError::runtime(
                                format!("No item {} in the list (it has {})",
                                    idx, lb.len()), 0)
                                .with_code("E2100", Some("Indexes start at 1"))));
                        }
                        let v = lb[idx - 1].clone();
                        self.stack.push(v);
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::ItemWrite(op) => {
                let v = self.pop()?;
                let idx_v = self.pop()?;
                let coll = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                let idx = idx_v.as_f64().ok_or_else(|| VmErr::Sepl(SeplError::runtime(
                    "item index must be a number", 0).with_code("E2020", None)))?
                    as usize;
                match coll {
                    Value::List(l) => {
                        let mut lb = l.borrow_mut();
                        if idx == 0 || idx > lb.len() {
                            return Err(VmErr::Sepl(SeplError::runtime(
                                format!("No item {} in the list (it has {})",
                                    idx, lb.len()), 0)
                                .with_code("E2100", Some("Indexes start at 1"))));
                        }
                        lb[idx - 1] = v;
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::CountIn => {
                let v = self.pop()?;
                let n = match v {
                    Value::List(l) => l.borrow().len() as i64,
                    Value::Dict(d) => d.borrow().len() as i64,
                    Value::Str(s) => s.chars().count() as i64,
                    _ => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            "count expects a list, dictionary or text", 0)
                            .with_code("E2020", None)));
                    }
                };
                self.stack.push(Value::Int(n));
                Ok(Flow::Next)
            }
            Instr::KeysOf => {
                let v = self.pop()?;
                match v {
                    Value::Dict(d) => {
                        let keys = d.borrow().iter().map(|(k, _)| k.clone()).collect();
                        self.stack.push(Value::list(keys));
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("keys of expects a dictionary, got {}",
                                other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::ValuesOf => {
                let v = self.pop()?;
                match v {
                    Value::Dict(d) => {
                        let vals = d.borrow().iter().map(|(_, x)| x.clone()).collect();
                        self.stack.push(Value::list(vals));
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("values of expects a dictionary, got {}",
                                other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::DictReadKey(op) => {
                let key = self.pop()?;
                let dict = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                let found = match &dict {
                    Value::Dict(d) => {
                        let db = d.borrow();
                        db.iter().find(|(k, _)| {
                            crate::values_eq_pub(k, &key)
                        }).map(|(_, v)| v.clone())
                    }
                    _ => None,
                };
                self.stack.push(found.unwrap_or(Value::Nothing));
                Ok(Flow::Next)
            }
            Instr::DictSetKey(op) => {
                let v = self.pop()?;
                let k = self.pop()?;
                let dict = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match dict {
                    Value::Dict(d) => {
                        d.borrow_mut().set(k, v);
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a dictionary (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::ListAdd(op) => {
                let v = self.pop()?;
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => l.borrow_mut().push(v),
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::ListRemove(op) => {
                let v = self.pop()?;
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => {
                        let mut lb = l.borrow_mut();
                        if let Some(i) = lb.iter().position(|x| crate::values_eq_pub(x, &v)) {
                            lb.remove(i);
                        }
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::RemoveKey(op) => {
                let k = self.pop()?;
                let dict = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match dict {
                    Value::Dict(d) => {
                        d.borrow_mut().remove_key(&k);
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a dictionary (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::SortAsc(op) => {
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => l.borrow_mut().sort_by(crate::values_cmp),
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::SortReverse(op) => {
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => l.borrow_mut().reverse(),
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::ClearName(op) => {
                let v = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match v {
                    Value::List(l) => l.borrow_mut().clear(),
                    Value::Dict(d) => d.borrow_mut().clear(),
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list or dictionary", other.to_text()), 0)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::FirstItem(op) => {
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => {
                        let lb = l.borrow();
                        let v = lb.first().cloned().ok_or_else(|| VmErr::Sepl(
                            SeplError::runtime("The list is empty", 0)
                                .with_code("E2100", None)))?;
                        self.stack.push(v);
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::LastItem(op) => {
                let list = self.read_operand(*op, in_task).map_err(VmErr::from)?;
                match list {
                    Value::List(l) => {
                        let lb = l.borrow();
                        let v = lb.last().cloned().ok_or_else(|| VmErr::Sepl(
                            SeplError::runtime("The list is empty", 0)
                                .with_code("E2100", None)))?;
                        self.stack.push(v);
                    }
                    other => {
                        return Err(VmErr::Sepl(SeplError::runtime(
                            format!("'{}' is not a list (it is {})",
                                self.operand_name(*op), other.to_text()), 0)
                            .with_code("E2020", None)));
                    }
                }
                Ok(Flow::Next)
            }
            Instr::Say => {
                let v = self.pop()?;
                let text = v.to_text();
                (self.interp.stdout_fn)(&text);
                Ok(Flow::Next)
            }
            Instr::FileExists => {
                let p = self.pop()?;
                let ok = std::path::Path::new(&p.to_text()).exists();
                self.stack.push(Value::Bool(ok));
                Ok(Flow::Next)
            }
            Instr::FileRead => {
                let p = self.pop()?;
                let text = std::fs::read_to_string(p.to_text()).map_err(|e| {
                    VmErr::Sepl(SeplError::runtime(
                        format!("Cannot read '{}': {}", p.to_text(), e), 0))
                })?;
                self.stack.push(Value::Str(text));
                Ok(Flow::Next)
            }
            Instr::TryBegin(catch) => {
                self.handlers.push(Handler {
                    catch_pc: *catch,
                    stack_depth: self.stack.len(),
                    loop_depth: self.loops.len(),
                    frame_depth: self.frames.len(),
                });
                Ok(Flow::Next)
            }
            Instr::TryEnd => {
                self.handlers.pop();
                Ok(Flow::Next)
            }
            Instr::Return => {
                let v = self.pop()?;
                Err(VmErr::Ret(v))
            }
            Instr::ExecStmt(si) => {
                let stmt = self.module.stmts[*si as usize].clone();
                if !in_task { self.sync_top(); }
                let before = self.env_view();
                let mut env = before.clone();
                self.interp.execute(&stmt, &mut env).map_err(VmErr::from)?;
                self.merge_env(&before, env, in_task).map_err(VmErr::from)?;
                if !in_task { self.invalidate_top(); }
                Ok(Flow::Next)
            }
            Instr::EvalNode(ei) => {
                let expr = self.module.exprs[*ei as usize].clone();
                if !in_task { self.sync_top(); }
                let before = self.env_view();
                let mut env = before.clone();
                let v = self.interp.eval(&expr, &mut env).map_err(VmErr::from)?;
                self.merge_env(&before, env, in_task).map_err(VmErr::from)?;
                if !in_task { self.invalidate_top(); }
                self.stack.push(v);
                Ok(Flow::Next)
            }
        }
    }

    fn call_task(&mut self, ti: usize, args: &[Value]) -> VmResult<Value> {
        let task = self.module.tasks[ti].clone();
        let nslots = task.slot_names.len();
        let mut slots: Vec<Option<Value>> = vec![None; nslots];
        let mut alias: Vec<bool> = vec![false; nslots];
        {
            let g = self.interp.globals.borrow();
            let c = self.interp.constants.borrow();
            for (i, s) in task.slot_names.iter().enumerate() {
                alias[i] = g.contains_key(s) || c.contains_key(s);
            }
        }
        let mut pos = 0usize;
        for (pname, default) in &task.params {
            if pos < args.len() {
                if let Some(si) = task.slot_names.iter().position(|s| s == pname) {
                    slots[si] = Some(args[pos].clone());
                }
                pos += 1;
            } else if let Some(d) = default {
                let expr = self.module.exprs[*d as usize].clone();
                let mut genv: Vars = self.interp.globals.borrow().clone();
                let v = self.interp.eval(&expr, &mut genv).map_err(VmErr::from)?;
                if let Some(si) = task.slot_names.iter().position(|s| s == pname) {
                    slots[si] = Some(v);
                }
            } else {
                return Err(VmErr::Sepl(SeplError::runtime(
                    format!("Missing argument for parameter '{}'", pname), 0)));
            }
        }
        if args.len() > task.params.len() {
            return Err(VmErr::Sepl(SeplError::runtime(format!(
                "Too many arguments: expected at most {}, got {}",
                task.params.len(), args.len()), 0)));
        }
        self.frames.push(Frame {
            slots,
            alias,
            env: Vars::new(),
            slot_names: task.slot_names.clone(),
        });
        let code = task.code.clone();
        let loop_depth = self.loops.len();
        let result = self.run_code(code, true, 0);
        self.frames.pop();
        match result {
            Ok(v) => Ok(v),
            Err(VmErr::Ret(v)) => {
                self.loops.truncate(loop_depth);
                let taken = self.interp.return_slot.borrow_mut().take();
                Ok(taken.unwrap_or(v))
            }
            Err(VmErr::Skip) | Err(VmErr::Stop) => {
                self.loops.truncate(loop_depth);
                Ok(Value::Nothing)
            }
            Err(VmErr::Sepl(mut e)) => {
                self.loops.truncate(loop_depth);
                if e.call_stack.len() < 50 {
                    e.call_stack.push((task.name.clone(), 0));
                }
                Err(VmErr::Sepl(e))
            }
        }
    }
}
