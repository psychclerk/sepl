//! Recursive-descent parser for SEPL statements (console subset), plus
//! enough GUI/database statement shapes that GUI and database programs
//! parse and then fail with a friendly, catchable runtime error.

use crate::ast::*;
use crate::lexer::{lex, word_is, Tok, Token};
use crate::lexer::tok_text;
use std::fs;

#[derive(Debug)]
pub struct SeplParseError {
    pub msg: String,
    pub line: usize,
    #[allow(dead_code)]
    pub source: String,
    pub correction: String,
}

pub struct Parser {
    pub tokens: Vec<Token>,
    pub pos: usize,
}

pub type PResult<T> = Result<T, SeplParseError>;

#[allow(dead_code)]
pub fn parse_file(path: &str) -> PResult<Vec<Stmt>> {
    let src = fs::read_to_string(path).map_err(|_| SeplParseError {
        msg: format!("Cannot find the file '{}'", path),
        line: 0,
        source: String::new(),
        correction: "Check the path and try again".into(),
    })?;
    parse_source(&src)
}

pub fn parse_source(src: &str) -> PResult<Vec<Stmt>> {
    let tokens = lex(src).map_err(|e| SeplParseError {
        msg: e.msg,
        line: e.line,
        source: e.source,
        correction: e.correction,
    })?;
    let mut p = Parser { tokens, pos: 0 };
    let mut stmts = Vec::new();
    while !p.at_eof_block() {
        stmts.push(p.parse_statement()?);
    }
    Ok(stmts)
}

impl Parser {
    pub fn tok(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }
    pub fn peek(&self, off: usize) -> &Token {
        &self.tokens[(self.pos + off).min(self.tokens.len() - 1)]
    }
    pub fn advance(&mut self) -> Token {
        let t = self.tok().clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        t
    }
    pub fn line(&self) -> usize {
        self.tok().line
    }
    pub fn at_eof_block(&self) -> bool {
        matches!(self.tok().tok, Tok::Eof)
    }
    pub fn err(&self, msg: &str, correction: &str) -> SeplParseError {
        SeplParseError {
            msg: msg.to_string(),
            line: self.line(),
            source: String::new(),
            correction: correction.to_string(),
        }
    }
    pub fn match_kw(&mut self, words: &[&str]) -> bool {
        for (i, w) in words.iter().enumerate() {
            if !word_is(self.peek(i), w) {
                return false;
            }
        }
        true
    }
    pub fn consume_kw(&mut self, words: &[&str]) -> PResult<()> {
        if self.match_kw(words) {
            for _ in words {
                self.advance();
            }
            Ok(())
        } else {
            Err(self.err(
                &format!("Expected '{}'", words.join(" ")),
                "This line does not read like SEPL",
            ))
        }
    }
    pub fn expect_op(&mut self, op: &str) -> PResult<()> {
        if let Tok::Op(v) = &self.tok().tok {
            if v == op {
                self.advance();
                return Ok(());
            }
        }
        Err(self.err(
            &format!("Expected '{}'", op),
            "Check the punctuation on this line",
        ))
    }
    pub fn expect_ident(&mut self) -> PResult<String> {
        match &self.tok().tok {
            Tok::Ident(s) | Tok::Keyword(s) => {
                let name = s.clone();
                self.advance();
                Ok(name)
            }
            _ => Err(self.err(
                "Expected a name",
                "Names start with a letter and use letters, digits or _",
            )),
        }
    }
    pub fn expect_name(&mut self) -> PResult<String> {
        self.expect_ident()
    }

    fn parse_block(&mut self) -> PResult<Vec<Stmt>> {
        if let Tok::Op(v) = &self.tok().tok {
            if v == ":" {
                self.advance();
            }
        }
        if !matches!(self.tok().tok, Tok::Indent) {
            return Err(self.err(
                "Expected an indented block",
                "Indent the lines after a line ending in ':' by 4 spaces",
            ));
        }
        self.advance();
        let mut body = Vec::new();
        loop {
            match &self.tok().tok {
                Tok::Dedent => {
                    self.advance();
                    break;
                }
                Tok::Eof => break,
                _ => body.push(self.parse_statement()?),
            }
        }
        Ok(body)
    }

    pub fn parse_statement(&mut self) -> PResult<Stmt> {
        let line = self.line();
        let tok = self.tok().clone();
        match &tok.tok {
            Tok::Keyword(k) => match k.as_str() {
                "create" => self.parse_create(),
                "define" => self.parse_define(),
                "say" => self.parse_say(),
                "cls" => {
                    self.advance();
                    Ok(Stmt::Cls(line))
                }
                "if" => self.parse_if(),
                "repeat" => self.parse_repeat(),
                "for" => self.parse_foreach(),
                "skip" => {
                    self.advance();
                    if self.match_kw(&["this", "repetition"]) {
                        self.advance();
                        self.advance();
                    }
                    Ok(Stmt::Skip(line))
                }
                "stop" => {
                    self.advance();
                    if self.match_kw(&["the", "timer"]) {
                        self.advance();
                        self.advance();
                        let _ = self.expect_ident()?;
                        return Ok(Stmt::Gui { what: "stopTimer".into(), detail: vec![], line });
                    }
                    // stop the page / stop this page - stop rendering
                    if self.match_kw(&["the", "page"]) || self.match_kw(&["this", "page"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::StopLoop(line));
                    }
                    if self.match_kw(&["repeating"]) {
                        self.advance();
                    }
                    Ok(Stmt::StopLoop(line))
                }
                "return" => {
                    self.advance();
                    if matches!(self.tok().tok, Tok::Dedent | Tok::Eof)
                        || self.tok().line != line
                    {
                        return Ok(Stmt::Return { value: None, line });
                    }
                    let e = self.parse_expression()?;
                    Ok(Stmt::Return { value: Some(e), line })
                }
                "call" => {
                    self.advance();
                    let e = self.parse_expression()?;
                    Ok(Stmt::CallExprStmt { expr: e, line })
                }
                "try" => self.parse_try(),
                "raise" => self.parse_raise(),
                "ask" => {
                    let e = self.parse_primary_ask()?;
                    Ok(Stmt::CallExprStmt { expr: e, line })
                }
                "use" => {
                    self.advance();
                    self.consume_kw(&["the"])?;
                    let name = self.expect_ident()?;
                    self.consume_kw(&["module"])?;
                    Ok(Stmt::UseModule { name, line })
                }
                "import" => {
                    self.advance();
                    let name = self.expect_ident()?;
                    let mut alias = None;
                    if self.match_kw(&["as"]) {
                        self.advance();
                        alias = Some(self.expect_ident()?);
                    }
                    Ok(Stmt::ImportModule { name, alias, line })
                }
                "from" => self.parse_from_import(),
                "write" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.consume_kw(&["to", "the", "file"])?;
                    let path = self.parse_expression()?;
                    Ok(Stmt::FileWrite { value, path, append: false, line })
                }
                "append" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.consume_kw(&["to", "the", "file"])?;
                    let path = self.parse_expression()?;
                    Ok(Stmt::FileWrite { value, path, append: true, line })
                }
                "give" => Err(self.err(
                    "'give it a property called' must be inside a class",
                    "Class bodies start with 'define a class called ...:'",
                )),
                "constructor" => Err(self.err(
                    "A constructor must be inside a class",
                    "Define the class first with 'define a class called ...:'",
                )),
                "query" | "find" | "open" | "convert" | "read" | "value" | "text" => {
                    // `value = 5` / `text = "x"` name variables, sepl.py style
                    if matches!(&self.peek(1).tok, Tok::Op(v) if v == "=") {
                        let value = {
                            self.advance();
                            self.advance();
                            self.parse_expression()?
                        };
                        return Ok(Stmt::Assign { name: k.clone(), value, line });
                    }
                    let e = self.parse_expression()?;
                    Ok(Stmt::CallExprStmt { expr: e, line })
                }
                "when" => self.parse_when(),
                "bind" => {
                    self.advance();
                    let _w = self.expect_ident()?;
                    self.consume_kw(&["to"])?;
                    let _e = self.expect_ident()?;
                    let _body = self.parse_block()?;
                    Ok(Stmt::Gui { what: "bind".into(), detail: vec![], line })
                }
                "show" => {
                    self.advance();
                    if self.match_kw(&["an", "info", "saying"])
                        || self.match_kw(&["a", "warning", "saying"])
                        || self.match_kw(&["an", "error", "saying"])
                    {
                        let _ = self.parse_expression()?;
                        return Ok(Stmt::Gui { what: "msgbox".into(), detail: vec![], line });
                    }
                    if self.match_kw(&["the", "busy", "cursor"])
                        || self.match_kw(&["the", "normal", "cursor"])
                    {
                        self.advance();
                        self.advance();
                        self.advance();
                        return Ok(Stmt::Gui { what: "cursor".into(), detail: vec![], line });
                    }
                    if self.match_kw(&["the", "window"]) {
                        self.advance();
                        self.advance();
                    } else if self.match_kw(&["the"]) && !matches!(&self.peek(1).tok, Tok::Op(_)) {
                        self.advance();
                    }
                    let _ = self.expect_name()?;
                    if self.match_kw(&["as", "a", "dialog"]) {
                        self.advance();
                        self.advance();
                        self.advance();
                    }
                    Ok(Stmt::Gui { what: "show".into(), detail: vec![], line })
                }
                "hide" => {
                    self.advance();
                    if self.match_kw(&["the", "window"]) {
                        self.advance();
                        self.advance();
                    } else if self.match_kw(&["the"]) {
                        self.advance();
                    }
                    let _ = self.expect_name()?;
                    Ok(Stmt::Gui { what: "hide".into(), detail: vec![], line })
                }
                "focus" | "destroy" => {
                    self.advance();
                    if self.match_kw(&["the", "session"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::DestroySession { line });
                    }
                    if self.match_kw(&["the", "window"]) {
                        self.advance();
                        self.advance();
                    } else if self.match_kw(&["the"]) {
                        self.advance();
                    }
                    let _ = self.expect_name()?;
                    Ok(Stmt::Gui { what: k.clone().into(), detail: vec![], line })
                }
                "run" => {
                    self.advance();
                    self.consume_kw(&["the", "event", "loop"])?;
                    if self.match_kw(&["for"]) {
                        self.advance();
                        let _ = self.expect_ident()?;
                    }
                    Ok(Stmt::RunEventLoop { window: None, line })
                }
                "copy" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.consume_kw(&["to", "the", "clipboard"])?;
                    Ok(Stmt::CopyToClipboard { value, line })
                }
                "close" => {
                    self.advance();
                    if self.match_kw(&["the", "database"]) {
                        self.advance();
                        self.advance();
                        let name = self.expect_ident()?;
                        return Ok(Stmt::CloseDatabase { name, line });
                    }
                    self.consume_kw(&["the", "window"])?;
                    let _ = self.expect_name()?;
                    Ok(Stmt::Gui { what: "closeWindow".into(), detail: vec![], line })
                }
                "center" => {
                    self.advance();
                    self.consume_kw(&["the", "window"])?;
                    let _ = self.expect_name()?;
                    Ok(Stmt::Gui { what: "center".into(), detail: vec![], line })
                }
                "maximize" | "minimize" | "restore" | "autofit" => {
                    self.advance();
                    if self.match_kw(&["the", "window"]) {
                        self.advance();
                        self.advance();
                    }
                    let _ = self.expect_name()?;
                    Ok(Stmt::Gui { what: format!("{}Window", k), detail: vec![], line })
                }
                "sort" => {
                    self.advance();
                    let target = self.expect_ident()?;
                    let mut by_column = None;
                    if self.match_kw(&["by", "column"]) {
                        self.advance();
                        self.advance();
                        by_column = Some(self.parse_expression()?);
                    }
                    Ok(Stmt::ListSort { target, by_column, line })
                }
                "reverse" => {
                    self.advance();
                    let target = self.expect_ident()?;
                    Ok(Stmt::ListReverse { target, line })
                }
                "clear" => {
                    self.advance();
                    if self.match_kw(&["the", "session"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::DestroySession { line });
                    }
                    let target = self.expect_ident()?;
                    Ok(Stmt::ListClear { target, line })
                }
                "set" => self.parse_set(),
                "add" => self.parse_add(),
                "remove" => self.parse_remove(),
                "insert" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.consume_kw(&["into"])?;
                    let target = self.expect_ident()?;
                    let mut pos = None;
                    if self.match_kw(&["at"]) {
                        self.advance();
                        pos = Some(self.parse_expression()?);
                    }
                    Ok(Stmt::ListInsert { value, target, pos, line })
                }
                // sepl.py convention: a keyword followed by '=' is a plain
                // assignment, so `error = 5` names a variable called error
                _ => {
                    if matches!(&self.peek(1).tok, Tok::Op(v) if v == "=") {
                        let value = {
                            self.advance();
                            self.advance();
                            self.parse_expression()?
                        };
                        return Ok(Stmt::Assign { name: k.clone(), value, line });
                    }
                    Err(self.err(
                        &format!("SEPL cannot read the word '{}'", k),
                        "Check the spelling of this statement",
                    ))
                }
            },
            Tok::Ident(name) => {
                let name = name.clone();
                let lower = name.to_lowercase();
                if lower == "put" {
                    return self.parse_put();
                }
                if lower == "start" {
                    self.advance();
                    if self.match_kw(&["the", "sidebar"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::StartSidebar { line });
                    }
                    if self.match_kw(&["a", "card"]) {
                        self.advance();
                        self.advance();
                        let title = if self.match_kw(&["saying"]) {
                            self.advance();
                            Some(self.parse_expression()?)
                        } else {
                            None
                        };
                        return Ok(Stmt::StartCard { title, line });
                    }
                    self.consume_kw(&["a", "form"])?;
                    if self.match_kw(&["that", "posts", "to"]) {
                        self.advance();
                        self.advance();
                        self.advance();
                        let _ = self.parse_expression()?;
                    }
                    return Ok(Stmt::StartForm { line });
                }
                if lower == "end" {
                    self.advance();
                    if self.match_kw(&["the", "sidebar"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::EndSidebar { line });
                    }
                    if self.match_kw(&["the", "card"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::EndCard { line });
                    }
                    if self.match_kw(&["the", "page"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::StopLoop(line));
                    }
                    if self.match_kw(&["the", "session"]) {
                        self.advance();
                        self.advance();
                        return Ok(Stmt::DestroySession { line });
                    }
                    self.consume_kw(&["the", "form"])?;
                    return Ok(Stmt::EndForm { line });
                }
                if lower == "require" {
                    self.advance();
                    self.consume_kw(&["a"])?;
                    self.consume_kw(&["signed"])?;
                    if matches!(&self.tok().tok, Tok::Op(v) if v == "-") {
                        self.advance();
                    }
                    self.consume_kw(&["in", "visitor"])?;
                    let mut redirect = None;
                    if self.match_kw(&["going", "to"]) {
                        self.advance();
                        self.advance();
                        redirect = Some(self.parse_expression()?);
                    }
                    return Ok(Stmt::RequireSignin { redirect, line });
                }
                if lower == "go" {
                    self.advance();
                    self.consume_kw(&["to"])?;
                    let url = self.parse_expression()?;
                    return Ok(Stmt::GoTo { url, line });
                }
                if lower == "renew" || lower == "regenerate" {
                    self.advance();
                    if self.match_kw(&["the"]) {
                        self.advance();
                    }
                    self.consume_kw(&["session", "id"])?;
                    return Ok(Stmt::RenewSession { line });
                }
                if lower == "destroy" {
                    self.advance();
                    if self.match_kw(&["the"]) {
                        self.advance();
                    }
                    self.consume_kw(&["session"])?;
                    return Ok(Stmt::DestroySession { line });
                }
                if lower == "send" {
                    self.advance();
                    self.consume_kw(&["the", "file"])?;
                    let path = self.parse_expression()?;
                    if self.match_kw(&["to", "the", "visitor"]) {
                        self.advance();
                        self.advance();
                        self.advance();
                    }
                    return Ok(Stmt::SendFile { path, line });
                }
                if lower == "keep" {
                    self.advance();
                    if self.match_kw(&["the", "session"]) {
                        self.advance();
                        self.advance();
                    }
                    self.consume_kw(&["for"])?;
                    let n = self.parse_expression()?;
                    let unit = self.tok().clone();
                    let unit_text = crate::lexer::tok_text(&unit).to_lowercase();
                    self.advance();
                    let mult = match unit_text.as_str() {
                        "day" | "days" => 86400.0,
                        "week" | "weeks" => 604800.0,
                        "hour" | "hours" => 3600.0,
                        "minute" | "minutes" => 60.0,
                        _ => 1.0,
                    };
                    let seconds = Expr::BinOp(
                        "*".into(),
                        Box::new(n),
                        Box::new(Expr::Float(mult)),
                        0,
                    );
                    return Ok(Stmt::SessionLife { seconds, line });
                }
                if lower == "update" || lower == "delete" || lower == "change" {
                    return self.parse_db_change();
                }
                self.advance();
                if let Tok::Op(v) = &self.tok().tok {
                    if v == "=" {
                        self.advance();
                        let value = self.parse_expression()?;
                        return Ok(Stmt::Assign { name, value, line });
                    }
                    if v == "." {
                        self.advance();
                        let prop = self.expect_ident()?;
                        if let Tok::Op(v2) = &self.tok().tok {
                            if v2 == "=" {
                                self.advance();
                                let value = self.parse_expression()?;
                                return Ok(Stmt::AttrAssign { obj: name, prop, value, line });
                            }
                        }
                        self.pos -= 3;
                        let e = self.parse_expression()?;
                        return Ok(Stmt::CallExprStmt { expr: e, line });
                    }
                    if v == "(" {
                        self.pos -= 1;
                        let e = self.parse_expression()?;
                        return Ok(Stmt::CallExprStmt { expr: e, line });
                    }
                }
                Err(self.err(
                    &format!("SEPL cannot read the line starting with '{}'", name),
                    "Statements start with a word like say, set, add, if or repeat",
                ))
            }
            _ => Err(self.err(
                "SEPL cannot read this line",
                "Statements start with a word like say, set, add, if or repeat",
            )),
        }
    }

    fn parse_say(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        let value = self.parse_expression()?;
        let mut color = None;
        let mut color_expr = None;
        if self.match_kw(&["in"]) {
            let nxt = self.peek(1).tok.clone();
            match nxt {
                Tok::Keyword(c) => {
                    if crate::builtins::ansi_color(&c).is_some() {
                        self.advance();
                        color = Some(tok_text(&self.advance()));
                    }
                }
                Tok::Ident(_) | Tok::Str(_) | Tok::Int(_) | Tok::Float(_) => {
                    self.advance();
                    color_expr = Some(self.parse_expression()?);
                }
                Tok::Op(o) if o == "(" => {
                    self.advance();
                    color_expr = Some(self.parse_expression()?);
                }
                _ => {}
            }
        }
        let mut ending = None;
        if word_is(self.tok(), "end") && word_is(self.peek(1), "with") {
            self.advance();
            self.advance();
            ending = Some(self.parse_expression()?);
        }
        Ok(Stmt::Say { value, color, color_expr, ending, line })
    }

    fn parse_if(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        let cond = self.parse_expression()?;
        let body = self.parse_block()?;
        let mut branches = vec![(cond, body)];
        while self.match_kw(&["otherwise", "if"]) {
            self.advance();
            self.advance();
            let c = self.parse_expression()?;
            let b = self.parse_block()?;
            branches.push((c, b));
        }
        let mut otherwise = None;
        if self.match_kw(&["otherwise"]) {
            self.advance();
            otherwise = Some(self.parse_block()?);
        }
        Ok(Stmt::If { branches, otherwise, line })
    }

    fn parse_repeat(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["while"]) {
            self.advance();
            let cond = self.parse_expression()?;
            let body = self.parse_block()?;
            return Ok(Stmt::RepeatWhile { cond, body, line });
        }
        if self.match_kw(&["until"]) {
            self.advance();
            let cond = self.parse_expression()?;
            let body = self.parse_block()?;
            return Ok(Stmt::RepeatUntil { cond, body, line });
        }
        let count = self.parse_expression()?;
        self.consume_kw(&["times"])?;
        let body = self.parse_block()?;
        Ok(Stmt::RepeatTimes { count, body, line })
    }

    fn parse_foreach(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        self.advance();
        let var = self.expect_name()?;
        self.consume_kw(&["in"])?;
        let coll = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(Stmt::ForEach { var, coll, body, line })
    }

    fn parse_try(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        let body = self.parse_block()?;
        let mut handler_var = None;
        let mut handler = Vec::new();
        if self.match_kw(&["if", "an", "error", "occurs"]) {
            self.advance();
            self.advance();
            self.advance();
            self.advance();
            if self.match_kw(&["as"]) {
                self.advance();
                handler_var = Some(self.expect_ident()?);
            }
            handler = self.parse_block()?;
        }
        Ok(Stmt::Try { body, handler_var, handler, line })
    }

    fn parse_raise(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        self.consume_kw(&["an", "error", "saying"])?;
        let msg = self.parse_expression()?;
        Ok(Stmt::Raise { message: msg, line })
    }

    fn parse_define(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["a", "task", "called"]) {
            self.advance();
            self.advance();
            self.advance();
            let name = self.expect_ident()?;
            let mut params = Vec::new();
            if let Tok::Op(v) = &self.tok().tok {
                if v == ":" {
                    self.advance();
                }
            }
            if matches!(self.tok().tok, Tok::Indent) {
                self.advance();
                while word_is(self.tok(), "receive") {
                    self.advance();
                    loop {
                        let pname = self.expect_name()?;
                        let mut default = None;
                        if self.match_kw(&["with", "default", "value"]) {
                            self.advance();
                            self.advance();
                            self.advance();
                            default = Some(self.parse_expression()?);
                        }
                        params.push(Param { name: pname, default });
                        if let Tok::Op(v) = &self.tok().tok {
                            if v == "," {
                                self.advance();
                                continue;
                            }
                        }
                        break;
                    }
                }
                let mut body = Vec::new();
                while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                    body.push(self.parse_statement()?);
                }
                if matches!(self.tok().tok, Tok::Dedent) {
                    self.advance();
                }
                return Ok(Stmt::Task(TaskDef { name, params, body }));
            }
            return Ok(Stmt::Task(TaskDef { name, params, body: vec![] }));
        }
        if self.match_kw(&["a", "class", "called"]) {
            self.advance();
            self.advance();
            self.advance();
            let name = self.expect_ident()?;
            let mut parent = None;
            if self.match_kw(&["extends"]) {
                self.advance();
                parent = Some(self.expect_ident()?);
            }
            if let Tok::Op(v) = &self.tok().tok {
                if v == ":" {
                    self.advance();
                }
            }
            let mut properties = Vec::new();
            let mut constructor = None;
            let mut methods = Vec::new();
            if matches!(self.tok().tok, Tok::Indent) {
                self.advance();
                while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                    if self.match_kw(&["give", "it", "a", "property", "called"]) {
                        for _ in 0..5 {
                            self.advance();
                        }
                        properties.push(self.expect_ident()?);
                    } else if self.match_kw(&["constructor"]) {
                        self.advance();
                        let mut params = Vec::new();
                        if let Tok::Op(v) = &self.tok().tok {
                            if v == ":" {
                                self.advance();
                            }
                        }
                        if matches!(self.tok().tok, Tok::Indent) {
                            self.advance();
                            while word_is(self.tok(), "receive") {
                                self.advance();
                                loop {
                                    let pname = self.expect_name()?;
                                    let mut default = None;
                                    if self.match_kw(&["with", "default", "value"]) {
                                        self.advance();
                                        self.advance();
                                        self.advance();
                                        default = Some(self.parse_expression()?);
                                    }
                                    params.push(Param { name: pname, default });
                                    if let Tok::Op(v) = &self.tok().tok {
                                        if v == "," {
                                            self.advance();
                                            continue;
                                        }
                                    }
                                    break;
                                }
                            }
                            let mut body = Vec::new();
                            while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                                body.push(self.parse_statement()?);
                            }
                            if matches!(self.tok().tok, Tok::Dedent) {
                                self.advance();
                            }
                            constructor = Some((params, body));
                        }
                    } else if self.match_kw(&["define", "a", "task", "called"]) {
                        let t = self.parse_define()?;
                        if let Stmt::Task(td) = t {
                            methods.push(td);
                        }
                    } else {
                        return Err(self.err(
                            "A class body holds properties, a constructor and tasks",
                            "Use 'give it a property called ...', 'constructor:' or 'define a task called ...'",
                        ));
                    }
                }
                if matches!(self.tok().tok, Tok::Dedent) {
                    self.advance();
                }
            }
            return Ok(Stmt::Class(ClassDef { name, parent, properties, constructor, methods }));
        }
        // define <value> as <name>  (a constant)
        let value = self.parse_expression()?;
        self.consume_kw(&["as"])?;
        let cname = self.expect_ident()?;
        Ok(Stmt::Assign { name: cname, value, line })
    }

    fn parse_when(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["the", "app", "is", "idle"]) {
            for _ in 0..4 {
                self.advance();
            }
            let _body = self.parse_block()?;
            return Ok(Stmt::Gui { what: "idle".into(), detail: vec![], line });
        }
        if self.match_kw(&["files", "are", "dropped", "on"]) {
            for _ in 0..4 {
                self.advance();
            }
            let _ = self.expect_name()?;
            let _body = self.parse_block()?;
            return Ok(Stmt::Gui { what: "dropped".into(), detail: vec![], line });
        }
        let _ = self.expect_name()?;
        self.consume_kw(&["is"])?;
        let _evt = self.expect_name()?;
        let _body = self.parse_block()?;
        Ok(Stmt::Gui { what: "when".into(), detail: vec![], line })
    }

    fn parse_create(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["a", "program", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let name = self.expect_ident()?;
            return Ok(Stmt::Program(name, line));
        }
        if self.match_kw(&["a", "list", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let name = self.expect_ident()?;
            return Ok(Stmt::ListCreate { name, line });
        }
        if self.match_kw(&["a", "dictionary", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let name = self.expect_ident()?;
            return Ok(Stmt::DictCreate { name, line });
        }
        if self.match_kw(&["a", "window", "called"]) || self.match_kw(&["a", "dialog", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let name = self.expect_ident()?;
            if self.match_kw(&["as", "a", "dialog"]) {
                self.advance();
                self.advance();
                self.advance();
            }
            return Ok(Stmt::Gui { what: "window".into(), detail: vec![name], line });
        }
        for lt in ["vertical", "horizontal", "grid", "scrollable", "tab"] {
            if self.match_kw(&["a", lt, "layout", "called"]) {
                for _ in 0..4 {
                    self.advance();
                }
                let name = self.expect_ident()?;
                if self.match_kw(&["on"]) || self.match_kw(&["in"]) {
                    self.advance();
                    let _ = self.expect_name()?;
                }
                return Ok(Stmt::Gui {
                    what: format!("{}Layout", lt),
                    detail: vec![name],
                    line,
                });
            }
        }
        if self.match_kw(&["a", "table", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let table = self.expect_ident()?;
            self.consume_kw(&["in"])?;
            let db = self.expect_ident()?;
            self.expect_op(":")?;
            let mut columns = Vec::new();
            if matches!(self.tok().tok, Tok::Indent) {
                self.advance();
                while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                    self.consume_kw(&["add"])?;
                    if self.match_kw(&["a"]) {
                        self.advance();
                    } else {
                        self.consume_kw(&["an"])?;
                    }
                    let ctype = self.expect_ident()?;
                    self.consume_kw(&["column", "called"])?;
                    let cname = self.expect_ident()?;
                    let mut pk = false;
                    if self.match_kw(&["as", "the", "primary", "key"]) {
                        for _ in 0..4 {
                            self.advance();
                        }
                        pk = true;
                    }
                    columns.push((cname, ctype, pk));
                }
                if matches!(self.tok().tok, Tok::Dedent) {
                    self.advance();
                }
            }
            return Ok(Stmt::CreateTable { table, db, columns, line });
        }
        if self.match_kw(&["a"]) || self.match_kw(&["an"]) {
            self.advance();
            let class = self.expect_ident()?;
            if self.match_kw(&["called"]) {
                self.advance();
                let name = self.expect_ident()?;
                let mut args = Vec::new();
                let mut kwargs = Vec::new();
                if let Tok::Op(o) = &self.tok().tok {
                    if o == "(" {
                        let (a, kw) = self.parse_call_arguments()?;
                        args = a;
                        kwargs = kw;
                    }
                }
                return Ok(Stmt::ObjectCreate { class, name, args, kwargs, line });
            }
        }
        Err(self.err(
            "SEPL cannot read this 'create' line",
            "Try: create a list called x / create a window called w",
        ))
    }

    fn parse_add(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["a", "new"]) {
            self.advance();
            self.advance();
            let table;
            let db;
            if word_is(self.tok(), "record") && word_is(self.peek(1), "to") {
                self.advance();
                self.advance();
                table = self.expect_ident()?;
                self.consume_kw(&["in"])?;
                db = self.expect_ident()?;
            } else {
                table = self.expect_ident()?;
                self.consume_kw(&["to"])?;
                db = self.expect_ident()?;
            }
            let mut fields = Vec::new();
            if self.match_kw(&["with"]) {
                self.advance();
                loop {
                    let k = self.expect_ident()?;
                    self.expect_op("=")?;
                    let v = self.parse_expression()?;
                    fields.push((k, v));
                    if let Tok::Op(v2) = &self.tok().tok {
                        if v2 == "," {
                            self.advance();
                            continue;
                        }
                    }
                    break;
                }
            }
            if self.match_kw(&["in"]) {
                self.advance();
                let _ = self.expect_ident()?;
            }
            if let Tok::Op(o) = &self.tok().tok {
                if o == ":" {
                    self.advance();
                    if matches!(self.tok().tok, Tok::Indent) {
                        self.advance();
                        while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                            let k = self.expect_ident()?;
                            self.expect_op("=")?;
                            let v = self.parse_expression()?;
                            fields.push((k, v));
                        }
                        if matches!(self.tok().tok, Tok::Dedent) {
                            self.advance();
                        }
                    }
                }
            }
            return Ok(Stmt::InsertRecord { table, db, fields, line });
        }
        if self.match_kw(&["a", "row", "with"]) {
            self.advance();
            self.advance();
            self.advance();
            let row_expr = self.parse_expression()?;
            self.consume_kw(&["to"])?;
            let target = self.expect_ident()?;
            return Ok(Stmt::ListAdd { value: row_expr, target, line });
        }
        if self.match_kw(&["key"]) {
            self.advance();
            let k = self.parse_expression()?;
            self.consume_kw(&["with", "value"])?;
            let v = self.parse_expression()?;
            self.consume_kw(&["to"])?;
            let dvar = self.expect_ident()?;
            return Ok(Stmt::DictAddEntry { key: k, value: v, dict: dvar, line });
        }
        if self.match_kw(&["a", "menu", "called"]) || self.match_kw(&["an", "menu", "called"]) {
            self.advance();
            self.advance();
            self.advance();
            let name = self.expect_ident()?;
            if self.match_kw(&["saying"]) {
                self.advance();
                let _ = self.parse_expression()?;
            }
            if self.match_kw(&["on"]) {
                self.advance();
                let _ = self.expect_name()?;
            }
            return Ok(Stmt::Gui { what: "menu".into(), detail: vec![name], line });
        }
        if self.match_kw(&["a", "submenu", "called"]) {
            self.advance();
            self.advance();
            self.advance();
            let _name = self.expect_ident()?;
            if self.match_kw(&["saying"]) {
                self.advance();
                let _ = self.parse_expression()?;
            }
            self.consume_kw(&["to"])?;
            let _ = self.expect_name()?;
            return Ok(Stmt::Gui { what: "submenu".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "checkable", "menu", "item"])
            || self.match_kw(&["a", "radio", "menu", "item"])
            || self.match_kw(&["a", "menu", "item"])
        {
            while !self.at_stmt_end()
                && !self.match_kw(&["to"])
            {
                self.advance();
            }
            if self.match_kw(&["to"]) {
                self.advance();
                let _ = self.expect_name()?;
            }
            let _body = self.parse_block()?;
            return Ok(Stmt::Gui { what: "menuItem".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "menu", "separator"]) {
            for _ in 0..3 {
                self.advance();
            }
            self.consume_kw(&["to"])?;
            let _ = self.expect_name()?;
            return Ok(Stmt::Gui { what: "menuSeparator".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "toolbar", "called"]) {
            self.advance();
            self.advance();
            self.advance();
            let _ = self.expect_ident()?;
            if self.match_kw(&["on"]) {
                self.advance();
                let _ = self.expect_name()?;
            }
            return Ok(Stmt::Gui { what: "toolbar".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "tool", "called"]) {
            while !self.at_stmt_end() && !self.match_kw(&["to"]) {
                self.advance();
            }
            if self.match_kw(&["to"]) {
                self.advance();
                let _ = self.expect_name()?;
            }
            let _body = self.parse_block()?;
            return Ok(Stmt::Gui { what: "tool".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "statusbar", "called"]) {
            while !self.at_stmt_end() && !self.match_kw(&["on"]) {
                self.advance();
            }
            if self.match_kw(&["on"]) {
                self.advance();
                let _ = self.expect_name()?;
            }
            return Ok(Stmt::Gui { what: "statusbar".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "separator"]) {
            for _ in 0..2 {
                self.advance();
            }
            self.consume_kw(&["to"])?;
            let _ = self.expect_name()?;
            return Ok(Stmt::Gui { what: "separator".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "tab", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let _ = self.expect_ident()?;
            if self.match_kw(&["saying"]) {
                self.advance();
                let _ = self.parse_expression()?;
            }
            self.consume_kw(&["to"])?;
            let _ = self.expect_name()?;
            return Ok(Stmt::Gui { what: "tab".into(), detail: vec![], line });
        }
        if (self.match_kw(&["a"]) || self.match_kw(&["an"]))
            && matches!(&self.peek(1).tok, Tok::Keyword(_) | Tok::Ident(_))
        {
            self.advance();
            let mut ctl = tok_text(self.tok());
            self.advance();
            // control names run several words: "text box", "progress bar"...
            if word_is(self.tok(), "column") && word_is(self.peek(1), "called") {
                self.advance();
                self.advance();
                let cname = self.expect_ident()?;
                self.consume_kw(&["to"])?;
                let table = self.expect_ident()?;
                self.consume_kw(&["in"])?;
                let db = self.expect_ident()?;
                return Ok(Stmt::AddColumn { table, db, name: cname, ctype: ctl, line });
            }
            let multi_start = self.pos;
            while matches!(&self.tok().tok, Tok::Keyword(_) | Tok::Ident(_))
                && !self.match_kw(&["called"])
                && !self.match_kw(&["saying"])
                && !self.match_kw(&["to"])
                && !self.at_stmt_end()
            {
                ctl.push(' ');
                ctl.push_str(&tok_text(self.tok()));
                self.advance();
            }
            if self.match_kw(&["called"]) {
                self.advance();
                let _ = self.expect_ident()?;
                if self.match_kw(&["saying"]) {
                    self.advance();
                    let _ = self.parse_expression()?;
                }
                self.consume_kw(&["to"])?;
                let _ = self.expect_name()?;
                return Ok(Stmt::Gui { what: format!("ctl:{}", ctl), detail: vec![], line });
            }
            if self.match_kw(&["saying"]) {
                self.advance();
                let _ = self.parse_expression()?;
                if self.match_kw(&["with", "width"]) {
                    self.advance();
                    self.advance();
                    let _ = self.parse_expression()?;
                }
                self.consume_kw(&["to"])?;
                let _ = self.expect_name()?;
                return Ok(Stmt::Gui { what: format!("ctl:{}", ctl), detail: vec![], line });
            }
            self.pos = multi_start;
        }
        let val = self.parse_expression()?;
        self.consume_kw(&["to"])?;
        let target = self.expect_ident()?;
        Ok(Stmt::ListAdd { value: val, target, line })
    }

    fn at_stmt_end(&self) -> bool {
        match &self.tok().tok {
            Tok::Eof | Tok::Dedent | Tok::Indent => true,
            Tok::Op(v) if v == ":" => true,
            _ => self.tok().line != self.tokens[self.pos.saturating_sub(1)].line,
        }
    }

    fn parse_remove(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["key"]) {
            self.advance();
            // consume STRING/NUMBER directly to avoid the "key from dict" read
            let k = match self.tok().tok.clone() {
                Tok::Str(s) => {
                    self.advance();
                    Expr::Str(s)
                }
                Tok::Int(i) => {
                    self.advance();
                    Expr::Int(i)
                }
                Tok::Float(f) => {
                    self.advance();
                    Expr::Float(f)
                }
                _ => self.parse_expression()?,
            };
            self.consume_kw(&["from"])?;
            let dvar = self.expect_ident()?;
            return Ok(Stmt::DictRemove { key: k, dict: dvar, line });
        }
        if self.match_kw(&["row"]) {
            self.advance();
            let idx = self.parse_expression()?;
            self.consume_kw(&["from"])?;
            let target = self.expect_ident()?;
            return Ok(Stmt::ListRemove { value: None, index: Some(idx), target, line });
        }
        if self.match_kw(&["the", "menu", "item"]) {
            for _ in 0..4 {
                self.advance();
            }
            let _ = self.expect_name()?;
            return Ok(Stmt::Gui { what: "removeMenuItem".into(), detail: vec![], line });
        }
        if self.match_kw(&["a", "tab", "called"]) {
            for _ in 0..3 {
                self.advance();
            }
            let _ = self.expect_ident()?;
            self.consume_kw(&["from"])?;
            let _ = self.expect_ident()?;
            return Ok(Stmt::Gui { what: "removeTab".into(), detail: vec![], line });
        }
        // sepl.py conventions: a literal removes that value from a list;
        // a variable name removes that key from a dictionary
        let (v, from_dict) = match self.tok().tok.clone() {
            Tok::Str(_) | Tok::Int(_) | Tok::Float(_) => {
                let t = self.advance();
                let text = crate::lexer::tok_text(&t);
                let e = match t.tok {
                    Tok::Str(_) => Expr::Str(text),
                    Tok::Int(i) => Expr::Int(i),
                    _ => Expr::Float(text.parse().unwrap_or(0.0)),
                };
                (e, false)
            }
            Tok::Ident(name) => {
                self.advance();
                (Expr::Ident(name), true)
            }
            _ => (self.parse_expression()?, false),
        };
        self.consume_kw(&["from"])?;
        let target = self.expect_ident()?;
        if from_dict {
            return Ok(Stmt::DictRemove { key: v, dict: target, line });
        }
        Ok(Stmt::ListRemove { value: Some(v), index: None, target, line })
    }

    fn parse_set(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        if self.match_kw(&["the", "page", "title", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::PageTitle { value, line });
        }
        if self.match_kw(&["the", "theme", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::SetTheme { value, line });
        }
        if self.match_kw(&["the", "session"]) {
            self.advance();
            self.advance();
            let key = self.parse_expression()?;
            self.consume_kw(&["to"])?;
            let value = self.parse_expression()?;
            return Ok(Stmt::SetSession { key, value, line });
        }
        if self.match_kw(&["the", "flash"]) {
            self.advance();
            self.advance();
            let key = self.parse_expression()?;
            self.consume_kw(&["to"])?;
            let value = self.parse_expression()?;
            return Ok(Stmt::SetFlash { key, value, line });
        }
        if self.match_kw(&["the", "response", "type", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::ResponseType { value, line });
        }
        if self.match_kw(&["the", "response", "code", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::ResponseCode { value, line });
        }
        if self.match_kw(&["the", "content", "type", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::ResponseType { value, line });
        }
        if self.match_kw(&["the", "header"]) {
            self.advance();
            self.advance();
            let name = self.parse_expression()?;
            self.consume_kw(&["to"])?;
            let value = self.parse_expression()?;
            return Ok(Stmt::SetHeader { name, value, line });
        }
        if self.match_kw(&["the", "layout", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::SetLayout { value, line });
        }
        if self.match_kw(&["item"]) {
            self.advance();
            let idx = self.parse_expression()?;
            self.consume_kw(&["in"])?;
            let lst = self.expect_ident()?;
            self.consume_kw(&["to"])?;
            let val = self.parse_expression()?;
            return Ok(Stmt::ListSetItem { list: lst, index: idx, value: val, line });
        }
        if matches!(self.tok().tok, Tok::Str(_) | Tok::Int(_) | Tok::Float(_)) {
            let key = self.parse_expression()?;
            self.consume_kw(&["in"])?;
            let dvar = self.expect_ident()?;
            self.consume_kw(&["to"])?;
            let val = self.parse_expression()?;
            return Ok(Stmt::DictSet { key, dict: dvar, value: val, line });
        }
        if self.match_kw(&["its"]) {
            self.advance();
            let prop = tok_text(self.tok());
            self.advance();
            if prop == "size" || prop == "position" {
                self.consume_kw(&["to"])?;
                let _w = self.parse_expression()?;
                self.consume_kw(&["by"])?;
                let _h = self.parse_expression()?;
            } else {
                self.consume_kw(&["to"])?;
                let _ = self.parse_expression()?;
            }
            return Ok(Stmt::Gui { what: "setIts".into(), detail: vec![prop], line });
        }
        // set <name> to <value> - a plain variable assignment, in words
        if matches!(&self.tok().tok, Tok::Ident(_))
            && crate::lexer::word_is(self.peek(1), "to")
        {
            let name = self.expect_ident()?;
            self.advance();
            let value = self.parse_expression()?;
            return Ok(Stmt::Assign { name, value, line });
        }
        let name = self.expect_ident()?;
        if self.match_kw(&["layout", "to"]) {
            self.advance();
            self.advance();
            let _ = self.expect_ident()?;
            return Ok(Stmt::Gui { what: "setLayout".into(), detail: vec![name], line });
        }
        let prop = tok_text(self.tok());
        self.advance();
        if matches!(prop.as_str(), "size" | "position") {
            self.consume_kw(&["to"])?;
            let _w = self.parse_expression()?;
            self.consume_kw(&["by"])?;
            let _h = self.parse_expression()?;
            return Ok(Stmt::Gui { what: "setWinProp".into(), detail: vec![name, prop], line });
        }
        if matches!(prop.as_str(), "min" | "max") {
            self.consume_kw(&["size", "to"])?;
            let _w = self.parse_expression()?;
            self.consume_kw(&["by"])?;
            let _h = self.parse_expression()?;
            return Ok(Stmt::Gui { what: "setWinProp".into(), detail: vec![name, prop], line });
        }
        if self.match_kw(&["field", "widths", "to"]) {
            self.advance();
            self.advance();
            self.advance();
            let _ = self.parse_expression()?;
            return Ok(Stmt::Gui {
                what: "setProp".into(),
                detail: vec![name, "fieldwidths".into()],
                line,
            });
        }
        if word_is(self.tok(), "row") {
            if let Tok::Int(_) = self.peek(1).tok {
                self.advance();
                let _row = self.parse_expression()?;
                self.consume_kw(&["to"])?;
                let _val = self.parse_expression()?;
                return Ok(Stmt::Gui { what: "setRow".into(), detail: vec![name], line });
            }
        }
        if word_is(self.tok(), "column") {
            if let Tok::Str(_) = self.peek(1).tok {
                self.advance();
                let _ = self.parse_expression()?;
                self.consume_kw(&["to"])?;
                let _val = self.parse_expression()?;
                return Ok(Stmt::Gui { what: "setColWidth".into(), detail: vec![name], line });
            }
        }
        self.consume_kw(&["to"])?;
        let _val = self.parse_expression()?;
        if prop == "font" && word_is(self.tok(), "size") {
            self.advance();
            let _ = self.parse_expression()?;
            while self.match_kw(&["bold"]) || self.match_kw(&["italic"]) {
                self.advance();
            }
        }
        Ok(Stmt::Gui { what: "setProp".into(), detail: vec![name, prop], line })
    }

    fn parse_put(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        // put the page "header.se"        - include another page inline
        // put the page content            - a layout inserts the page here
        let content_read = crate::lexer::word_is(self.peek(1), "page")
            && matches!(&self.peek(2).tok, Tok::Ident(w) if w.eq_ignore_ascii_case("content"));
        if self.match_kw(&["the", "page"]) {
            self.advance();
            self.advance();
            if content_read {
                self.advance();
                return Ok(Stmt::PutPageContent { line });
            }
            let file = self.parse_expression()?;
            return Ok(Stmt::IncludePage { file, line });
        }
        // put an app bar saying "MediBED"  - the app's top bar with its name
        if self.match_kw(&["an", "app", "bar"]) {
            self.advance();
            self.advance();
            self.advance();
            self.consume_kw(&["saying"])?;
            let value = self.parse_expression()?;
            return Ok(Stmt::PutPage {
                what: "appbar".into(),
                value: Some(value),
                key: None,
                label: None,
                items: None,
                line,
            });
        }
        // put the user chip saying "Ahmed" - who is signed in, top right
        if self.match_kw(&["the", "user"]) && crate::lexer::word_is(self.peek(2), "chip") {
            self.advance();
            self.advance();
            self.advance();
            self.consume_kw(&["saying"])?;
            let value = self.parse_expression()?;
            return Ok(Stmt::PutPage {
                what: "userchip".into(),
                value: Some(value),
                key: None,
                label: None,
                items: None,
                line,
            });
        }
        // put raw <expr> / put the raw text <expr> - write without escaping
        let raw_the = self.match_kw(&["the", "raw"]);
        let raw_bare = self.match_kw(&["raw"]);
        if raw_the || raw_bare {
            self.advance();
            if raw_the {
                self.advance();
            }
            if self.match_kw(&["text"]) {
                self.advance();
            }
            let value = self.parse_expression()?;
            return Ok(Stmt::PutPage {
                what: "raw".into(),
                value: Some(value),
                key: None,
                label: None,
                items: None,
                line,
            });
        }
        // put <expr>                          - a paragraph of text
        // put a heading saying "..." [with level N]
        // put a paragraph saying "..."
        // put a link to "/x" saying "Label"
        // put an image with source "/logo.png" [saying "alt"]
        // put a list with [...]
        // put a table with [...]
        // put a text box called "name" [saying "Label"]
        // put a password box called "pass" [saying "Label"]
        // put a text area called "msg" [saying "Label"]
        // put a dropdown called "pick" with [...]
        // put a checkbox called "ok" saying "I agree"
        // put a submit button saying "Save"
        if !self.match_kw(&["a"]) && !self.match_kw(&["an"]) {
            let value = self.parse_expression()?;
            return Ok(Stmt::PutPage {
                what: "paragraph".into(),
                value: Some(value),
                key: None,
                label: None,
                items: None,
                line,
            });
        }
        self.advance();
        let word = self.expect_ident()?;
        let what = word.to_lowercase();
        let key_of = |s: &mut Self| -> Option<String> {
            if s.match_kw(&["called"]) {
                s.advance();
                let t = s.tok().clone();
                if matches!(t.tok, Tok::Str(_)) {
                    s.advance();
                    return Some(crate::lexer::tok_text(&t));
                }
                return Some(s.expect_ident().ok()?);
            }
            None
        };
        let saying_of = |s: &mut Self| -> PResult<Option<Expr>> {
            if s.match_kw(&["saying"]) {
                s.advance();
                return Ok(Some(s.parse_expression()?));
            }
            Ok(None)
        };
        let items_of = |s: &mut Self| -> PResult<Option<Expr>> {
            if s.match_kw(&["with"]) {
                s.advance();
                return Ok(Some(s.parse_expression()?));
            }
            Ok(None)
        };
        match what.as_str() {
            "heading" | "paragraph" | "title" => {
                self.consume_kw(&["saying"])?;
                let value = self.parse_expression()?;
                let mut level = String::new();
                if what == "heading" && self.match_kw(&["with", "level"]) {
                    self.advance();
                    self.advance();
                    if let Tok::Int(n) = self.tok().tok {
                        level = n.to_string();
                        self.advance();
                    }
                }
                Ok(Stmt::PutPage {
                    what: if what == "paragraph" { "paragraph".into() } else { "heading".into() },
                    value: Some(value),
                    key: if level.is_empty() { None } else { Some(level) },
                    label: None,
                    items: None,
                    line,
                })
            }
            "link" => {
                // put a link button to "/x" saying "Label" - an anchor styled as a button
                let as_button = self.match_kw(&["button"]);
                if as_button {
                    self.advance();
                }
                self.consume_kw(&["to"])?;
                let url = self.parse_expression()?;
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: if as_button { "linkbtn" } else { "link" }.into(),
                    value: Some(url),
                    key: None,
                    label,
                    items: None,
                    line,
                })
            }
            "image" => {
                self.consume_kw(&["with", "source"])?;
                let src = self.parse_expression()?;
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "image".into(),
                    value: Some(src),
                    key: None,
                    label,
                    items: None,
                    line,
                })
            }
            "list" | "table" => {
                self.consume_kw(&["with"])?;
                let items = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what,
                    value: None,
                    key: None,
                    label: None,
                    items: Some(items),
                    line,
                })
            }
            "text" | "password" => {
                // "text box" / "password box" / "text area"
                if self.match_kw(&["box"]) {
                    self.advance();
                }
                let mut kind = if what == "text" { "textbox" } else { "password" };
                if what == "text" && self.match_kw(&["area"]) {
                    self.advance();
                    kind = "textarea";
                }
                let key = key_of(self);
                let label = saying_of(self)?;
                // with value X - the field starts filled in (edit forms)
                let mut default_value = None;
                if self.match_kw(&["with"]) {
                    self.advance();
                    if self.match_kw(&["value"]) {
                        self.advance();
                    }
                    default_value = Some(self.parse_expression()?);
                }
                Ok(Stmt::PutPage {
                    what: kind.into(),
                    value: None,
                    key,
                    label,
                    items: default_value,
                    line,
                })
            }
            "date" => {
                // put a date picker called "due" saying "Due date"
                // [with value "2026-01-31"] - a real date widget
                if self.match_kw(&["picker"]) {
                    self.advance();
                }
                if self.match_kw(&["box"]) {
                    self.advance();
                }
                let key = key_of(self);
                let label = saying_of(self)?;
                let mut default_value = None;
                if self.match_kw(&["with"]) {
                    self.advance();
                    if self.match_kw(&["value"]) {
                        self.advance();
                    }
                    default_value = Some(self.parse_expression()?);
                }
                Ok(Stmt::PutPage {
                    what: "datepicker".into(),
                    value: None,
                    key,
                    label,
                    items: default_value,
                    line,
                })
            }
            "area" => {
                let key = key_of(self);
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "textarea".into(),
                    value: None,
                    key,
                    label,
                    items: None,
                    line,
                })
            }
            "dropdown" => {
                let key = key_of(self);
                let items = items_of(self)?;
                Ok(Stmt::PutPage {
                    what: "dropdown".into(),
                    value: None,
                    key,
                    label: None,
                    items,
                    line,
                })
            }
            "checkbox" => {
                let key = key_of(self);
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "checkbox".into(),
                    value: None,
                    key,
                    label,
                    items: None,
                    line,
                })
            }
            "file" => {
                if self.match_kw(&["box"]) {
                    self.advance();
                }
                let key = key_of(self);
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "filebox".into(),
                    value: None,
                    key,
                    label,
                    items: None,
                    line,
                })
            }
            "empty" => {
                // put an empty line - a visual gap on the page
                if self.match_kw(&["line"]) {
                    self.advance();
                    return Ok(Stmt::PutPage {
                        what: "emptyline".into(),
                        value: None,
                        key: None,
                        label: None,
                        items: None,
                        line,
                    });
                }
                // put an empty state saying "Nothing here yet" - friendly no-data box
                if self.match_kw(&["state"]) {
                    self.advance();
                    self.consume_kw(&["saying"])?;
                    let value = self.parse_expression()?;
                    return Ok(Stmt::PutPage {
                        what: "emptystate".into(),
                        value: Some(value),
                        key: None,
                        label: None,
                        items: None,
                        line,
                    });
                }
                return Err(self.err(
                    "SEPL cannot put an 'empty' on the page",
                    "Try: put an empty line, or put an empty state saying \"...\"",
                ));
            }
            "subtitle" => {
                self.consume_kw(&["saying"])?;
                let value = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: "subtitle".into(),
                    value: Some(value),
                    key: None,
                    label: None,
                    items: None,
                    line,
                })
            }
            "stat" => {
                // put a stat card saying 12 with "Registered Doctors"
                if self.match_kw(&["card"]) {
                    self.advance();
                }
                self.consume_kw(&["saying"])?;
                let value = self.parse_expression()?;
                self.consume_kw(&["with"])?;
                if self.match_kw(&["label"]) {
                    self.advance();
                }
                let label = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: "stat".into(),
                    value: Some(value),
                    key: None,
                    label: Some(label),
                    items: None,
                    line,
                })
            }
            "breadcrumb" => {
                self.consume_kw(&["with"])?;
                let items = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: "breadcrumb".into(),
                    value: None,
                    key: None,
                    label: None,
                    items: Some(items),
                    line,
                })
            }
            "badge" => {
                // put a badge saying "Open" [with color "green"]
                let value = saying_of(self)?;
                let mut color = None;
                if self.match_kw(&["with", "color"]) {
                    self.advance();
                    self.advance();
                    color = Some(self.parse_expression()?);
                }
                Ok(Stmt::PutPage {
                    what: "badge".into(),
                    value,
                    key: None,
                    label: None,
                    items: color,
                    line,
                })
            }
            "progress" => {
                // put a progress bar showing 40 [with label "Half way"]
                if self.match_kw(&["bar"]) {
                    self.advance();
                }
                self.consume_kw(&["showing"])?;
                let value = self.parse_expression()?;
                let mut label = None;
                if self.match_kw(&["with", "label"]) {
                    self.advance();
                    self.advance();
                    label = Some(self.parse_expression()?);
                }
                Ok(Stmt::PutPage {
                    what: "progress".into(),
                    value: Some(value),
                    key: None,
                    label,
                    items: None,
                    line,
                })
            }
            "bar" => {
                // put a bar chart with theData  (list of dicts with label/value)
                if self.match_kw(&["chart"]) {
                    self.advance();
                }
                self.consume_kw(&["with"])?;
                let items = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: "barchart".into(),
                    value: None,
                    key: None,
                    label: None,
                    items: Some(items),
                    line,
                })
            }
            "avatar" => {
                // put an avatar saying "Ahmed" - initials in a circle
                let value = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "avatar".into(),
                    value,
                    key: None,
                    label: None,
                    items: None,
                    line,
                })
            }
            "pager" => {
                // put a pager showing 2 of 10 [with url "/tasks.se?page="]
                self.consume_kw(&["showing"])?;
                let value = self.parse_expression()?;
                self.consume_kw(&["of"])?;
                let label = self.parse_expression()?;
                let mut url = None;
                if self.match_kw(&["with", "url"]) {
                    self.advance();
                    self.advance();
                    url = Some(self.parse_expression()?);
                }
                Ok(Stmt::PutPage {
                    what: "pager".into(),
                    value: Some(value),
                    key: None,
                    label: Some(label),
                    items: url,
                    line,
                })
            }
            "key" => {
                // put a key/value list with theRecord - a detail page's facts
                self.expect_op("/")?;
                self.consume_kw(&["value", "list"])?;
                self.consume_kw(&["with"])?;
                let items = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: "kvlist".into(),
                    value: None,
                    key: None,
                    label: None,
                    items: Some(items),
                    line,
                })
            }
            "danger" | "secondary" => {
                // put a danger submit saying "Delete" / put a secondary submit saying "Cancel"
                self.consume_kw(&["submit"])?;
                if self.match_kw(&["button"]) {
                    self.advance();
                }
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: if what == "danger" { "submit-danger" } else { "submit-plain" }.into(),
                    value: None,
                    key: None,
                    label,
                    items: None,
                    line,
                })
            }
            "notice" | "warning" | "error" => {
                // put a notice/warning/error saying "..." - a callout box
                self.consume_kw(&["saying"])?;
                let value = self.parse_expression()?;
                Ok(Stmt::PutPage {
                    what: if what == "error" { "errorbox".into() } else { what.into() },
                    value: Some(value),
                    key: None,
                    label: None,
                    items: None,
                    line,
                })
            }
            "submit" => {
                if self.match_kw(&["button"]) {
                    self.advance();
                }
                let label = saying_of(self)?;
                Ok(Stmt::PutPage {
                    what: "submit".into(),
                    value: None,
                    key: None,
                    label,
                    items: None,
                    line,
                })
            }
            _ => Err(self.err(
                &format!("SEPL cannot put a '{}' on the page", what),
                "Try: put a heading/paragraph/link/image/list/table/card/badge/avatar, a progress bar, a bar chart, a pager, a key/value list, or a form field",
            )),
        }
    }

    fn parse_db_change(&mut self) -> PResult<Stmt> {
        let line = self.line();
        let verb = tok_text(self.tok()).to_lowercase();
        self.advance();
        if verb == "change" {
            self.consume_kw(&["the"])?;
            let table = self.expect_ident()?;
            if let Tok::Op(v) = &self.tok().tok {
                if v == "." {
                    self.advance();
                }
            }
            let fld = self.expect_ident()?;
            self.consume_kw(&["to"])?;
            let val = self.parse_expression()?;
            return Ok(Stmt::UpdateRecords {
                table,
                db: "__current_db__".into(),
                sets: vec![(fld, val)],
                where_: None,
                line,
            });
        }
        if verb == "delete" {
            if self.match_kw(&["file"]) {
                self.advance();
                let path = self.parse_expression()?;
                return Ok(Stmt::CallExprStmt {
                    expr: Expr::Call {
                        name: "deleteFile".into(),
                        args: vec![path],
                        kwargs: vec![],
                        line,
                    },
                    line,
                });
            }
            self.consume_kw(&["records"])?;
            self.consume_kw(&["from"])?;
            let table = self.expect_ident()?;
            self.consume_kw(&["in"])?;
            let db = self.expect_ident()?;
            let mut where_ = None;
            if self.match_kw(&["where"]) {
                self.advance();
                let col = self.expect_ident()?;
                let op = tok_text(self.tok());
                self.advance();
                let val = self.parse_expression()?;
                where_ = Some((col, op, val));
            }
            return Ok(Stmt::DeleteRecords { table, db, where_, line });
        }
        let mut all_records = false;
        if self.match_kw(&["all"]) {
            self.advance();
            self.consume_kw(&["records"])?;
            all_records = true;
        }
        if self.match_kw(&["in"]) {
            self.advance();
        }
        let table = self.expect_ident()?;
        self.consume_kw(&["in"])?;
        let db = self.expect_ident()?;
        self.expect_op(":")?;
        let mut sets = Vec::new();
        let mut where_ = None;
        if matches!(self.tok().tok, Tok::Indent) {
            self.advance();
            while !matches!(self.tok().tok, Tok::Dedent | Tok::Eof) {
                self.consume_kw(&["set"])?;
                let field = self.expect_ident()?;
                self.expect_op("=")?;
                let val = self.parse_expression()?;
                sets.push((field, val));
                if self.match_kw(&["where"]) {
                    self.advance();
                    let col = self.expect_ident()?;
                    let op = tok_text(self.tok());
                    self.advance();
                    let val = self.parse_expression()?;
                    where_ = Some((col, op, val));
                }
            }
            if matches!(self.tok().tok, Tok::Dedent) {
                self.advance();
            }
        }
        if !all_records && where_.is_none() {
            return Err(self.err(
                "'update' without a where condition would change every record",
                "Add a where condition, or say 'update all records'",
            ));
        }
        Ok(Stmt::UpdateRecords { table, db, sets, where_, line })
    }

    fn parse_from_import(&mut self) -> PResult<Stmt> {
        let line = self.line();
        self.advance();
        let module = self.expect_ident()?;
        self.consume_kw(&["import"])?;
        if let Tok::Op(v) = &self.tok().tok {
            if v == "*" {
                self.advance();
                return Ok(Stmt::FromImport { module, names: vec![], star: true, line });
            }
        }
        let mut names = Vec::new();
        loop {
            let n = self.expect_ident()?;
            let mut alias = None;
            if self.match_kw(&["as"]) {
                self.advance();
                alias = Some(self.expect_ident()?);
            }
            names.push((n, alias));
            if let Tok::Op(v) = &self.tok().tok {
                if v == "," {
                    self.advance();
                    continue;
                }
            }
            break;
        }
        Ok(Stmt::FromImport { module, names, star: false, line })
    }
}
