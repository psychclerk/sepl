//! Expression grammar for the SEPL console runtime (mirrors sepl.py).

use crate::ast::*;
use crate::lexer::{tok_text, word_is, Tok};
use crate::parser::{Parser, PResult, SeplParseError};

impl Parser {

    #[allow(dead_code)]
pub fn parse_call_expr(&mut self) -> PResult<Expr> {
        self.parse_expression()
    }

    pub fn parse_expression(&mut self) -> PResult<Expr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> PResult<Expr> {
        let mut left = self.parse_and()?;
        while self.match_kw(&["or"]) {
            let line = self.line();
            self.advance();
            let right = self.parse_and()?;
            left = Expr::BinOp("or".into(), Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> PResult<Expr> {
        let mut left = self.parse_not()?;
        while self.match_kw(&["and"]) {
            let line = self.line();
            self.advance();
            let right = self.parse_not()?;
            left = Expr::BinOp("and".into(), Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> PResult<Expr> {
        if self.match_kw(&["not"]) {
            let line = self.line();
            self.advance();
            let operand = self.parse_not()?;
            return Ok(Expr::UnaryOp("not".into(), Box::new(operand), line));
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> PResult<Expr> {
        let mut left = self.parse_additive()?;
        loop {
            let op_tok = self.tok().clone();
            match &op_tok.tok {
                Tok::Op(v) if matches!(v.as_str(), "==" | "!=" | ">" | "<" | ">=" | "<=") => {
                    self.advance();
                    let right = self.parse_additive()?;
                    left = Expr::BinOp(v.clone(), Box::new(left), Box::new(right), op_tok.line);
                }
                // natural comparisons: is empty / is not empty /
                // is bigger than / is smaller than / is at least / is at most
                Tok::Keyword(k) if k == "is" => {
                    let line = op_tok.line;
                    let negated = word_is(self.peek(1), "not");
                    let skip = if negated { 2 } else { 1 };
                    let (op, empty): (&str, bool) = if word_is(self.peek(skip), "empty") {
                        (if negated { "!=" } else { "==" }, true)
                    } else if word_is(self.peek(skip), "bigger")
                        || word_is(self.peek(skip), "greater")
                    {
                        (">", false)
                    } else if word_is(self.peek(skip), "smaller")
                        || word_is(self.peek(skip), "less")
                    {
                        ("<", false)
                    } else if word_is(self.peek(skip), "at")
                        && word_is(self.peek(skip + 1), "least")
                    {
                        (">=", false)
                    } else if word_is(self.peek(skip), "at")
                        && word_is(self.peek(skip + 1), "most")
                    {
                        ("<=", false)
                    } else {
                        break;
                    };
                    for _ in 0..skip {
                        self.advance();
                    }
                    if empty {
                        self.advance();
                        left = Expr::BinOp(
                            op.into(),
                            Box::new(left),
                            Box::new(Expr::Str(String::new())),
                            line,
                        );
                    } else {
                        self.advance();
                        self.advance();
                        let right = self.parse_additive()?;
                        left = Expr::BinOp(op.into(), Box::new(left), Box::new(right), line);
                    }
                }
                Tok::Keyword(k) if k == "has" && word_is(self.peek(1), "key") => {
                    self.advance();
                    self.advance();
                    let right = self.parse_additive()?;
                    left = match left {
                        Expr::Ident(name) => Expr::DictHasKey {
                            key: Box::new(right),
                            dict: name,
                            line: op_tok.line,
                        },
                        other => Expr::BinOp(
                            "hasKey".into(),
                            Box::new(other),
                            Box::new(right),
                            op_tok.line,
                        ),
                    };
                }
                Tok::Keyword(k) if k == "contains" => {
                    self.advance();
                    let right = self.parse_additive()?;
                    left = match left {
                        Expr::Ident(name) => Expr::DictContains {
                            key: Box::new(right),
                            dict: name,
                            line: op_tok.line,
                        },
                        other => Expr::BinOp(
                            "contains".into(),
                            Box::new(other),
                            Box::new(right),
                            op_tok.line,
                        ),
                    };
                }
                _ => break,
            }
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> PResult<Expr> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let mut joined_with = false;
            let op = match &self.tok().tok {
                Tok::Op(v) if v == "+" || v == "-" => v.clone(),
                // "joined with" reads like + but keeps its plain words
                Tok::Ident(k) if k.eq_ignore_ascii_case("joined")
                    && word_is(self.peek(1), "with") =>
                {
                    joined_with = true;
                    "+".to_string()
                }
                _ => break,
            };
            let line = self.line();
            self.advance();
            if joined_with {
                self.advance();
            }
            let right = self.parse_multiplicative()?;
            left = Expr::BinOp(op, Box::new(left), Box::new(right), line);
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> PResult<Expr> {
        let mut left = self.parse_power()?;
        while let Tok::Op(v) = &self.tok().tok {
            if v == "*" || v == "/" || v == "%" {
                let op = v.clone();
                let line = self.line();
                self.advance();
                let right = self.parse_power()?;
                left = Expr::BinOp(op, Box::new(left), Box::new(right), line);
            } else {
                break;
            }
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> PResult<Expr> {
        let left = self.parse_unary()?;
        if let Tok::Op(v) = &self.tok().tok {
            if v == "^" {
                let line = self.line();
                self.advance();
                let right = self.parse_power()?;
                return Ok(Expr::BinOp("^".into(), Box::new(left), Box::new(right), line));
            }
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> PResult<Expr> {
        if let Tok::Op(v) = &self.tok().tok {
            if v == "-" {
                let line = self.line();
                self.advance();
                let operand = self.parse_unary()?;
                return Ok(Expr::UnaryOp("-".into(), Box::new(operand), line));
            }
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> PResult<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            if let Tok::Op(v) = &self.tok().tok {
                if v == "." {
                    let line = self.line();
                    self.advance();
                    let attr = self.expect_ident()?;
                    if let Tok::Op(o) = &self.tok().tok {
                        if o == "(" {
                            let (args, kwargs) = self.parse_call_arguments()?;
                            expr = Expr::MethodCall {
                                obj: Box::new(expr),
                                name: attr,
                                args,
                                kwargs,
                                line,
                            };
                            continue;
                        }
                    }
                    expr = Expr::Attr { obj: Box::new(expr), name: attr, line };
                    continue;
                }
                if v == "[" {
                    let line = self.line();
                    self.advance();
                    let index = self.parse_expression()?;
                    self.expect_op("]")?;
                    expr = Expr::Index { obj: Box::new(expr), index: Box::new(index), line };
                    continue;
                }
            }
            break;
        }
        Ok(expr)
    }

    pub fn parse_call_arguments(&mut self) -> PResult<(Vec<Expr>, Vec<(String, Expr)>)> {
        self.expect_op("(")?;
        let mut args = Vec::new();
        let mut kwargs = Vec::new();
        if !matches!(&self.tok().tok, Tok::Op(v) if v == ")") {
            loop {
                if let Tok::Ident(name) = self.tok().tok.clone() {
                    if let Tok::Op(v) = &self.peek(1).tok {
                        if v == "=" {
                            if let Tok::Op(v2) = &self.peek(2).tok {
                                if v2 == "=" {
                                } else {
                                    self.advance();
                                    self.advance();
                                    let val = self.parse_expression()?;
                                    kwargs.push((name, val));
                                    if let Tok::Op(vc) = &self.tok().tok {
                                        if vc == "," {
                                            self.advance();
                                            continue;
                                        }
                                    }
                                    break;
                                }
                            } else {
                                self.advance();
                                self.advance();
                                let val = self.parse_expression()?;
                                kwargs.push((name, val));
                                if let Tok::Op(vc) = &self.tok().tok {
                                    if vc == "," {
                                        self.advance();
                                        continue;
                                    }
                                }
                                break;
                            }
                        }
                    }
                }
                args.push(self.parse_expression()?);
                if let Tok::Op(v) = &self.tok().tok {
                    if v == "," {
                        self.advance();
                        continue;
                    }
                }
                break;
            }
        }
        self.expect_op(")")?;
        Ok((args, kwargs))
    }

    pub fn parse_primary_ask(&mut self) -> PResult<Expr> {
        let line = self.line();
        self.advance();
        let kind = if self.match_kw(&["a", "question", "saying"]) {
            self.advance();
            self.advance();
            self.advance();
            AskKind::Question
        } else if self.match_kw(&["ok", "cancel", "saying"]) {
            self.advance();
            self.advance();
            self.advance();
            AskKind::OkCancel
        } else if self.match_kw(&["yes", "no", "cancel", "saying"]) {
            for _ in 0..4 {
                self.advance();
            }
            AskKind::YesNoCancel
        } else if self.match_kw(&["retry", "cancel", "saying"]) {
            self.advance();
            self.advance();
            self.advance();
            AskKind::RetryCancel
        } else if self.match_kw(&["for", "text", "saying"]) {
            self.advance();
            self.advance();
            self.advance();
            AskKind::ForText
        } else if self.match_kw(&["for", "a", "number", "saying"]) {
            for _ in 0..4 {
                self.advance();
            }
            AskKind::ForNumber
        } else if self.match_kw(&["for", "password", "saying"]) {
            for _ in 0..4 {
                self.advance();
            }
            AskKind::ForPassword
        } else if self.match_kw(&["for", "long", "text", "saying"]) {
            for _ in 0..4 {
                self.advance();
            }
            AskKind::ForLongText
        } else if self.match_kw(&["from", "choices"]) {
            self.advance();
            self.advance();
            let mut choices = Vec::new();
            self.expect_op("[")?;
            loop {
                choices.push(self.parse_expression()?);
                if let Tok::Op(v) = &self.tok().tok {
                    if v == "," {
                        self.advance();
                        continue;
                    }
                }
                break;
            }
            self.expect_op("]")?;
            self.consume_kw(&["saying"])?;
            AskKind::FromChoices
        } else {
            return Err(self.err(
                "SEPL cannot read this ask line",
                "Try: ask a question saying \"...\" or ask for text saying \"...\"",
            ));
        };
        let prompt = if self.match_kw(&["called"]) {
            self.advance();
            let _var = self.expect_ident()?;
            None
        } else if matches!(self.tok().tok, Tok::Dedent | Tok::Eof) || self.tok().line != line {
            None
        } else {
            Some(Box::new(self.parse_expression()?))
        };
        Ok(Expr::AskDialog { kind, prompt, choices: None, line })
    }

    fn parse_primary(&mut self) -> PResult<Expr> {
        let line = self.line();
        let tok = self.tok().clone();
        match &tok.tok {
            Tok::Int(v) => {
                self.advance();
                Ok(Expr::Int(*v))
            }
            Tok::Float(v) => {
                self.advance();
                Ok(Expr::Float(*v))
            }
            Tok::Str(s) => {
                self.advance();
                if word_is(self.tok(), "from") {
                    self.advance();
                    let dvar = self.expect_ident()?;
                    return Ok(Expr::DictGet {
                        key: Box::new(Expr::Str(s.clone())),
                        dict: dvar,
                        line,
                    });
                }
                Ok(Expr::Str(s.clone()))
            }
            Tok::Keyword(k) if k == "true" => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            Tok::Keyword(k) if k == "false" => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            Tok::Keyword(k) if k == "nothing" => {
                self.advance();
                Ok(Expr::Nothing)
            }
            Tok::Op(v) if v == "[" => {
                self.advance();
                let mut items = Vec::new();
                if !matches!(&self.tok().tok, Tok::Op(o) if o == "]") {
                    loop {
                        items.push(self.parse_expression()?);
                        if let Tok::Op(o) = &self.tok().tok {
                            if o == "," {
                                self.advance();
                                continue;
                            }
                        }
                        break;
                    }
                }
                self.expect_op("]")?;
                Ok(Expr::List(items))
            }
            Tok::Op(v) if v == "{" => {
                self.advance();
                let mut items = Vec::new();
                if !matches!(&self.tok().tok, Tok::Op(o) if o == "}") {
                    loop {
                        let k = self.parse_expression()?;
                        self.expect_op(":")?;
                        let val = self.parse_expression()?;
                        items.push((k, val));
                        if let Tok::Op(o) = &self.tok().tok {
                            if o == "," {
                                self.advance();
                                continue;
                            }
                        }
                        break;
                    }
                }
                self.expect_op("}")?;
                Ok(Expr::Dict(items))
            }
            Tok::Op(v) if v == "(" => {
                self.advance();
                let e = self.parse_expression()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Tok::Keyword(k) if k == "convert" => {
                self.advance();
                // the operand runs to the "to" word: convert count + 1 to text
                let val = self.parse_additive()?;
                self.consume_kw(&["to"])?;
                let ttype = tok_text(self.tok());
                self.advance();
                Ok(Expr::Convert { value: Box::new(val), target: ttype, line })
            }
            Tok::Keyword(k) if k == "read" => {
                self.advance();
                self.consume_kw(&["the", "file"])?;
                let path = self.parse_expression()?;
                Ok(Expr::FileRead { path: Box::new(path), line })
            }
            Tok::Keyword(k) if k == "ask" => self.parse_primary_ask(),
            Tok::Keyword(k) if k == "the" => {
                // web request reads: the query value "q" / the posted value "u" /
                // the session "user" / the cookie value "pref" / the flash "saved" /
                // the request path / the request method / the session id
                if (word_is(self.peek(1), "query") || word_is(self.peek(1), "posted"))
                    && word_is(self.peek(2), "value")
                {
                    let source = if word_is(self.peek(1), "query") {
                        RequestSource::Query
                    } else {
                        RequestSource::Posted
                    };
                    self.advance();
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue { source, key: Some(Box::new(key)), line });
                }
                if word_is(self.peek(1), "cookie") && word_is(self.peek(2), "value") {
                    self.advance();
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source: RequestSource::Cookie,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "flash") {
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source: RequestSource::Flash,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "header") && word_is(self.peek(2), "value") {
                    self.advance();
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source: RequestSource::Header,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "uploaded")
                    && (word_is(self.peek(2), "file") || word_is(self.peek(2), "name"))
                {
                    let source = if word_is(self.peek(2), "file") {
                        RequestSource::Uploaded
                    } else {
                        RequestSource::UploadedName
                    };
                    self.advance();
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "raw") && word_is(self.peek(2), "body") {
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::RawBody,
                        line,
                    });
                }
                if word_is(self.peek(1), "path") && word_is(self.peek(2), "pieces") {
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::PathPieces,
                        line,
                    });
                }
                if word_is(self.peek(1), "visitor")
                    && (word_is(self.peek(2), "address") || word_is(self.peek(2), "ip"))
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::Visitor,
                        line,
                    });
                }
                if word_is(self.peek(1), "error")
                    && (word_is(self.peek(2), "message") || word_is(self.peek(2), "line"))
                {
                    let which = if word_is(self.peek(2), "message") {
                        RequestInfo::ErrorMessage
                    } else {
                        RequestInfo::ErrorLine
                    };
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo { which, line });
                }
                if word_is(self.peek(1), "setting") {
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source: RequestSource::Setting,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "form")
                    && (word_is(self.peek(2), "is")
                        && (word_is(self.peek(3), "genuine")
                            || word_is(self.peek(3), "real")))
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::FormGenuine,
                        line,
                    });
                }
                if word_is(self.peek(1), "page")
                    && word_is(self.peek(2), "content")
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::PageContent,
                        line,
                    });
                }
                if word_is(self.peek(1), "session") && word_is(self.peek(2), "id") {
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo {
                        which: RequestInfo::SessionId,
                        line,
                    });
                }
                if word_is(self.peek(1), "session")
                    && !word_is(self.peek(2), "to")
                {
                    self.advance();
                    self.advance();
                    let key = self.parse_primary()?;
                    return Ok(Expr::RequestValue {
                        source: RequestSource::Session,
                        key: Some(Box::new(key)),
                        line,
                    });
                }
                if word_is(self.peek(1), "request")
                    && (word_is(self.peek(2), "path") || word_is(self.peek(2), "method"))
                {
                    let which = if word_is(self.peek(2), "path") {
                        RequestInfo::Path
                    } else {
                        RequestInfo::Method
                    };
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::RequestInfo { which, line });
                }
                if word_is(self.peek(1), "file") && word_is(self.peek(2), "exists") {
                    self.advance();
                    self.advance();
                    self.advance();
                    let path = self.parse_expression()?;
                    return Ok(Expr::FileExists { path: Box::new(path), line });
                }
                if word_is(self.peek(1), "file")
                    && word_is(self.peek(2), "to")
                    && (word_is(self.peek(3), "open") || word_is(self.peek(3), "save"))
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::AskDialog {
                        kind: AskKind::ForText,
                        prompt: None,
                        choices: None,
                        line,
                    });
                }
                if (word_is(self.peek(1), "folder") || word_is(self.peek(1), "color"))
                    && word_is(self.peek(2), "to")
                    && word_is(self.peek(3), "choose")
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    self.advance();
                    return Ok(Expr::AskDialog {
                        kind: AskKind::ForText,
                        prompt: None,
                        choices: None,
                        line,
                    });
                }
                self.advance();
                Ok(Expr::Ident("the".into()))
            }
            Tok::Keyword(k) if k == "text" => {
                if word_is(self.peek(1), "in")
                    && !matches!(&self.peek(2).tok, Tok::Keyword(c2) if crate::builtins::ansi_color(c2).is_some())
                {
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Ok(Expr::TextIn { control: cname, line });
                }
                self.advance();
                Ok(Expr::Ident("text".into()))
            }
            Tok::Keyword(k) if k == "value" => {
                if word_is(self.peek(1), "in") {
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Ok(Expr::ValueIn { control: cname, line });
                }
                self.advance();
                Ok(Expr::Ident("value".into()))
            }
            Tok::Keyword(k) if k == "first" || k == "last" => {
                if word_is(self.peek(1), "item") && word_is(self.peek(2), "in") {
                    let is_first = k == "first";
                    self.advance();
                    self.advance();
                    self.advance();
                    let target = self.parse_primary()?;
                    return Ok(if is_first {
                        Expr::ListFirst { target: Box::new(target), line }
                    } else {
                        Expr::ListLast { target: Box::new(target), line }
                    });
                }
                self.advance();
                if let Tok::Op(o) = &self.tok().tok {
                    if o == "(" {
                        let (args, kwargs) = self.parse_call_arguments()?;
                        return Ok(Expr::Call { name: k.clone(), args, kwargs, line });
                    }
                }
                Ok(Expr::Ident(k.clone()))
            }
            Tok::Keyword(k) if k == "number" => {
                if word_is(self.peek(1), "of") {
                    self.advance();
                    self.advance();
                    if word_is(self.tok(), "items") || word_is(self.tok(), "records") {
                        self.advance();
                    }
                    self.consume_kw(&["in"])?;
                    let target = self.parse_primary()?;
                    return Ok(Expr::ListCount { target: Box::new(target), line });
                }
                self.advance();
                Ok(Expr::Ident("number".into()))
            }
            Tok::Keyword(k) if k == "item" => {
                if word_is(self.peek(1), "count") && word_is(self.peek(2), "in") {
                    self.advance();
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Ok(Expr::ValueIn { control: cname, line });
                }
                self.advance();
                let idx = self.parse_expression()?;
                if self.match_kw(&["in"]) {
                    self.advance();
                    let var = self.expect_ident()?;
                    return Ok(Expr::ListAccess { list: var, index: Box::new(idx), line });
                }
                Ok(Expr::Ident("item".into()))
            }
            Tok::Keyword(k) if k == "selection" => {
                if word_is(self.peek(1), "in") {
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Ok(Expr::SelectionIn { control: cname, line });
                }
                self.advance();
                Ok(Expr::Ident("selection".into()))
            }
            Tok::Keyword(k) if k == "keys" || k == "values" => {
                if word_is(self.peek(1), "of") {
                    let is_keys = k == "keys";
                    self.advance();
                    self.advance();
                    let var = self.expect_ident()?;
                    return Ok(if is_keys {
                        Expr::DictKeys { var, line }
                    } else {
                        Expr::DictValues { var, line }
                    });
                }
                self.advance();
                if let Tok::Op(o) = &self.tok().tok {
                    if o == "(" {
                        let (args, kwargs) = self.parse_call_arguments()?;
                        return Ok(Expr::Call { name: k.clone(), args, kwargs, line });
                    }
                }
                Ok(Expr::Ident(k.clone()))
            }
            Tok::Keyword(k) if k == "current" => {
                if word_is(self.peek(1), "directory") {
                    self.advance();
                    self.advance();
                    if let Tok::Op(o) = &self.tok().tok {
                        if o == "(" {
                            self.advance();
                            self.expect_op(")")?;
                        }
                    }
                    return Ok(Expr::Call {
                        name: "currentDirectory".into(),
                        args: vec![],
                        kwargs: vec![],
                        line,
                    });
                }
                self.advance();
                Ok(Expr::Ident("current".into()))
            }
            Tok::Keyword(k) if k == "open" => {
                self.advance();
                self.consume_kw(&["the", "database"])?;
                let path = self.parse_expression()?;
                if self.match_kw(&["as"]) {
                    self.advance();
                    let _ = self.expect_ident()?;
                }
                Ok(Expr::OpenDatabase { path: Box::new(path), line })
            }
            Tok::Keyword(k) if k == "find" => {
                self.advance();
                self.consume_kw(&["all"])?;
                if word_is(self.tok(), "records") && word_is(self.peek(1), "in") {
                    self.advance();
                    self.advance();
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
                        where_ = Some((col, op, Box::new(val)));
                    }
                    return Ok(Expr::FindAll { table, db, where_, line });
                }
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
                    where_ = Some((col, op, Box::new(val)));
                }
                Ok(Expr::FindAll { table, db, where_, line })
            }
            Tok::Keyword(k) if k == "query" => {
                self.advance();
                let db = self.expect_ident()?;
                self.consume_kw(&["with"])?;
                let sql = self.parse_expression()?;
                let mut params = Expr::List(vec![]);
                if self.match_kw(&["parameters"]) {
                    self.advance();
                    params = self.parse_expression()?;
                }
                Ok(Expr::QueryDb { db, sql: Box::new(sql), params: Box::new(params), line })
            }
            Tok::Ident(name) => {
                let lower = name.to_lowercase();
                if lower == "item" {
                    if word_is(self.peek(1), "count") && word_is(self.peek(2), "in") {
                        self.advance();
                        self.advance();
                        self.advance();
                        let cname = self.expect_ident()?;
                        return Ok(Expr::ListCount {
                            target: Box::new(Expr::Ident(cname)),
                            line,
                        });
                    }
                    let save = self.pos;
                    let mut access = None;
                    {
                        self.advance();
                        let idx = self.parse_expression();
                        if let Ok(idx) = idx {
                            if self.match_kw(&["in"]) {
                                self.advance();
                                if let Ok(var) = self.expect_ident() {
                                    access = Some(Expr::ListAccess {
                                        list: var,
                                        index: Box::new(idx),
                                        line,
                                    });
                                }
                            }
                        }
                    }
                    match access {
                        Some(a) => return Ok(a),
                        None => self.pos = save,
                    }
                    self.pos = save;
                    self.advance();
                    return Ok(Expr::Ident("item".into()));
                }
                if lower == "selection" && word_is(self.peek(1), "in") {
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Ok(Expr::SelectionIn { control: cname, line });
                }
                if lower == "field" {
                    if let Tok::Int(_) = self.peek(1).tok {
                        self.advance();
                        let _fnum = self.parse_expression()?;
                        self.consume_kw(&["of"])?;
                        let cname = self.expect_ident()?;
                        return Err(self.err(
                            &format!("'{}' is not a statusbar; the console runtime has no GUI", cname),
                            "Statusbar fields need the desktop or web runtime",
                        ));
                    }
                }
                if matches!(lower.as_str(), "position" | "size" | "scroll" | "maximized" | "minimized")
                    && word_is(self.peek(1), "in")
                {
                    self.advance();
                    self.advance();
                    let cname = self.expect_ident()?;
                    return Err(self.err(
                        &format!("'{}' is not a widget or window; the console runtime has no GUI", cname),
                        "Widget reads need the desktop or web runtime",
                    ));
                }
                self.advance();
                if let Tok::Op(o) = &self.tok().tok {
                    if o == "(" {
                        let (args, kwargs) = self.parse_call_arguments()?;
                        return Ok(Expr::Call { name: name.clone(), args, kwargs, line });
                    }
                }
                Ok(Expr::Ident(name.clone()))
            }
            Tok::Keyword(k) => {
                if let Tok::Op(o) = &self.peek(1).tok {
                    if o == "(" {
                        let name = k.clone();
                        self.advance();
                        let (args, kwargs) = self.parse_call_arguments()?;
                        return Ok(Expr::Call { name, args, kwargs, line });
                    }
                }
                self.advance();
                Ok(Expr::Ident(k.clone()))
            }
            _ => Err(SeplParseError {
                msg: format!("Unexpected token in expression: {}", tok_text(&tok)),
                line,
                source: String::new(),
                correction: "Expected a literal, name or expression".into(),
            }),
        }
    }
}
