//! SEPL AST and recursive-descent parser.

use sepl_lexer::{tokenize, Tok, Token};
use std::fmt;

pub const ANSI_COLOR_NAMES: &[&str] = &[
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    "gray", "brightblack", "brightred", "brightgreen", "brightyellow",
    "brightblue", "brightmagenta", "brightcyan", "brightwhite",
];

#[derive(Debug, Clone)]
pub enum SeplError {
    Parse { message: String, line: usize, col: usize, correction: Option<String> },
}

impl fmt::Display for SeplError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeplError::Parse { message, line, col, correction } => {
                write!(f, "[E1000] Parse error: {} (line {}, col {})", message, line, col)?;
                if let Some(c) = correction {
                    write!(f, "\n  Expected: {}", c)?;
                }
                Ok(())
            }
        }
    }
}

pub type Result<T> = std::result::Result<T, SeplError>;

fn perr(line: usize, col: usize, message: impl Into<String>,
        correction: Option<&str>) -> SeplError {
    SeplError::Parse {
        message: message.into(),
        line,
        col,
        correction: correction.map(String::from),
    }
}

// ---------------------------------------------------------------- expressions

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64, usize),
    Str(String, usize),
    Bool(bool, usize),
    Nothing(usize),
    Ident(String, usize),
    List(Vec<Expr>, usize),
    Dict(Vec<(Expr, Expr)>, usize),
    Unary { op: String, operand: Box<Expr>, line: usize },
    BinOp { op: String, left: Box<Expr>, right: Box<Expr>, line: usize },
    Call { name: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, module: Option<String>, line: usize },
    MethodCall { obj: Box<Expr>, attr: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, line: usize },
    Attr { obj: Box<Expr>, attr: String, line: usize },
    ItemIn { index: Box<Expr>, list: String, line: usize },          // item N in L
    FirstItemIn { target: Box<Expr>, line: usize },                  // first item in <expr>
    LastItemIn { target: Box<Expr>, line: usize },                   // last item in <expr>
    KeysOf { target: Box<Expr>, line: usize },                       // keys of D
    ValuesOf { target: Box<Expr>, line: usize },                     // values of D
    FindAllExpr { table: String, db: String, cond: Option<Box<Expr>>, line: usize },          // find all [records in] T in DB [where C]
    OpenDbExpr { path: Box<Expr>, alias: Option<String>, line: usize },                     // open the database "p" [as A]
    FileRead { path: Box<Expr>, line: usize },                       // read the file "p"
    AskDialog { kind: String, prompt: Box<Expr>, choices: Option<Box<Expr>>, line: usize }, // ask <dialog kind> saying ...
    AskConsole { prompt: Box<Expr>, line: usize },                   // ask "prompt" (console)
    FileExists { path: Box<Expr>, line: usize },                     // the file P exists
    MenuLabelText(usize),                                            // the menu item text
    FolderDialog(usize),                                             // the folder to choose
    ColorDialog(usize),                                              // the color to choose
    CountIn { target: Box<Expr>, line: usize },                      // number of items in X / count(X)
    DictRead { key: Box<Expr>, dict: String, line: usize },          // "k" from D
    TextIn { control: String, line: usize },                         // text in C (GUI)
    ValueIn { control: String, line: usize },                        // value in C (GUI)
    SelectionIn { control: String, line: usize },                    // selection in C (GUI)
    CaretIn { control: String, part: String, line: usize },          // caret line|column in C (GUI)
    FileOpenDialog(usize),                                           // the file to open
    FileSaveDialog(usize),                                           // the file to save
    Convert { value: Box<Expr>, target: String, line: usize },       // convert X to number
}

// ---------------------------------------------------------------- statements

#[derive(Debug, Clone)]
pub struct TaskDef {
    pub name: String,
    pub params: Vec<(String, Option<Expr>)>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct ClassDef {
    pub name: String,
    pub parent: Option<String>,
    pub properties: Vec<String>,
    pub methods: Vec<TaskDef>,
    pub constructor: Option<TaskDef>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Say { value: Expr, color: Option<String>, color_expr: Option<Expr>, ending: Option<Expr>, line: usize },
    Cls(usize),
    Assign { target: Expr, value: Expr, line: usize },
    Constant { value: Expr, name: String, line: usize },
    If { branches: Vec<(Expr, Vec<Stmt>)>, otherwise: Option<Vec<Stmt>>, line: usize },
    RepeatTimes { count: Expr, body: Vec<Stmt>, line: usize },
    RepeatWhile { cond: Expr, body: Vec<Stmt>, line: usize },
    RepeatUntil { cond: Expr, body: Vec<Stmt>, line: usize },
    ForEach { var: String, coll: Expr, body: Vec<Stmt>, line: usize },
    Skip(usize),
    StopLoop(usize),
    TaskDef(TaskDef),
    ClassDef(ClassDef),
    CreateObject { cls: String, var: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, line: usize },
    Call { expr: Expr, line: usize },
    Try { body: Vec<Stmt>, handler_var: Option<String>, handler: Vec<Stmt>, line: usize },
    Raise { message: Expr, line: usize },
    UseModule { name: String, line: usize },
    Import { module: String, alias: Option<String>, line: usize },
    FromImport { module: String, names: Vec<(String, Option<String>)>, line: usize },
    FileWrite { value: Expr, path: Expr, append: bool, line: usize },
    ListAddS { value: Expr, list: String, line: usize },
    ListRemoveS { value: Expr, list: String, line: usize },
    ListSetItemS { index: Expr, list: String, value: Expr, line: usize },
    DictSetKeyS { key: Expr, dict: String, value: Expr, line: usize },
    DictAddEntryS { key: Expr, dict: String, value: Expr, line: usize },
    RemoveKeyS { key: Expr, dict: String, line: usize },
    SortS { name: String, reverse: bool, line: usize },
    ClearS { name: String, line: usize },
    CreateProgram { name: String, line: usize },
    // ---- database ----
    OpenDatabase { name: String, path: Expr, line: usize },
    CreateTable { table: String, db: String, columns: Vec<(String, String, bool)>, line: usize },
    AddColumn { table: String, db: String, name: String, ty: String, primary_key: bool, line: usize },
    InsertRow { table: String, db: String, fields: Vec<(String, Expr)>, line: usize },
    Query { db: String, sql: Expr, params: Option<Vec<Expr>>, line: usize },
    FindAll { table: String, db: String, cond: Option<Expr>, line: usize },
    UpdateRow { table: String, field: String, value: Expr, line: usize },
    UpdateRows { table: String, db: String, sets: Vec<(String, Expr, Option<Expr>)>, line: usize },
    DeleteRows { table: String, db: String, cond: Option<Expr>, line: usize },
    CloseDatabase { name: String, line: usize },
    // ---- GUI: creation ----
    CreateWindow { name: String, line: usize },
    CreateLayout { kind: String, name: String, parent: Option<String>, line: usize },
    AddControl { kind: String, name: Option<String>, target: String, text: Option<Expr>, align: Option<String>, line: usize },
    AddMenu { name: String, label: Option<Expr>, line: usize },
    AddMenuItem { menu: String, label: Expr, shortcut: Option<Expr>, body: Vec<Stmt>, line: usize },
    AddSubmenu { name: String, label: Option<Expr>, parent: String, line: usize },
    MenuSeparator { menu: String, line: usize },
    MsgBox { kind: String, message: Expr, line: usize },
    RemoveTab { tab: String, notebook: String, line: usize },
    ClearMenu { menu: String, line: usize },
    AddTool { toolbar: String, name: String, label: Option<Expr>, icon: Option<Expr>, shortcut: Option<Expr>, body: Vec<Stmt>, line: usize },
    CreateStatusbar { name: String, win: Option<String>, fields: usize, line: usize },
    // ---- GUI: properties ----
    SetWindowProp { window: String, prop: String, value: Expr, line: usize },
    SetControlProp { control: String, prop: String, value: Expr, line: usize },
    ShowWindow { name: String, line: usize },
    CloseWindow { name: String, line: usize },
    CenterWindow { name: String, line: usize },
    AutofitWindow { name: String, line: usize },
    CancelClose(usize),
    BindEvent { widget: String, event: String, body: Vec<Stmt>, line: usize },
    EditorEditOp { widget: String, op: String, line: usize },
    GoToLine { widget: String, line_no: Expr, line: usize },
    EditorSelectRange { widget: String, start: Expr, end: Expr, line: usize },
    RunEventLoop { name: Option<String>, line: usize },
}

// ---------------------------------------------------------------- parser

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

fn tok_ident(t: &Token) -> bool {
    matches!(t.tok, Tok::Ident(_))
}

fn tok_op(t: &Token, o: &str) -> bool {
    matches!(&t.tok, Tok::Op(x) if x == o)
}

pub fn parse(source: &str) -> Result<Vec<Stmt>> {
    let toks = tokenize(source).map_err(|e| SeplError::Parse {
        message: e.message,
        line: e.line,
        col: e.col,
        correction: e.correction,
    })?;
    let mut p = Parser { toks, pos: 0 };
    let mut body = Vec::new();
    while !p.at_eof() {
        body.push(p.parse_statement()?);
    }
    Ok(body)
}

impl Parser {
    fn peek(&self) -> &Token { &self.toks[self.pos] }
    fn peek2(&self) -> &Token {
        let i = (self.pos + 1).min(self.toks.len() - 1);
        &self.toks[i]
    }
    fn peek3(&self) -> &Token {
        let i = (self.pos + 2).min(self.toks.len() - 1);
        &self.toks[i]
    }
    fn advance(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }
    fn at_eof(&self) -> bool {
        matches!(self.peek().tok, Tok::Eof)
    }
    fn kw(&self, w: &str) -> bool {
        match &self.peek().tok {
            Tok::Keyword(k) => k == w,
            Tok::Ident(x) => x.eq_ignore_ascii_case(w),
            _ => false,
        }
    }
    fn op(&self, o: &str) -> bool {
        matches!(&self.peek().tok, Tok::Op(x) if x == o)
    }
    fn punct(&self, o: &str) -> bool {
        matches!(&self.peek().tok, Tok::Punct(x) if x == o)
    }
    fn ident(&self) -> bool {
        matches!(self.peek().tok, Tok::Ident(_))
    }
    fn eat_kw(&mut self, w: &str) -> bool {
        if self.kw(w) { self.advance(); true } else { false }
    }
    fn eat_op(&mut self, o: &str) -> bool {
        if self.op(o) { self.advance(); true } else { false }
    }
    fn eat_punct(&mut self, o: &str) -> bool {
        if self.punct(o) { self.advance(); true } else { false }
    }
    fn expect_kw(&mut self, w: &str) -> Result<Token> {
        if self.kw(w) { Ok(self.advance()) } else {
            Err(perr(self.peek().line, self.peek().col,
                format!("Expected '{}', found {:?}", w, self.peek().tok), Some(w)))
        }
    }
    fn expect_ident(&mut self) -> Result<Token> {
        if self.ident() { Ok(self.advance()) } else {
            Err(perr(self.peek().line, self.peek().col,
                format!("Expected a name, found {:?}", self.peek().tok),
                Some("Expected an identifier")))
        }
    }
    /// A name position may hold an IDENT or a KEYWORD (SEPL allows keywords
    /// as widget/field names).
    fn expect_name(&mut self) -> Result<Token> {
        match &self.peek().tok {
            Tok::Ident(_) | Tok::Keyword(_) => Ok(self.advance()),
            _ => Err(perr(self.peek().line, self.peek().col,
                format!("Expected a name, found {:?}", self.peek().tok),
                Some("Expected an identifier"))),
        }
    }
    #[allow(dead_code)]
    fn expect_string(&mut self) -> Result<Token> {
        match &self.peek().tok {
            Tok::Str(_) => Ok(self.advance()),
            _ => Err(perr(self.peek().line, self.peek().col,
                format!("Expected text in quotes, found {:?}", self.peek().tok),
                Some("Expected a quoted string"))),
        }
    }
    fn expect_num(&mut self) -> Result<Token> {
        match &self.peek().tok {
            Tok::Num(_) => Ok(self.advance()),
            _ => Err(perr(self.peek().line, self.peek().col,
                format!("Expected a number, found {:?}", self.peek().tok), None)),
        }
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>> {
        if !self.eat_op(":") {
            return Err(perr(self.peek().line, self.peek().col,
                "Expected ':' to start a block", Some(":")));
        }
        if !matches!(self.peek().tok, Tok::Indent) {
            return Err(perr(self.peek().line, self.peek().col,
                "Expected an indented block", Some("Indent the block by 4 spaces")));
        }
        self.advance();
        let mut body = Vec::new();
        while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
            body.push(self.parse_statement()?);
        }
        if matches!(self.peek().tok, Tok::Dedent) {
            self.advance();
        }
        Ok(body)
    }

    // ------------------------------------------------------------- statements

    pub fn parse_statement(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        match &self.peek().tok {
            Tok::Keyword(k) => match k.as_str() {
                "say" => self.parse_say(),
                "cls" => { self.advance(); Ok(Stmt::Cls(line)) }
                "if" => self.parse_if(),
                "repeat" => self.parse_repeat(),
                "for" => self.parse_for_each(),
                "skip" => {
                    self.expect_kw("skip")?;
                    self.expect_kw("this")?;
                    self.expect_kw("repetition")?;
                    Ok(Stmt::Skip(line))
                }
                "stop" => {
                    self.expect_kw("stop")?;
                    self.expect_kw("repeating")?;
                    Ok(Stmt::StopLoop(line))
                }
                "define" => self.parse_define(),
                "create" => self.parse_create(),
                "add" => self.parse_add(),
                "return" => {
                    self.advance();
                    if self.at_eof() || matches!(self.peek().tok, Tok::Dedent) {
                        return Ok(Stmt::Call { expr: Expr::Nothing(line), line });
                    }
                    let e = self.parse_expression()?;
                    Ok(Stmt::Call { expr: Expr::Call { name: "__sepl_return__".into(), args: vec![e], kwargs: vec![], module: None, line }, line })
                }
                "call" => {
                    self.advance();
                    let e = self.parse_expression()?;
                    Ok(Stmt::Call { expr: e, line })
                }
                "try" => self.parse_try(),
                "raise" => {
                    self.advance();
                    self.expect_kw("an")?;
                    self.expect_kw("error")?;
                    self.expect_kw("saying")?;
                    let msg = self.parse_expression()?;
                    Ok(Stmt::Raise { message: msg, line })
                }
                "use" => {
                    self.advance();
                    self.expect_kw("the")?;
                    let name = self.expect_name()?.tok.as_text();
                    self.expect_kw("module")?;
                    Ok(Stmt::UseModule { name, line })
                }
                "import" => {
                    self.advance();
                    let name = self.expect_name()?.tok.as_text();
                    let mut alias = None;
                    if self.eat_kw("as") {
                        alias = Some(self.expect_name()?.tok.as_text());
                    }
                    Ok(Stmt::Import { module: name, alias, line })
                }
                "from" => {
                    self.advance();
                    let module = self.expect_name()?.tok.as_text();
                    self.expect_kw("import")?;
                    let mut names = Vec::new();
                    if self.op("*") {
                        self.advance();
                        names.push(("*".into(), None));
                    } else {
                        loop {
                            let n = self.expect_name()?.tok.as_text();
                            let mut alias = None;
                            if self.eat_kw("as") {
                                alias = Some(self.expect_name()?.tok.as_text());
                            }
                            names.push((n, alias));
                            if !self.punct(",") { break; }
                            self.advance();
                        }
                    }
                    Ok(Stmt::FromImport { module, names, line })
                }
                "write" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.expect_kw("to")?;
                    self.expect_kw("the")?;
                    self.expect_kw("file")?;
                    let path = self.parse_expression()?;
                    Ok(Stmt::FileWrite { value, path, append: false, line })
                }
                "append" => {
                    self.advance();
                    let value = self.parse_expression()?;
                    self.expect_kw("to")?;
                    self.expect_kw("the")?;
                    self.expect_kw("file")?;
                    let path = self.parse_expression()?;
                    Ok(Stmt::FileWrite { value, path, append: true, line })
                }
                "open" => self.parse_open_database(),
                "remove" => {
                    self.advance();
                    // remove a tab called <name> from <notebook>
                    if self.kw("a") && self.peek2().tok.kw_is("tab") {
                        self.advance();
                        self.advance();
                        self.expect_kw("called")?;
                        let tab = self.expect_name()?.tok.as_text();
                        self.expect_kw("from")?;
                        let notebook = self.expect_name()?.tok.as_text();
                        return Ok(Stmt::RemoveTab { tab, notebook, line });
                    }
                    if self.eat_kw("key") {
                        // Consume STRING/NUMBER directly to avoid the
                        // STRING+from dict-read ambiguity (mirrors sepl.py).
                        let key = if matches!(self.peek().tok, Tok::Str(_) | Tok::Num(_)) {
                            let t = self.advance().tok;
                            match t {
                                Tok::Str(s) => Expr::Str(s, line),
                                Tok::Num(n) => Expr::Num(n, line),
                                _ => unreachable!(),
                            }
                        } else {
                            self.parse_expression()?
                        };
                        self.expect_kw("from")?;
                        let dict = self.expect_ident()?.tok.as_text();
                        return Ok(Stmt::RemoveKeyS { key, dict, line });
                    }
                    if matches!(self.peek().tok, Tok::Str(_) | Tok::Num(_)) {
                        let t = self.advance().tok;
                        let value = match t {
                            Tok::Str(s) => Expr::Str(s, line),
                            Tok::Num(n) => Expr::Num(n, line),
                            _ => unreachable!(),
                        };
                        self.expect_kw("from")?;
                        let list = self.expect_ident()?.tok.as_text();
                        return Ok(Stmt::ListRemoveS { value, list, line });
                    }
                    let value = self.parse_expression()?;
                    self.expect_kw("from")?;
                    let list = self.expect_ident()?.tok.as_text();
                    Ok(Stmt::ListRemoveS { value, list, line })
                }
                "sort" => {
                    self.advance();
                    let name = self.expect_ident()?.tok.as_text();
                    Ok(Stmt::SortS { name, reverse: false, line })
                }
                "reverse" => {
                    self.advance();
                    let name = self.expect_ident()?.tok.as_text();
                    Ok(Stmt::SortS { name, reverse: true, line })
                }
                "clear" => {
                    self.advance();
                    if self.kw("the") {
                        self.advance();
                        self.expect_kw("menu")?;
                        let menu = self.expect_name()?.tok.as_text();
                        return Ok(Stmt::ClearMenu { menu, line });
                    }
                    let name = self.expect_ident()?.tok.as_text();
                    Ok(Stmt::ClearS { name, line })
                }
                "set" => self.parse_set(),
                "query" => {
                    self.advance();
                    let db = self.expect_name()?.tok.as_text();
                    self.expect_kw("with")?;
                    let sql = self.parse_expression()?;
                    let mut params = None;
                    if self.eat_kw("parameters") {
                        params = Some(self.parse_primary_list()?);
                    }
                    Ok(Stmt::Query { db, sql, params, line })
                }
                "find" => {
                    self.advance();
                    if self.eat_kw("all") {
                        let records_form = self.eat_kw("records");
                        if records_form { self.expect_kw("in")?; }
                        let table = self.expect_name()?.tok.as_text();
                        self.expect_kw("in")?;
                        let db = self.expect_name()?.tok.as_text();
                        let cond = if self.eat_kw("where") {
                            Some(self.parse_expression()?)
                        } else { None };
                        Ok(Stmt::FindAll { table, db, cond, line })
                    } else {
                        let table = self.expect_name()?.tok.as_text();
                        self.expect_kw("in")?;
                        let db = self.expect_name()?.tok.as_text();
                        Ok(Stmt::FindAll { table, db, cond: None, line })
                    }
                }
                "update" => {
                    self.advance();
                    let all_records = if self.eat_kw("all") {
                        self.expect_kw("records")?;
                        self.expect_kw("in")?;
                        true
                    } else { false };
                    let table = self.expect_name()?.tok.as_text();
                    self.expect_kw("in")?;
                    let db = self.expect_name()?.tok.as_text();
                    let mut sets = Vec::new();
                    if self.op(":") {
                        self.advance();
                        if matches!(self.peek().tok, Tok::Indent) {
                            self.advance();
                            while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                                let _ = self.eat_kw("set");
                                let f = self.expect_ident()?.tok.as_text();
                                self.expect_op("=")?;
                                let v = self.parse_expression()?;
                                let cond = if self.eat_kw("where") {
                                    Some(self.parse_expression()?)
                                } else { None };
                                sets.push((f, v, cond));
                            }
                            if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
                        }
                    } else {
                        let _ = self.eat_kw("set");
                        let f = self.expect_ident()?.tok.as_text();
                        self.expect_op("=")?;
                        let v = self.parse_expression()?;
                        let cond = if self.eat_kw("where") {
                            Some(self.parse_expression()?)
                        } else { None };
                        sets.push((f, v, cond));
                    }
                    if !all_records && sets.iter().all(|(_, _, c)| c.is_none()) {
                        return Err(perr(line, 1,
                            "An update needs a 'where' condition — use 'update all records in <table> in <db>' to change every record",
                            None));
                    }
                    Ok(Stmt::UpdateRows { table, db, sets, line })
                }
                "delete" => {
                    self.advance();
                    let all_records = if self.eat_kw("all") {
                        self.expect_kw("records")?;
                        true
                    } else {
                        let _ = self.eat_kw("record");
                        self.expect_kw("records")?;
                        false
                    };
                    self.expect_kw("from")?;
                    let table = self.expect_name()?.tok.as_text();
                    self.expect_kw("in")?;
                    let db = self.expect_name()?.tok.as_text();
                    let cond = if self.eat_kw("where") {
                        Some(self.parse_expression()?)
                    } else { None };
                    if !all_records && cond.is_none() {
                        return Err(perr(line, 1,
                            "A delete needs a 'where' condition — use 'delete all records from <table> in <db>' to remove every record",
                            None));
                    }
                    Ok(Stmt::DeleteRows { table, db, cond, line })
                }
                "change" => {
                    self.advance();
                    self.expect_kw("the")?;
                    let table = self.advance().tok.as_text();
                    if self.punct(".") { self.advance(); }
                    let field = self.expect_ident()?.tok.as_text();
                    self.expect_kw("to")?;
                    let value = self.parse_expression()?;
                    Ok(Stmt::UpdateRow { table, field, value, line })
                }
                "bind" => {
                    self.advance();
                    let widget = self.expect_name()?.tok.as_text();
                    self.expect_kw("to")?;
                    let event = self.expect_name()?.tok.as_text();
                    let body = self.parse_block()?;
                    Ok(Stmt::BindEvent { widget, event, body, line })
                }
                "when" => {
                    self.advance();
                    let widget = self.expect_name()?.tok.as_text();
                    self.expect_kw("is")?;
                    let event = self.expect_name()?.tok.as_text();
                    let body = self.parse_block()?;
                    Ok(Stmt::BindEvent { widget, event, body, line })
                }
                "show" => {
                    self.advance();
                    if (self.kw("an") && self.peek2().tok.kw_is("info"))
                        || (self.kw("a") && self.peek2().tok.kw_is("warning"))
                        || (self.kw("an") && self.peek2().tok.kw_is("error")) {
                        let kind = if self.kw("warning") { "warning" } else if self.kw("error") { "error" } else { "info" };
                        self.advance();
                        self.advance();
                        self.expect_kw("saying")?;
                        let message = self.parse_expression()?;
                        return Ok(Stmt::MsgBox { kind: kind.into(), message, line });
                    }
                    let name = if self.eat_kw("the") {
                        // show the window X
                        self.expect_kw("window")?;
                        self.expect_name()?.tok.as_text()
                    } else {
                        self.expect_name()?.tok.as_text()
                    };
                    Ok(Stmt::ShowWindow { name, line })
                }
                "close" => {
                    self.advance();
                    if self.eat_kw("the") {
                        if self.kw("database") {
                            self.advance();
                            let name = self.expect_name()?.tok.as_text();
                            Ok(Stmt::CloseDatabase { name, line })
                        } else {
                            self.expect_kw("window")?;
                            let name = self.expect_name()?.tok.as_text();
                            Ok(Stmt::CloseWindow { name, line })
                        }
                    } else if self.kw("menu") {
                        self.advance();
                        let menu = self.expect_name()?.tok.as_text();
                        Ok(Stmt::ClearMenu { menu, line })
                    } else {
                        // close <name> — database alias or window, resolved at runtime
                        let name = self.expect_name()?.tok.as_text();
                        Ok(Stmt::CloseDatabase { name, line })
                    }
                }
                "cancel" => {
                    self.advance();
                    self.expect_kw("the")?;
                    self.expect_kw("close")?;
                    Ok(Stmt::CancelClose(line))
                }
                "undo" | "redo" | "cut" | "copy" | "paste" | "select" => {
                    let opword = self.advance().tok.as_text();
                    let op = if opword == "select" {
                        if self.kw("from") {
                            self.advance();
                            let start = self.parse_expression()?;
                            self.expect_kw("to")?;
                            let end = self.parse_expression()?;
                            self.expect_kw("in")?;
                            let widget = self.expect_name()?.tok.as_text();
                            return Ok(Stmt::EditorSelectRange { widget, start, end, line });
                        }
                        self.expect_kw("all")?;
                        "select all".to_string()
                    } else {
                        opword
                    };
                    self.expect_kw("in")?;
                    let widget = self.expect_name()?.tok.as_text();
                    Ok(Stmt::EditorEditOp { widget, op, line })
                }
                "center" => {
                    self.advance();
                    if self.kw("the") {
                        self.advance();
                        self.expect_kw("window")?;
                    }
                    let name = self.expect_name()?.tok.as_text();
                    Ok(Stmt::CenterWindow { name, line })
                }
                "go" => {
                    self.advance();
                    self.expect_kw("to")?;
                    self.expect_kw("line")?;
                    let line_no = self.parse_expression()?;
                    self.expect_kw("in")?;
                    let widget = self.expect_name()?.tok.as_text();
                    Ok(Stmt::GoToLine { widget, line_no, line })
                }
                "run" => {
                    self.advance();
                    self.expect_kw("the")?;
                    self.expect_kw("event")?;
                    self.expect_kw("loop")?;
                    Ok(Stmt::RunEventLoop { name: None, line })
                }
                "ask" => self.parse_console_ask(),
                _ => self.parse_assignment_or_call(),
            },
            Tok::Ident(x) => {
                // Ident-led statement forms (mirrors sepl.py): cancel the close,
                // autofit [the window] X, go to line N in C — then assignment/call.
                let low = x.to_ascii_lowercase();
                if low == "cancel" && self.peek2().tok.kw_is("the")
                    && self.peek3().tok.kw_is("close") {
                    self.advance(); self.advance(); self.advance();
                    return Ok(Stmt::CancelClose(line));
                }
                if low == "autofit" && !matches!(&self.peek2().tok, Tok::Op(x) if x == "=") {
                    self.advance();
                    if self.kw("the") {
                        self.advance();
                        self.expect_kw("window")?;
                    }
                    let name = self.expect_name()?.tok.as_text();
                    return Ok(Stmt::AutofitWindow { name, line });
                }
                if low == "go" && self.peek2().tok.kw_is("to") {
                    self.advance();
                    self.advance();
                    self.expect_kw("line")?;
                    let line_no = self.parse_expression()?;
                    self.expect_kw("in")?;
                    let widget = self.expect_name()?.tok.as_text();
                    return Ok(Stmt::GoToLine { widget, line_no, line });
                }
                self.parse_assignment_or_call()
            }
            Tok::Num(_) | Tok::Str(_) => self.parse_assignment_or_call(),
            Tok::Dedent | Tok::Eof => Err(perr(line, 1, "Unexpected end of block", None)),
            _ => Err(perr(self.peek().line, self.peek().col,
                format!("Unexpected {:?}", self.peek().tok),
                Some("Start the statement with a keyword or an assignment"))),
        }
    }

    fn parse_say(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        let value = self.parse_expression()?;
        let mut color = None;
        let mut color_expr = None;
        if self.eat_kw("in") {
            let lit = match &self.peek().tok {
                Tok::Keyword(k) => k.to_ascii_lowercase(),
                _ => String::new(),
            };
            if matches!(self.peek().tok, Tok::Keyword(_))
                && ANSI_COLOR_NAMES.contains(&lit.as_str())
            {
                color = Some(self.advance().tok.as_text());
            } else {
                color_expr = Some(self.parse_expression()?);
            }
        }
        let mut ending = None;
        if self.eat_kw("end") {
            self.expect_kw("with")?;
            ending = Some(self.parse_expression()?);
        }
        Ok(Stmt::Say { value, color, color_expr, ending, line })
    }

    fn parse_console_ask(&mut self) -> Result<Stmt> {
        // console forms: ask "prompt" / ask for a number called X / ask for text called X
        let line = self.peek().line;
        self.advance();
        if self.eat_kw("for") {
            if self.eat_kw("a") {
                self.expect_kw("number")?;
                self.expect_kw("called")?;
                let name = self.expect_ident()?.tok.as_text();
                return Ok(Stmt::Assign {
                    target: Expr::Ident(name.clone(), line),
                    value: Expr::Call { name: "__sepl_ask_number__".into(), args: vec![], kwargs: vec![], module: None, line },
                    line,
                });
            }
            self.expect_kw("text")?;
            self.expect_kw("called")?;
            let name = self.expect_ident()?.tok.as_text();
            return Ok(Stmt::Assign {
                target: Expr::Ident(name.clone(), line),
                value: Expr::Call { name: "__sepl_ask_text__".into(), args: vec![], kwargs: vec![], module: None, line },
                line,
            });
        }
        let prompt = if matches!(self.peek().tok, Tok::Str(_)) {
            Expr::Str(self.advance().tok.as_text(), line)
        } else {
            self.parse_expression()?
        };
        Ok(Stmt::Assign {
            target: Expr::Ident("answer".into(), line),
            value: Expr::Call { name: "__sepl_ask__".into(), args: vec![prompt], kwargs: vec![], module: None, line },
            line,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        let cond = self.parse_expression()?;
        let body = self.parse_block()?;
        let mut branches = vec![(cond, body)];
        let mut otherwise = None;
        while self.kw("otherwise") {
            self.advance();
            if self.kw("if") {
                self.advance();
                let c = self.parse_expression()?;
                let b = self.parse_block()?;
                branches.push((c, b));
            } else {
                otherwise = Some(self.parse_block()?);
                break;
            }
        }
        Ok(Stmt::If { branches, otherwise, line })
    }

    fn parse_repeat(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        if self.eat_kw("while") {
            let cond = self.parse_expression()?;
            let body = self.parse_block()?;
            return Ok(Stmt::RepeatWhile { cond, body, line });
        }
        if self.eat_kw("until") {
            let cond = self.parse_expression()?;
            let body = self.parse_block()?;
            return Ok(Stmt::RepeatUntil { cond, body, line });
        }
        let count = self.parse_expression()?;
        self.expect_kw("times")?;
        let body = self.parse_block()?;
        Ok(Stmt::RepeatTimes { count, body, line })
    }

    fn parse_for_each(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        self.expect_kw("each")?;
        let var = self.expect_ident()?.tok.as_text();
        self.expect_kw("in")?;
        let coll = self.parse_expression()?;
        let body = self.parse_block()?;
        Ok(Stmt::ForEach { var, coll, body, line })
    }

    fn parse_try(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        let body = self.parse_block()?;
        self.expect_kw("if")?;
        self.expect_kw("an")?;
        self.expect_kw("error")?;
        self.expect_kw("occurs")?;
        let mut handler_var = None;
        if self.eat_kw("as") {
            handler_var = Some(self.expect_ident()?.tok.as_text());
        }
        let handler = self.parse_block()?;
        Ok(Stmt::Try { body, handler_var, handler, line })
    }

    fn parse_define(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        // define <expr> as <name>  (constant)
        if !self.kw("a") && !self.kw("an") {
            let value = self.parse_expression()?;
            self.expect_kw("as")?;
            let name = self.expect_ident()?.tok.as_text();
            return Ok(Stmt::Constant { value, name, line });
        }
        self.advance(); // a / an
        if self.eat_kw("task") {
            self.expect_kw("called")?;
            let name = self.expect_name()?.tok.as_text();
            let mut params = Vec::new();
            let mut body = Vec::new();
            if self.eat_op(":") {
                if matches!(self.peek().tok, Tok::Indent) {
                    self.advance();
                    while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                        if self.kw("receive") {
                            let _rline = self.peek().line;
                            self.advance();
                            let pname = self.expect_name()?.tok.as_text();
                            let mut default = None;
                            if self.eat_kw("with") {
                                self.expect_kw("default")?;
                                self.expect_kw("value")?;
                                default = Some(self.parse_expression()?);
                            }
                            params.push((pname, default));
                        } else if self.kw("constructor") {
                            return Err(perr(self.peek().line, self.peek().col,
                                "A constructor belongs inside a class", None));
                        } else {
                            body.push(self.parse_statement()?);
                        }
                    }
                    if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
                }
            }
            return Ok(Stmt::TaskDef(TaskDef { name, params, body, line }));
        }
        if self.eat_kw("class") {
            self.expect_kw("called")?;
            let name = self.expect_name()?.tok.as_text();
            let mut parent = None;
            if self.eat_kw("extends") {
                parent = Some(self.expect_name()?.tok.as_text());
            }
            let mut properties = Vec::new();
            let mut methods = Vec::new();
            let mut constructor = None;
            self.expect_op(":")?;
            if matches!(self.peek().tok, Tok::Indent) {
                self.advance();
                while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                    if self.kw("give") {
                        self.advance();
                        self.expect_kw("it")?;
                        self.expect_kw("a")?;
                        self.expect_kw("property")?;
                        self.expect_kw("called")?;
                        properties.push(self.expect_ident()?.tok.as_text());
                        continue;
                    }
                    if self.kw("constructor") {
                        let cline = self.peek().line;
                        self.advance();
                        let mut params = Vec::new();
                        let mut body = Vec::new();
                        if self.eat_op(":") && matches!(self.peek().tok, Tok::Indent) {
                            self.advance();
                            while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                                if self.kw("receive") {
                                    self.advance();
                                    let pname = self.expect_name()?.tok.as_text();
                                    let mut default = None;
                                    if self.eat_kw("with") {
                                        self.expect_kw("default")?;
                                        self.expect_kw("value")?;
                                        default = Some(self.parse_expression()?);
                                    }
                                    params.push((pname, default));
                                } else {
                                    body.push(self.parse_statement()?);
                                }
                            }
                            if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
                        }
                        constructor = Some(TaskDef { name: "__constructor__".into(), params, body, line: cline });
                        continue;
                    }
                    if self.kw("define") {
                        if let Stmt::TaskDef(t) = self.parse_statement()? {
                            methods.push(t);
                        }
                        continue;
                    }
                    return Err(perr(self.peek().line, self.peek().col,
                        "Inside a class use 'give it a property called ...', 'constructor:' or 'define a task called ...'", None));
                }
                if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
            }
            return Ok(Stmt::ClassDef(ClassDef { name, parent, properties, methods, constructor, line }));
        }
        Err(perr(line, self.peek().col,
            "'define' expects 'a task called ...', 'a class called ...' or '<value> as <name>'",
            Some("define a task called ...")))
    }

    fn expect_op(&mut self, o: &str) -> Result<()> {
        if self.eat_op(o) { Ok(()) } else {
            Err(perr(self.peek().line, self.peek().col, format!("Expected '{}'", o), Some(o)))
        }
    }

    fn parse_set(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        // set item N in L to V
        if self.kw("item") {
            self.advance();
            let index = self.parse_expression()?;
            self.expect_kw("in")?;
            let list = self.expect_ident()?.tok.as_text();
            self.expect_kw("to")?;
            let value = self.parse_expression()?;
            return Ok(Stmt::ListSetItemS { index, list, value, line });
        }
        // set "key" in D to V   (STRING/NUMBER key, full expression allowed)
        if matches!(self.peek().tok, Tok::Str(_) | Tok::Num(_)) {
            let key = self.parse_expression()?;
            self.expect_kw("in")?;
            let dict = self.expect_ident()?.tok.as_text();
            self.expect_kw("to")?;
            let value = self.parse_expression()?;
            return Ok(Stmt::DictSetKeyS { key, dict, value, line });
        }
        // set its title to ... / set its size to A by B
        if self.eat_kw("its") {
            if self.eat_kw("title") {
                self.expect_kw("to")?;
                let value = self.parse_expression()?;
                return Ok(Stmt::SetWindowProp { window: "__current__".into(), prop: "title".into(), value, line });
            }
            if self.eat_kw("size") {
                self.expect_kw("to")?;
                let w = self.parse_expression()?;
                self.expect_kw("by")?;
                let h = self.parse_expression()?;
                let value = Expr::List(vec![w, h], line);
                return Ok(Stmt::SetWindowProp { window: "__current__".into(), prop: "size".into(), value, line });
            }
            if self.eat_kw("position") {
                self.expect_kw("to")?;
                let w = self.parse_expression()?;
                self.expect_kw("by")?;
                let h = self.parse_expression()?;
                let value = Expr::List(vec![w, h], line);
                return Ok(Stmt::SetWindowProp { window: "__current__".into(), prop: "position".into(), value, line });
            }
            if self.eat_kw("background") {
                self.expect_kw("to")?;
                let value = self.parse_expression()?;
                return Ok(Stmt::SetWindowProp { window: "__current__".into(), prop: "background".into(), value, line });
            }
            // any other property: set its <prop> to <value>
            let prop = self.expect_name()?.tok.as_text();
            self.expect_kw("to")?;
            let value = self.parse_expression()?;
            return Ok(Stmt::SetWindowProp { window: "__current__".into(), prop, value, line });
        }
        // set <name> <prop> to <expr> [in field N]
        let name = self.expect_name()?.tok.as_text();
        // set <name> "<label>" column width to <expr>
        if matches!(self.peek().tok, Tok::Str(_))
            && self.peek2().tok.kw_is("column")
        {
            let label = match self.peek().tok.clone() {
                Tok::Str(s) => s,
                _ => String::new(),
            };
            self.advance();
            self.expect_kw("column")?;
            self.expect_kw("width")?;
            self.expect_kw("to")?;
            let value = self.parse_expression()?;
            return Ok(Stmt::SetControlProp {
                control: name,
                prop: format!("columnwidth:{}", label),
                value,
                line,
            });
        }
        if self.eat_kw("grid") {
            self.expect_kw("lines")?;
            self.expect_kw("to")?;
            let tok = self.peek().tok.clone();
            let on = match &tok {
                Tok::Ident(v) | Tok::Keyword(v) => matches!(v.to_ascii_lowercase().as_str(),
                    "on" | "true"),
                _ => return Err(perr(line, 1,
                    "Expected on or off after 'grid lines to'",
                    Some("set priceList grid lines to on"))),
            };
            self.advance();
            return Ok(Stmt::SetControlProp {
                control: name,
                prop: "gridlines".into(),
                value: Expr::Bool(on, line),
                line,
            });
        }
        if self.eat_kw("position") {
            self.expect_kw("to")?;
            let w = self.parse_expression()?;
            self.expect_kw("by")?;
            let h = self.parse_expression()?;
            let value = Expr::List(vec![w, h], line);
            return Ok(Stmt::SetWindowProp { window: name, prop: "position".into(), value, line });
        }
        let prop = self.expect_name()?.tok.as_text();
        self.expect_kw("to")?;
        let value = self.parse_expression()?;
        if self.eat_kw("in") {
            self.expect_kw("field")?;
            let field = self.parse_expression()?;
            // statusbar field set: encode as special control prop
            return Ok(Stmt::SetControlProp {
                control: name,
                prop: format!("field:{}", prop),
                value: Expr::List(vec![value, field], line),
                line,
            });
        }
        // font: set x font to "Arial" size 14 bold italic
        if prop == "font" {
            // The value parsed above is the font name; optional size/bold/italic follow.
            let font_name = value;
            let mut size = Expr::Num(12.0, line);
            let mut bold = false;
            let mut italic = false;
            if self.eat_kw("size") {
                size = self.parse_expression()?;
            }
            if self.eat_kw("bold") { bold = true; }
            if self.eat_kw("italic") { italic = true; }
            let packed = Expr::List(vec![font_name, size,
                Expr::Bool(bold, line), Expr::Bool(italic, line)], line);
            return Ok(Stmt::SetControlProp { control: name, prop: "font".into(), value: packed, line });
        }
        Ok(Stmt::SetControlProp { control: name, prop, value, line })
    }

    fn parse_open_database(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance(); // open
        self.expect_kw("the")?;
        self.expect_kw("database")?;
        let path = self.parse_expression()?;
        let name = if self.eat_kw("as") {
            self.expect_name()?.tok.as_text()
        } else {
            match &path {
                Expr::Str(s, _) => s.split('/').last().unwrap_or(s)
                    .trim_end_matches(".db").to_string(),
                _ => String::new(),
            }
        };
        Ok(Stmt::OpenDatabase { name, path, line })
    }

    // ------------------------------------------------------------- create/add

    fn parse_create(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        if self.eat_kw("a") || self.eat_kw("an") {
            if self.eat_kw("program") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                return Ok(Stmt::CreateProgram { name, line });
            }
            if self.eat_kw("list") {
                self.expect_kw("called")?;
                let name = self.expect_ident()?.tok.as_text();
                return Ok(Stmt::Assign {
                    target: Expr::Ident(name.clone(), line),
                    value: Expr::List(vec![], line),
                    line,
                });
            }
            if self.eat_kw("dictionary") {
                self.expect_kw("called")?;
                let name = self.expect_ident()?.tok.as_text();
                return Ok(Stmt::Assign {
                    target: Expr::Ident(name.clone(), line),
                    value: Expr::Dict(vec![], line),
                    line,
                });
            }
            if self.eat_kw("window") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                return Ok(Stmt::CreateWindow { name, line });
            }
            if self.eat_kw("menu") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                let mut label = None;
                if self.eat_kw("saying") {
                    label = Some(self.parse_expression()?);
                }
                return Ok(Stmt::AddMenu { name, label, line });
            }
            if self.eat_kw("statusbar") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                let mut win = None;
                let mut fields: usize = 1;
                if self.eat_kw("with") {
                    let f = self.parse_expression()?;
                    self.expect_kw("fields")?;
                    fields = match f {
                        Expr::Num(n, _) => n as usize,
                        _ => 1,
                    };
                }
                if self.eat_kw("on") {
                    win = Some(self.expect_name()?.tok.as_text());
                    if self.eat_kw("with") {
                        let f = self.parse_expression()?;
                        self.expect_kw("fields")?;
                        fields = match f {
                            Expr::Num(n, _) => n as usize,
                            _ => 1,
                        };
                    }
                }
                return Ok(Stmt::CreateStatusbar { name, win, fields, line });
            }
            if self.eat_kw("toolbar") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                let mut window = String::new();
                if self.eat_kw("on") {
                    window = self.expect_name()?.tok.as_text();
                }
                return Ok(Stmt::Assign {
                    target: Expr::Ident(name.clone(), line),
                    value: Expr::Call { name: "__sepl_toolbar__".into(),
                        args: vec![Expr::Str(name, line), Expr::Str(window, line)],
                        kwargs: vec![], module: None, line },
                    line,
                });
            }
            if self.eat_kw("notebook") {
                self.expect_kw("called")?;
                let name = self.expect_name()?.tok.as_text();
                let parent = self.parse_layout_parent()?;
                return Ok(Stmt::CreateLayout { kind: "tab".into(), name, parent, line });
            }
            if self.eat_kw("table") {
                return self.parse_create_table(line);
            }
            for (kw1, kind) in [("vertical", "vertical"), ("horizontal", "horizontal"),
                                ("grid", "grid"), ("scrollable", "scrollable"), ("tab", "tab")] {
                if self.kw(kw1) && self.peek2().tok.kw_is("layout") && self.peek3().tok.kw_is("called") {
                    self.advance(); self.advance(); self.advance();
                    let name = self.expect_name()?.tok.as_text();
                    let parent = self.parse_layout_parent()?;
                    return Ok(Stmt::CreateLayout { kind: kind.into(), name, parent, line });
                }
            }
            // create a <ClassName> called <var>[(args)]  (object creation)
            if let Tok::Ident(cls) = self.peek().tok.clone() {
                if self.peek2().tok.kw_is("called") {
                    self.advance();
                    self.advance();
                    let var = self.expect_name()?.tok.as_text();
                    let mut args = Vec::new();
                    let mut kwargs = Vec::new();
                    if self.op("(") {
                        let (a, k) = self.parse_args()?;
                        args = a;
                        kwargs = k;
                    }
                    return Ok(Stmt::CreateObject { cls, var, args, kwargs, line });
                }
            }
            return Err(perr(line, self.peek().col,
                "'create' is used for windows and layouts (and 'a list/dictionary/program/table')",
                Some("create a window called ... / create a vertical layout called ...")));
        }
        Err(perr(line, self.peek().col, "Expected 'a' after 'create'", Some("create a window called ...")))
    }

    fn parse_layout_parent(&mut self) -> Result<Option<String>> {
        if self.eat_kw("in") {
            Ok(Some(self.expect_name()?.tok.as_text()))
        } else {
            Ok(None)
        }
    }

    fn parse_create_table(&mut self, line: usize) -> Result<Stmt> {
        self.expect_kw("called")?;
        let table = self.expect_name()?.tok.as_text();
        self.expect_kw("in")?;
        let db = self.expect_name()?.tok.as_text();
        let mut columns = Vec::new();
        self.expect_op(":")?;
        if matches!(self.peek().tok, Tok::Indent) {
            self.advance();
            while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                self.expect_kw("add")?;
                let _ = self.eat_kw("a") || self.eat_kw("an");
                let ty = if self.eat_kw("text") { "text".to_string() }
                    else if self.eat_kw("number") { "number".to_string() }
                    else if self.eat_kw("integer") { "integer".to_string() }
                    else if self.eat_kw("decimal") { "decimal".to_string() }
                    else if self.eat_kw("boolean") { "boolean".to_string() }
                    else if self.eat_kw("date") { "date".to_string() }
                    else { return Err(perr(self.peek().line, self.peek().col,
                        "Column type must be text, integer, decimal, boolean, date or number", None)); };
                self.expect_kw("column")?;
                self.expect_kw("called")?;
                let cname = self.expect_name()?.tok.as_text();
                let mut primary_key = false;
                if self.eat_kw("as") {
                    self.expect_kw("the")?;
                    self.expect_kw("primary")?;
                    self.expect_kw("key")?;
                    primary_key = true;
                }
                columns.push((cname, ty, primary_key));
            }
            if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
        }
        Ok(Stmt::CreateTable { table, db, columns, line })
    }

    fn parse_add(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        self.advance();
        // add key <k> with value <v> to <dict>  (checked before list-add,
        // mirroring sepl.py's ordering)
        if self.kw("key") {
            self.advance();
            let key = self.parse_expression()?;
            self.expect_kw("with")?;
            self.expect_kw("value")?;
            let value = self.parse_expression()?;
            self.expect_kw("to")?;
            let dict = self.expect_ident()?.tok.as_text();
            return Ok(Stmt::DictAddEntryS { key, dict, value, line });
        }
        // add a/an <type> column called <name> to <table> in <db> [as the primary key]
        if self.kw("a") || self.kw("an") {
            let save = self.pos;
            self.advance();
            let ty = if self.kw("text") { Some("text".to_string()) }
                else if self.kw("number") { Some("number".to_string()) }
                else if self.kw("integer") { Some("integer".to_string()) }
                else if self.kw("decimal") { Some("decimal".to_string()) }
                else if self.kw("boolean") { Some("boolean".to_string()) }
                else if self.kw("date") { Some("date".to_string()) }
                else { None };
            if let Some(ty) = ty {
                self.advance();
                if self.kw("column") && self.peek2().tok.kw_is("called") {
                    self.advance();
                    self.advance();
                    let cname = self.expect_name()?.tok.as_text();
                    let mut primary_key = false;
                    if self.eat_kw("as") {
                        self.expect_kw("the")?;
                        self.expect_kw("primary")?;
                        self.expect_kw("key")?;
                        primary_key = true;
                    }
                    self.expect_kw("to")?;
                    if self.eat_kw("the") {
                        self.expect_kw("table")?;
                    }
                    let table = self.expect_name()?.tok.as_text();
                    self.expect_kw("in")?;
                    let db = self.expect_name()?.tok.as_text();
                    return Ok(Stmt::AddColumn { table, db, name: cname, ty, primary_key, line });
                }
            }
            self.pos = save;
        }
        // add a new record to <table> in <db> with f = v, ...
        if self.kw("a") && self.peek2().tok.kw_is("new") {
            self.advance();
            self.advance();
            let mut record_form = false;
            if self.kw("record") {
                self.advance();
                self.expect_kw("to")?;
                record_form = true;
            }
            let table = self.expect_name()?.tok.as_text();
            if record_form {
                self.expect_kw("in")?;
            } else {
                self.expect_kw("to")?;
            }
            let db = self.expect_name()?.tok.as_text();
            let mut fields = Vec::new();
            if self.eat_kw("with") {
                loop {
                    let f = self.expect_name()?.tok.as_text();
                    self.expect_op("=")?;
                    let v = self.parse_expression()?;
                    fields.push((f, v));
                    if self.punct(",") { self.advance(); } else { break; }
                }
                return Ok(Stmt::InsertRow { table, db, fields, line });
            }
            if self.op(":") { self.advance(); }
            if matches!(self.peek().tok, Tok::Indent) {
                self.advance();
                while !matches!(self.peek().tok, Tok::Dedent | Tok::Eof) {
                    let _ = self.eat_kw("set");
                    let f = self.expect_name()?.tok.as_text();
                    if self.eat_kw("to") {
                        let v = self.parse_expression()?;
                        fields.push((f, v));
                    } else {
                        self.expect_op("=")?;
                        let v = self.parse_expression()?;
                        fields.push((f, v));
                    }
                }
                if matches!(self.peek().tok, Tok::Dedent) { self.advance(); }
            }
            return Ok(Stmt::InsertRow { table, db, fields, line });
        }
        // add a new <table> to <db> with f = v, ...
        if self.kw("a") && self.peek2().tok.kw_is("new") {
            self.advance();
            self.advance();
            let table = self.expect_name()?.tok.as_text();
            self.expect_kw("to")?;
            let db = self.expect_name()?.tok.as_text();
            let mut fields = Vec::new();
            if self.eat_kw("with") {
                loop {
                    let f = self.expect_name()?.tok.as_text();
                    self.expect_op("=")?;
                    let v = self.parse_expression()?;
                    fields.push((f, v));
                    if self.punct(",") { self.advance(); } else { break; }
                }
            }
            return Ok(Stmt::InsertRow { table, db, fields, line });
        }
        if !(self.kw("a") || self.kw("an")) {
            // add <value> to <list>
            let value = self.parse_expression()?;
            self.expect_kw("to")?;
            let list = self.expect_ident()?.tok.as_text();
            return Ok(Stmt::ListAddS { value, list, line });
        }
        // add value to L (list) — disambiguate: 'add <expr> to <ident>'
        // add "k" from D? no. Try: item/column/row/tab/branch/leaf/... checks below.
        if self.peek2().tok.kw_is("column") {
            self.advance(); self.advance();
            if self.eat_kw("saying") {
                let label = self.parse_expression()?;
                self.expect_kw("to")?;
                let target = self.expect_name()?.tok.as_text();
                if self.eat_kw("with") {
                    self.expect_kw("width")?;
                    let _width = self.parse_expression()?;
                }
                return Ok(Stmt::AddControl { kind: "listcolumn".into(), name: None, target, text: Some(label), align: None, line });
            }
        }
        if self.peek2().tok.kw_is("row") {
            self.advance(); self.advance();
            if self.eat_kw("with") {
                let values = self.parse_expression()?;
                self.expect_kw("to")?;
                let target = self.expect_name()?.tok.as_text();
                return Ok(Stmt::AddControl { kind: "listrow".into(), name: None, target, text: Some(values), align: None, line });
            }
        }
        if self.peek2().tok.kw_is("branch") {
            self.advance(); self.advance();
            let mut name = None;
            if self.eat_kw("called") {
                name = Some(self.expect_name()?.tok.as_text());
            }
            if self.eat_kw("saying") {
                let label = self.parse_expression()?;
                self.expect_kw("to")?;
                let target = self.expect_name()?.tok.as_text();
                return Ok(Stmt::AddControl { kind: "treebranch".into(), name, target, text: Some(label), align: None, line });
            }
        }
        if self.peek2().tok.kw_is("leaf") {
            self.advance(); self.advance();
            if self.eat_kw("saying") {
                let label = self.parse_expression()?;
                self.expect_kw("to")?;
                let target = self.expect_name()?.tok.as_text();
                return Ok(Stmt::AddControl { kind: "treeleaf".into(), name: None, target, text: Some(label), align: None, line });
            }
        }
        if self.peek2().tok.kw_is("separator") {
            self.advance(); self.advance();
            if self.eat_kw("to") {
                let target = self.expect_name()?.tok.as_text();
                return Ok(Stmt::AddControl { kind: "separator".into(), name: None, target, text: None, align: None, line });
            }
            if self.eat_kw("to") { unreachable!() }
        }
        if self.peek2().tok.kw_is("tab") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut text = None;
            if self.eat_kw("saying") {
                text = Some(self.parse_expression()?);
            }
            self.expect_kw("to")?;
            let target = self.expect_name()?.tok.as_text();
            return Ok(Stmt::AddControl { kind: "tab".into(), name: Some(name), target, text, align: None, line });
        }
        // add a menu separator to <menu>
        if self.peek2().tok.kw_is("menu") && self.peek3().tok.kw_is("separator") {
            self.advance(); self.advance(); self.advance();
            self.expect_kw("to")?;
            let menu = self.expect_name()?.tok.as_text();
            return Ok(Stmt::MenuSeparator { menu, line });
        }
        // menus and chrome
        if self.peek2().tok.kw_is("menu") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut label = None;
            if self.eat_kw("saying") {
                label = Some(self.parse_expression()?);
            }
            return Ok(Stmt::AddMenu { name, label, line });
        }
        if self.peek2().tok.kw_is("submenu") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut label = None;
            if self.eat_kw("saying") {
                label = Some(self.parse_expression()?);
            }
            self.expect_kw("to")?;
            let parent = self.expect_name()?.tok.as_text();
            return Ok(Stmt::AddSubmenu { name, label, parent, line });
        }
        if self.peek2().tok.kw_is("statusbar") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut win = None;
            let mut fields = 1usize;
            if self.eat_kw("with") {
                fields = self.expect_num()?.tok.as_num() as usize;
                self.expect_kw("fields")?;
            }
            if self.eat_kw("on") {
                win = Some(self.expect_ident()?.tok.as_text());
            }
            if self.eat_kw("with") {
                fields = self.expect_num()?.tok.as_num() as usize;
                self.expect_kw("fields")?;
            }
            return Ok(Stmt::CreateStatusbar { name, win, fields, line });
        }
        if self.peek2().tok.kw_is("toolbar") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut win = None;
            if self.eat_kw("on") {
                win = Some(self.expect_ident()?.tok.as_text());
            }
            return Ok(Stmt::Assign {
                target: Expr::Ident(name.clone(), line),
                value: Expr::Call { name: "__sepl_toolbar__".into(),
                    args: vec![Expr::Str(name, line), Expr::Str(win.unwrap_or_default(), line)],
                    kwargs: vec![], module: None, line },
                line,
            });
        }
        // add a menu item saying X [with shortcut S] to M:
        if self.peek2().tok.kw_is("menu") && self.peek3().tok.kw_is("item") {
            self.advance(); self.advance(); self.advance();
            if self.eat_kw("saying") {
                let label = self.parse_expression()?;
                let mut shortcut = None;
                if self.eat_kw("with") {
                    self.expect_kw("shortcut")?;
                    shortcut = Some(self.parse_expression()?);
                }
                self.expect_kw("to")?;
                let menu = self.expect_name()?.tok.as_text();
                let body = self.parse_block()?;
                return Ok(Stmt::AddMenuItem { menu, label, shortcut, body, line });
            }
        }
        // add a tool called X saying L [with icon I] [with shortcut S] to T:
        if self.peek2().tok.kw_is("tool") && self.peek3().tok.kw_is("called") {
            self.advance(); self.advance(); self.advance();
            let name = self.expect_name()?.tok.as_text();
            let mut label = None;
            if self.eat_kw("saying") {
                label = Some(self.parse_expression()?);
            }
            let mut icon = None;
            if self.eat_kw("with") {
                self.expect_kw("icon")?;
                icon = Some(self.parse_expression()?);
            }
            let mut shortcut = None;
            if self.eat_kw("with") {
                self.expect_kw("shortcut")?;
                shortcut = Some(self.parse_expression()?);
            }
            self.expect_kw("to")?;
            let toolbar = self.expect_name()?.tok.as_text();
            let body = self.parse_block()?;
            return Ok(Stmt::AddTool { toolbar, name, label, icon, shortcut, body, line });
        }
        // generic widget: add a <type> [called N] [saying T] to W [aligned A]
        self.advance(); // 'a'
        let mut kind = if self.ident() || self.peek().tok.is_keyword() {
            self.advance().tok.as_text()
        } else {
            return Err(perr(line, self.peek().col,
                "Expected a widget kind after 'add a'", None));
        };
        // two-word kinds: text box, text area, progress bar, code editor, markdown viewer/view, web view
        if kind == "text" && (self.kw("box") || self.kw("area")) {
                kind = if self.kw("box") { "textbox".into() } else { "textarea".into() };
                self.advance();
            } else if kind == "progress" && self.kw("bar") {
                kind = "progressbar".into();
                self.advance();
            } else if kind == "code" && self.kw("editor") {
                kind = "codeeditor".into();
                self.advance();
            } else if kind == "markdown" && (self.kw("viewer") || self.kw("view")) {
                kind = "markdownviewer".into();
                self.advance();
            } else if kind == "web" && self.kw("view") {
                kind = "webview".into();
                self.advance();
            } else if kind == "list" && self.kw("view") {
                kind = "listview".into();
                self.advance();
        } else if kind == "list" {
            kind = "list".into();
        }
        let mut name = None;
        if self.eat_kw("called") {
            name = Some(self.expect_name()?.tok.as_text());
        }
        let mut text = None;
        if self.eat_kw("saying") {
            text = Some(self.parse_expression()?);
        }
        self.expect_kw("to")?;
        let target = self.expect_name()?.tok.as_text();
        let mut align = None;
        if self.eat_kw("aligned") {
            align = Some(self.expect_name()?.tok.as_text());
        }
        Ok(Stmt::AddControl { kind, name, target, text, align, line })
    }

    // ------------------------------------------------------- assignment / call

    fn parse_assignment_or_call(&mut self) -> Result<Stmt> {
        let line = self.peek().line;
        // Try: name[.attr]* = expr  (property/dict writes handled in expr too)
        let save = self.pos;
        let name = match self.peek().tok.clone() {
            Tok::Ident(n) => Some(n),
            // SEPL allows some keyword-looking names (e.g. `answer`) on the
            // left of `=`, mirroring sepl.py's statement fallback.
            Tok::Keyword(k) => Some(k),
            _ => None,
        };
        if let Some(name) = name {
            self.advance();
            // dotted path: obj.attr
            let mut target = Expr::Ident(name.clone(), line);
            while self.punct(".") && tok_ident(self.peek2()) {
                self.advance();
                let attr = self.advance().tok.as_text();
                target = Expr::Attr { obj: Box::new(target), attr, line };
            }
            if self.op("=") && !self.op("==") {
                self.advance();
                let value = self.parse_expression()?;
                return Ok(Stmt::Assign { target, value, line });
            }
            // bare or dotted call statement: name(...) / obj.method(...)
            if self.op("(") {
                self.pos = save;
                let e = self.parse_expression()?;
                return Ok(Stmt::Call { expr: e, line });
            }
            self.pos = save;
        }
        // expression statement (item N in L, calls, etc. are not statements
        // in SEPL; the only valid forms are handled above)
        Err(perr(line, self.peek().col,
            format!("Unexpected {:?}", self.peek().tok),
            Some("Start the statement with a keyword or an assignment")))
    }

    // ------------------------------------------------------------- expressions

    pub fn parse_expression(&mut self) -> Result<Expr> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr> {
        let mut left = self.parse_and()?;
        while self.kw("or") {
            let line = self.advance().line;
            let right = self.parse_and()?;
            left = Expr::BinOp { op: "or".into(), left: Box::new(left), right: Box::new(right), line };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr> {
        let mut left = self.parse_not()?;
        while self.kw("and") {
            let line = self.advance().line;
            let right = self.parse_not()?;
            left = Expr::BinOp { op: "and".into(), left: Box::new(left), right: Box::new(right), line };
        }
        Ok(left)
    }

    fn parse_not(&mut self) -> Result<Expr> {
        if self.kw("not") {
            let line = self.advance().line;
            let operand = self.parse_not()?;
            return Ok(Expr::Unary { op: "not".into(), operand: Box::new(operand), line });
        }
        self.parse_comparison()
    }

    fn parse_comparison(&mut self) -> Result<Expr> {
        let mut left = self.parse_additive()?;
        loop {
            let line = self.peek().line;
            let op = match &self.peek().tok {
                Tok::Op(o) if ["==", "!=", ">", "<", ">=", "<="].contains(&o.as_str()) => o.clone(),
                Tok::Keyword(k) if k == "contains" => "contains".to_string(),
                _ if self.kw("has") && self.peek2().tok.kw_is("key") => {
                    self.advance();
                    self.advance();
                    let right = self.parse_additive()?;
                    left = Expr::BinOp { op: "hasKey".into(), left: Box::new(left), right: Box::new(right), line };
                    continue;
                }
                _ => break,
            };
            self.advance();
            let right = self.parse_additive()?;
            left = Expr::BinOp { op, left: Box::new(left), right: Box::new(right), line };
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> Result<Expr> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let line = self.peek().line;
            let op = match &self.peek().tok {
                Tok::Op(o) if ["+", "-"].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplicative()?;
            left = Expr::BinOp { op, left: Box::new(left), right: Box::new(right), line };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> Result<Expr> {
        let mut left = self.parse_power()?;
        loop {
            let line = self.peek().line;
            let op = match &self.peek().tok {
                Tok::Op(o) if ["*", "/", "%"].contains(&o.as_str()) => o.clone(),
                _ => break,
            };
            self.advance();
            let right = self.parse_power()?;
            left = Expr::BinOp { op, left: Box::new(left), right: Box::new(right), line };
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<Expr> {
        let left = self.parse_unary()?;
        if self.op("^") {
            let line = self.advance().line;
            let right = self.parse_power()?;
            return Ok(Expr::BinOp { op: "^".into(), left: Box::new(left), right: Box::new(right), line });
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr> {
        if self.op("-") {
            let line = self.advance().line;
            let operand = self.parse_unary()?;
            return Ok(Expr::Unary { op: "-".into(), operand: Box::new(operand), line });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr> {
        let mut e = self.parse_primary()?;
        loop {
            let line = self.peek().line;
            if self.punct(".") && (tok_ident(self.peek2()) || self.peek2().tok.is_keyword()) {
                self.advance();
                let attr = self.advance().tok.as_text();
                if self.op("(") {
                    let (args, kwargs) = self.parse_args()?;
                    e = Expr::MethodCall { obj: Box::new(e), attr, args, kwargs, line };
                } else {
                    e = Expr::Attr { obj: Box::new(e), attr, line };
                }
                continue;
            }
            break;
        }
        Ok(e)
    }

    fn parse_args(&mut self) -> Result<(Vec<Expr>, Vec<(String, Expr)>)> {
        self.expect_op("(")?;
        let mut args = Vec::new();
        let mut kwargs = Vec::new();
        if self.op(")") {
            self.advance();
            return Ok((args, kwargs));
        }
        loop {
            let line = self.peek().line;
            if let Tok::Ident(name) = self.peek().tok.clone() {
                if tok_op(self.peek2(), "=") && !tok_op(self.peek2(), "==") {
                    self.advance(); self.advance();
                    let v = self.parse_expression()?;
                    kwargs.push((name, v));
                    if self.punct(",") { self.advance(); continue; }
                    if self.op(")") { self.advance(); break; }
                    return Err(perr(line, self.peek().col, "Expected ',' or ')'", None));
                }
            }
            let v = self.parse_expression()?;
            args.push(v);
            if self.punct(",") { self.advance(); continue; }
            if self.op(")") { self.advance(); break; }
            return Err(perr(line, self.peek().col, "Expected ',' or ')'", None));
        }
        Ok((args, kwargs))
    }

    fn parse_primary_list(&mut self) -> Result<Vec<Expr>> {
        // a [...] literal
        let line = self.peek().line;
        if self.punct("[") {
            self.advance();
            let mut items = Vec::new();
            while !self.punct("]") {
                items.push(self.parse_expression()?);
                if self.punct(",") { self.advance(); } else { break; }
            }
            self.expect_punct("]")?;
            return Ok(items);
        }
        Err(perr(line, self.peek().col, "Expected a list", Some("[...]")))
    }

    fn expect_punct(&mut self, p: &str) -> Result<()> {
        if self.eat_punct(p) { Ok(()) } else {
            Err(perr(self.peek().line, self.peek().col, format!("Expected '{}'", p), Some(p)))
        }
    }

    fn parse_primary(&mut self) -> Result<Expr> {
        let line = self.peek().line;
        // Contextual words that are lexed as identifiers but read like
        // keywords (mirrors sepl.py's handling of `item`, `selection`, `caret`).
        if let Tok::Ident(x) = self.peek().tok.clone() {
            let low = x.to_ascii_lowercase();
            if low == "item" {
                let save = self.pos;
                self.advance();
                match self.parse_expression() {
                    Ok(idx) if self.kw("in") => {
                        self.advance();
                        let list = self.expect_name()?.tok.as_text();
                        return Ok(Expr::ItemIn { index: Box::new(idx), list, line });
                    }
                    _ => { self.pos = save; }
                }
            } else if low == "selection" && self.peek2().tok.kw_is("in") {
                self.advance();
                self.advance();
                let control = self.expect_name()?.tok.as_text();
                return Ok(Expr::SelectionIn { control, line });
            } else if low == "caret" {
                let p2 = self.peek2().tok.as_text().to_ascii_lowercase();
                if p2 == "line" || p2 == "column" || p2 == "col" {
                    self.advance();
                    let raw = self.advance().tok.as_text().to_ascii_lowercase();
                    let part = if raw == "column" || raw == "col" { "column" } else { "line" };
                    self.eat_kw("in");
                    let control = self.expect_name()?.tok.as_text();
                    return Ok(Expr::CaretIn { control, part: part.to_string(), line });
                }
            }
        }
        match &self.peek().tok {
            Tok::Num(_) => { let n = self.advance().tok; Ok(Expr::Num(n.as_num(), line)) }
            Tok::Str(_) => {
                if self.peek2().tok.kw_is("from") {
                    let key = self.advance().tok.as_text();
                    self.advance();
                    let dict = self.expect_ident()?.tok.as_text();
                    Ok(Expr::DictRead { key: Box::new(Expr::Str(key, line)), dict, line })
                } else {
                    let t = self.advance().tok;
                    Ok(Expr::Str(t.as_text(), line))
                }
            }
            Tok::Keyword(k) => match k.as_str() {
                "true" => { self.advance(); Ok(Expr::Bool(true, line)) }
                "false" => { self.advance(); Ok(Expr::Bool(false, line)) }
                "nothing" => { self.advance(); Ok(Expr::Nothing(line)) }
                "ask" => {
                    self.advance();
                    let kind;
                    let mut choices: Option<Box<Expr>> = None;
                    let prompt_expr;
                    let two = |p: &Self, a: &str, b: &str| p.kw(a) && p.peek2().tok.kw_is(b);
                    if two(self, "a", "question") {
                        self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "question".into();
                    } else if two(self, "ok", "cancel") {
                        self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "okcancel".into();
                    } else if two(self, "yes", "no") {
                        self.advance(); self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "yesnocancel".into();
                    } else if two(self, "retry", "cancel") {
                        self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "retrycancel".into();
                    } else if self.kw("warning") || self.kw("error") || self.kw("information") {
                        kind = self.peek().tok.as_text().to_ascii_lowercase();
                        self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                    } else if self.kw("for") && self.peek2().tok.kw_is("password") {
                        self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "password".into();
                    } else if self.kw("for") && self.peek2().tok.kw_is("long") {
                        self.advance(); self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "longtext".into();
                    } else if two(self, "from", "choices") {
                        self.advance(); self.advance();
                        choices = Some(Box::new(self.parse_expression()?));
                        let mut prompt = Expr::Str("Choose one:".into(), line);
                        if self.eat_kw("saying") {
                            prompt = self.parse_expression()?;
                        }
                        prompt_expr = Some(prompt);
                        kind = "choice".into();
                    } else if two(self, "for", "text") {
                        self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "input:text".into();
                    } else if self.kw("for") && self.peek2().tok.kw_is("a")
                        && self.peek3().tok.kw_is("number") {
                        self.advance(); self.advance(); self.advance();
                        self.expect_kw("saying")?;
                        prompt_expr = Some(self.parse_expression()?);
                        kind = "input:number".into();
                    } else {
                        let prompt = self.parse_expression()?;
                        return Ok(Expr::AskConsole { prompt: Box::new(prompt), line });
                    }
                    Ok(Expr::AskDialog { kind, prompt: Box::new(prompt_expr.unwrap()), choices, line })
                }
                "read" => {
                    self.advance();
                    self.expect_kw("the")?;
                    self.expect_kw("file")?;
                    let path = self.parse_expression()?;
                    Ok(Expr::FileRead { path: Box::new(path), line })
                }
                "convert" => {
                    self.advance();
                    let value = self.parse_postfix_value()?;
                    self.expect_kw("to")?;
                    let target = self.expect_name()?.tok.as_text();
                    Ok(Expr::Convert { value: Box::new(value), target, line })
                }
                "item" => {
                    self.advance();
                    let index = self.parse_expression()?;
                    self.expect_kw("in")?;
                    let list = self.expect_ident()?.tok.as_text();
                    Ok(Expr::ItemIn { index: Box::new(index), list, line })
                }
                "first" => {
                    if self.peek2().tok.kw_is("item") {
                        self.advance(); self.advance();
                        self.expect_kw("in")?;
                        let target = self.parse_postfix_value()?;
                        Ok(Expr::FirstItemIn { target: Box::new(target), line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "last" => {
                    if self.peek2().tok.kw_is("item") {
                        self.advance(); self.advance();
                        self.expect_kw("in")?;
                        let target = self.parse_postfix_value()?;
                        Ok(Expr::LastItemIn { target: Box::new(target), line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "keys" => {
                    if self.peek2().tok.kw_is("of") {
                        self.advance(); self.advance();
                        let target = self.parse_postfix_value()?;
                        Ok(Expr::KeysOf { target: Box::new(target), line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "values" => {
                    if self.peek2().tok.kw_is("of") {
                        self.advance(); self.advance();
                        let target = self.parse_postfix_value()?;
                        Ok(Expr::ValuesOf { target: Box::new(target), line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "open" => {
                    self.advance();
                    self.expect_kw("the")?;
                    self.expect_kw("database")?;
                    let path = self.parse_expression()?;
                    let alias = if self.eat_kw("as") {
                        Some(self.expect_name()?.tok.as_text())
                    } else { None };
                    Ok(Expr::OpenDbExpr { path: Box::new(path), alias, line })
                }
                "find" => {
                    self.advance();
                    self.expect_kw("all")?;
                    let records_form = self.eat_kw("records");
                    if records_form { self.expect_kw("in")?; }
                    let table = self.expect_name()?.tok.as_text();
                    self.expect_kw("in")?;
                    let db = self.expect_name()?.tok.as_text();
                    let cond = if self.eat_kw("where") {
                        Some(Box::new(self.parse_expression()?))
                    } else { None };
                    Ok(Expr::FindAllExpr { table, db, cond, line })
                }
                "number" => {
                    self.advance();
                    self.expect_kw("of")?;
                    let _ = self.eat_kw("items") || self.eat_kw("records")
                        || self.eat_kw("rows");
                    self.expect_kw("in")?;
                    let target = self.parse_postfix_value()?;
                    Ok(Expr::CountIn { target: Box::new(target), line })
                }
                "text" => {
                    if self.peek2().tok.kw_is("in") {
                        self.advance();
                        self.advance();
                        let control = self.expect_name()?.tok.as_text();
                        Ok(Expr::TextIn { control, line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "value" => {
                    if self.peek2().tok.kw_is("in") {
                        self.advance();
                        self.advance();
                        let control = self.expect_name()?.tok.as_text();
                        Ok(Expr::ValueIn { control, line })
                    } else {
                        self.parse_ident_call()
                    }
                }
                "selection" => {
                    self.advance();
                    self.expect_kw("in")?;
                    let control = self.expect_name()?.tok.as_text();
                    Ok(Expr::SelectionIn { control, line })
                }
                "caret" => {
                    self.advance();
                    let part = self.expect_name()?.tok.as_text();
                    self.expect_kw("in")?;
                    let control = self.expect_name()?.tok.as_text();
                    Ok(Expr::CaretIn { control, part, line })
                }
                "the" => {
                    self.advance();
                    // the menu item text
                    if self.kw("menu") && self.peek2().tok.kw_is("item")
                        && self.peek3().tok.kw_is("text") {
                        self.advance(); self.advance(); self.advance();
                        return Ok(Expr::MenuLabelText(line));
                    }
                    let n1 = self.peek().tok.as_text().to_ascii_lowercase();
                    let n2 = self.peek2().tok.as_text().to_ascii_lowercase();
                    // the file to open / the file to save / the folder to choose / the color to choose
                    if (n1 == "file" || n1 == "folder" || n1 == "color") && n2 == "to" {
                        self.advance();
                        self.advance();
                        let n3 = self.peek().tok.as_text().to_ascii_lowercase();
                        self.advance();
                        return match (n1.as_str(), n3.as_str()) {
                            ("file", "open") => Ok(Expr::FileOpenDialog(line)),
                            ("file", _) => Ok(Expr::FileSaveDialog(line)),
                            ("folder", _) => Ok(Expr::FolderDialog(line)),
                            _ => Ok(Expr::ColorDialog(line)),
                        };
                    }
                    if n1 == "file" {
                        self.advance();
                        let path = self.parse_expression()?;
                        if self.eat_kw("exists") {
                            return Ok(Expr::FileExists { path: Box::new(path), line });
                        }
                        return Err(perr(self.peek().line, self.peek().col,
                            "Expected 'exists' or 'to open' / 'to save' after 'the file'",
                            Some("the file <path> exists / the file to open / the file to save")));
                    }
                    Err(perr(self.peek().line, self.peek().col,
                        "Unknown 'the ...' expression",
                        Some("the file <path> exists / the file to open / the menu item text")))
                }
                "count" => {
                    // count(...) is also callable; let the call path handle it
                    self.parse_ident_call()
                }
                _ => self.parse_ident_call(),
            },
            Tok::Ident(_) => self.parse_ident_call(),
            Tok::Op(o) if o == "(" => {
                self.advance();
                let e = self.parse_expression()?;
                self.expect_op(")")?;
                Ok(e)
            }
            Tok::Punct(p) if p == "[" => {
                self.advance();
                let mut items = Vec::new();
                while !self.punct("]") {
                    items.push(self.parse_expression()?);
                    if self.punct(",") { self.advance(); } else { break; }
                }
                self.expect_punct("]")?;
                Ok(Expr::List(items, line))
            }
            Tok::Punct(p) if p == "{" => {
                self.advance();
                let mut items = Vec::new();
                while !self.punct("}") {
                    let k = self.parse_expression()?;
                    self.expect_op(":")?;
                    let v = self.parse_expression()?;
                    items.push((k, v));
                    if self.punct(",") { self.advance(); } else { break; }
                }
                self.expect_punct("}")?;
                Ok(Expr::Dict(items, line))
            }
            Tok::Punct(p) if p == "\"" => {
                let s = self.advance().tok.as_text();
                Ok(Expr::Str(s, line))
            }
            _ => Err(perr(line, self.peek().col,
                format!("Unexpected {:?} in an expression", self.peek().tok), None)),
        }
    }

    fn parse_postfix_value(&mut self) -> Result<Expr> {
        self.parse_postfix()
    }

    fn parse_ident_call(&mut self) -> Result<Expr> {
        let line = self.peek().line;
        let first = self.expect_name()?.tok.as_text();
        // "key" from D  (dict read)
        if let Tok::Str(_) = self.peek().tok {
            if self.peek2().tok.kw_is("from") {
                let key = self.advance().tok.as_text();
                self.advance(); // from
                let dict = self.expect_ident()?.tok.as_text();
                return Ok(Expr::DictRead { key: Box::new(Expr::Str(key, line)), dict, line });
            }
        }
        if self.op("(") {
            let (args, kwargs) = self.parse_args()?;
            return Ok(Expr::Call { name: first, args, kwargs, module: None, line });
        }
        if self.kw("from") {
            // identifier "k" from D
            self.advance();
            if let Tok::Str(key) = self.peek().tok.clone() {
                self.advance();
                self.expect_kw("from")?;
                let dict = self.expect_ident()?.tok.as_text();
                return Ok(Expr::DictRead { key: Box::new(Expr::Str(key, line)), dict, line });
            }
        }
        Ok(Expr::Ident(first, line))
    }
}

