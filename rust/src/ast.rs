//! AST for the SEPL console runtime.

// line fields are kept on every node for error reporting; not all are read yet
#![allow(dead_code)]

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct TaskDef {
    pub name: String,
    pub params: Vec<Param>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct ClassDef {
    pub name: String,
    pub parent: Option<String>,
    pub properties: Vec<String>,
    pub constructor: Option<(Vec<Param>, Vec<Stmt>)>,
    pub methods: Vec<TaskDef>,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i128),
    Float(f64),
    Str(String),
    Bool(bool),
    Nothing,
    List(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    Ident(String),
    BinOp(String, Box<Expr>, Box<Expr>, usize),
    UnaryOp(String, Box<Expr>, usize),
    Call { name: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, line: usize },
    MethodCall { obj: Box<Expr>, name: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, line: usize },
    Attr { obj: Box<Expr>, name: String, line: usize },
    Index { obj: Box<Expr>, index: Box<Expr>, line: usize },
    Convert { value: Box<Expr>, target: String, line: usize },
    FileRead { path: Box<Expr>, line: usize },
    FileExists { path: Box<Expr>, line: usize },
    DictGet { key: Box<Expr>, dict: String, line: usize },
    DictContains { key: Box<Expr>, dict: String, line: usize },
    DictHasKey { key: Box<Expr>, dict: String, line: usize },
    ListAccess { list: String, index: Box<Expr>, line: usize },
    ListFirst { target: Box<Expr>, line: usize },
    ListLast { target: Box<Expr>, line: usize },
    ListCount { target: Box<Expr>, line: usize },
    DictKeys { var: String, line: usize },
    DictValues { var: String, line: usize },
    TextIn { control: String, line: usize },
    ValueIn { control: String, line: usize },
    SelectionIn { control: String, line: usize },
    OpenDatabase { path: Box<Expr>, line: usize },
    FindAll { table: String, db: String, where_: Option<(String, String, Box<Expr>)>, line: usize },
    QueryDb { db: String, sql: Box<Expr>, params: Box<Expr>, line: usize },
    AskDialog { kind: AskKind, prompt: Option<Box<Expr>>, choices: Option<Vec<Expr>>, line: usize },
    RequestValue { source: RequestSource, key: Option<Box<Expr>>, line: usize },
    RequestInfo { which: RequestInfo, line: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub enum RequestSource {
    Query,
    Posted,
    Session,
    Cookie,
    Flash,
    Header,
    Setting,
    Uploaded,
    UploadedName,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RequestInfo {
    Path,
    Method,
    SessionId,
    PathPieces,
    RawBody,
    Visitor,
    ErrorMessage,
    ErrorLine,
    PageContent,
    FormGenuine,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AskKind {
    Question,
    OkCancel,
    YesNoCancel,
    RetryCancel,
    ForText,
    ForNumber,
    ForPassword,
    ForLongText,
    FromChoices,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Program(String, usize),
    Assign { name: String, value: Expr, line: usize },
    AttrAssign { obj: String, prop: String, value: Expr, line: usize },
    Say { value: Expr, color: Option<String>, color_expr: Option<Expr>, ending: Option<Expr>, line: usize },
    Cls(usize),
    If { branches: Vec<(Expr, Vec<Stmt>)>, otherwise: Option<Vec<Stmt>>, line: usize },
    RepeatTimes { count: Expr, body: Vec<Stmt>, line: usize },
    RepeatWhile { cond: Expr, body: Vec<Stmt>, line: usize },
    RepeatUntil { cond: Expr, body: Vec<Stmt>, line: usize },
    ForEach { var: String, coll: Expr, body: Vec<Stmt>, line: usize },
    Skip(usize),
    StopLoop(usize),
    Task(TaskDef),
    Class(ClassDef),
    Return { value: Option<Expr>, line: usize },
    CallExprStmt { expr: Expr, line: usize },
    ListCreate { name: String, line: usize },
    DictCreate { name: String, line: usize },
    ListAdd { value: Expr, target: String, line: usize },
    ListInsert { value: Expr, target: String, pos: Option<Expr>, line: usize },
    ListSetItem { list: String, index: Expr, value: Expr, line: usize },
    ListRemove { value: Option<Expr>, index: Option<Expr>, target: String, line: usize },
    ListClear { target: String, line: usize },
    ListSort { target: String, by_column: Option<Expr>, line: usize },
    ListReverse { target: String, line: usize },
    DictSet { key: Expr, dict: String, value: Expr, line: usize },
    DictAddEntry { key: Expr, value: Expr, dict: String, line: usize },
    DictRemove { key: Expr, dict: String, line: usize },
    FileWrite { value: Expr, path: Expr, append: bool, line: usize },
    UseModule { name: String, line: usize },
    ImportModule { name: String, alias: Option<String>, line: usize },
    FromImport { module: String, names: Vec<(String, Option<String>)>, star: bool, line: usize },
    Try { body: Vec<Stmt>, handler_var: Option<String>, handler: Vec<Stmt>, line: usize },
    Raise { message: Expr, line: usize },
    ObjectCreate { class: String, name: String, args: Vec<Expr>, kwargs: Vec<(String, Expr)>, line: usize },
    CreateTable { table: String, db: String, columns: Vec<(String, String, bool)>, line: usize },
    InsertRecord { table: String, db: String, fields: Vec<(String, Expr)>, line: usize },
    DeleteRecords { table: String, db: String, where_: Option<(String, String, Expr)>, line: usize },
    UpdateRecords { table: String, db: String, sets: Vec<(String, Expr)>, where_: Option<(String, String, Expr)>, line: usize },
    CloseDatabase { name: String, line: usize },
    AddColumn { table: String, db: String, name: String, ctype: String, line: usize },
    Gui { what: String, detail: Vec<String>, line: usize },
    RunEventLoop { window: Option<String>, line: usize },
    CopyToClipboard { value: Expr, line: usize },
    PageTitle { value: Expr, line: usize },
    PutPage { what: String, value: Option<Expr>, key: Option<String>, label: Option<Expr>, items: Option<Expr>, line: usize },
    StartForm { line: usize },
    EndForm { line: usize },
    GoTo { url: Expr, line: usize },
    SetSession { key: Expr, value: Expr, line: usize },
    SetFlash { key: Expr, value: Expr, line: usize },
    DestroySession { line: usize },
    RenewSession { line: usize },
    IncludePage { file: Expr, line: usize },
    PutPageContent { line: usize },
    StartSidebar { line: usize },
    EndSidebar { line: usize },
    StartCard { title: Option<Expr>, line: usize },
    EndCard { line: usize },
    RequireSignin { redirect: Option<Expr>, line: usize },
    SetHeader { name: Expr, value: Expr, line: usize },
    SetLayout { value: Expr, line: usize },
    SetTheme { value: Expr, line: usize },
    ResponseType { value: Expr, line: usize },
    ResponseCode { value: Expr, line: usize },
    SendFile { path: Expr, line: usize },
    SessionLife { seconds: Expr, line: usize },
    Exit { code: Option<Expr>, line: usize },
}
