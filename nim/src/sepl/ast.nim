## SEPL syntax trees.
import ../sepl/value

type
  Node* = ref object of RootObj
    line*: int

  Expr* = ref object of Node

  Literal* = ref object of Expr
    val*: SeplValue

  Identifier* = ref object of Expr
    name*: string

  BinOp* = ref object of Expr
    op*: string
    left*, right*: Node

  UnaryOp* = ref object of Expr
    op*: string
    operand*: Node

  ListLiteral* = ref object of Expr
    items*: seq[Node]

  DictEntry* = object
    key*, val*: Node

  DictLiteral* = ref object of Expr
    items*: seq[DictEntry]

  CallExpr* = ref object of Expr
    name*: string
    args*: seq[Node]
    kwargs*: seq[(string, Node)]
    module*: string   # non-empty for module.member calls

  AttributeAccess* = ref object of Expr
    obj*: Node
    attr*: string

  MethodCall* = ref object of Expr
    obj*: Node
    name*: string
    args*: seq[Node]
    kwargs*: seq[(string, Node)]

  DictGet* = ref object of Expr
    key*: Node
    varName*: string

  ListAccess* = ref object of Expr
    varName*: string
    idx*: Node

  ListFirst* = ref object of Expr
    target*: Node

  ListLast* = ref object of Expr
    target*: Node

  ListCount* = ref object of Expr
    target*: Node

  DictKeys* = ref object of Expr
    varName*: string

  DictValues* = ref object of Expr
    varName*: string

  DictContains* = ref object of Expr
    key*: Node
    varName*: string

  DictHasKey* = ref object of Expr
    key*: Node
    varName*: string

  FileRead* = ref object of Expr
    path*: Node

  FileExists* = ref object of Expr
    path*: Node

  Convert* = ref object of Expr
    val*: Node
    ttype*: string

  ReadControlText* = ref object of Expr
    control*: string

  ReadControlValue* = ref object of Expr
    control*: string

  ReadSelection* = ref object of Expr
    control*: string

  ReadCaret* = ref object of Expr
    control*: string
    part*: string       # "line" or "column"

  QuestionDialog* = ref object of Expr
    prompt*: Node

  InputDialog* = ref object of Expr
    prompt*: Node
    ttype*: string
    target*: string    # console input target variable ("" = dialog)

  FileDialogExpr* = ref object of Expr
    dkind*: string      # open / save / folder / color

  MenuLabelText* = ref object of Expr

  Param* = object
    name*: string
    default*: Node      # nil when required

  TaskDef* = ref object of Node
    name*: string
    params*: seq[Param]
    body*: seq[Node]

  ClassDef* = ref object of Node
    name*: string
    parent*: string
    properties*: seq[string]
    methods*: seq[TaskDef]
    constructor*: TaskDef

  ModuleDef* = ref object of Node
    name*: string
    body*: seq[Node]

  ProgramNode* = ref object of Node
    name*: string
    body*: seq[Node]

  SayStmt* = ref object of Node
    value*: Node
    color*: string
    colorExpr*: Node
    ending*: Node

  ClsStmt* = ref object of Node

  AssignStmt* = ref object of Node
    target*: Node      # Identifier or AttributeAccess
    value*: Node

  ConstantDefStmt* = ref object of Node
    value*: Node
    name*: string

  IfStmt* = ref object of Node
    branches*: seq[(Node, seq[Node])]
    otherwise*: seq[Node]

  RepeatTimesStmt* = ref object of Node
    count*: Node
    body*: seq[Node]

  RepeatWhileStmt* = ref object of Node
    cond*: Node
    body*: seq[Node]

  RepeatUntilStmt* = ref object of Node
    cond*: Node
    body*: seq[Node]

  ForEachStmt* = ref object of Node
    varName*: string
    coll*: Node
    body*: seq[Node]

  SkipStmt* = ref object of Node
  StopLoopStmt* = ref object of Node

  ReturnStmt* = ref object of Node
    value*: Node

  CallStmt* = ref object of Node
    call*: CallExpr

  ListAddStmt* = ref object of Node
    value*: Node
    target*: string

  ListClearStmt* = ref object of Node
    target*: string

  ListSortStmt* = ref object of Node
    target*: string
    reverse*: bool

  ListRemoveStmt* = ref object of Node
    value*: Node
    target*: string

  DictAddEntryStmt* = ref object of Node
    key*, value*: Node
    target*: string

  DictRemoveStmt* = ref object of Node
    key*: Node
    target*: string

  WriteFileStmt* = ref object of Node
    value*: Node
    path*: Node
    appendMode*: bool

  DeleteFileStmt* = ref object of Node
    path*: Node

  MakeDirStmt* = ref object of Node
    path*: Node

  RemoveDirStmt* = ref object of Node
    path*: Node

  CopyFileStmt* = ref object of Node
    src*, dst*: Node

  MoveFileStmt* = ref object of Node
    src*, dst*: Node

  SetCurrentDirStmt* = ref object of Node
    path*: Node

  ImportModuleStmt* = ref object of Node
    name*: string
    alias*: string

  FromImportStmt* = ref object of Node
    module*: string
    names*: seq[(string, string)]   # (name, alias)

  UseModuleStmt* = ref object of Node
    name*: string

  TryStmt* = ref object of Node
    body*: seq[Node]
    handlerVar*: string
    handler*: seq[Node]

  RaiseStmt* = ref object of Node
    msg*: Node

  WaitStmt* = ref object of Node
    seconds*: Node

  ExitStmt* = ref object of Node
    code*: Node

  # ---- GUI statements: parsed for compatibility, error at runtime ----

  CreateWindowStmt* = ref object of Node
    name*: string

  GuiStmt* = ref object of Node
    kind*: string
    a*, b*, c*: string
    extra*: seq[Node]
    body*: seq[Node]

  WhenStmt* = ref object of Node
    widget*: string
    event*: string
    body*: seq[Node]

  RunEventLoopStmt* = ref object of Node
    name*: string

  BindStmt* = ref object of Node
    widget*: string
    event*: string
    body*: seq[Node]

  EditorEditOpStmt* = ref object of Node
    widget*: string
    op*: string

  EditorSelectRangeStmt* = ref object of Node
    widget*: string
    start*, endPos*: Node

  GoToLineStmt* = ref object of Node
    widget*: string
    lineNo*: Node

  ShowWindowStmt* = ref object of Node
    name*: string
    modal*: bool

  CopyToClipboardStmt* = ref object of Node
    value*: Node

  CloseWindowStmt* = ref object of Node
    name*: string

  SetWindowPropStmt* = ref object of Node
    name*: string
    prop*: string
    valueA*, valueB*: Node

  SetControlPropStmt* = ref object of Node
    control*: string
    prop*: string
    value*: Node
    align*: string

  SetWidgetFontStmt* = ref object of Node
    control*: string
    fontName*: string
    size*: Node
    bold*, italic*: bool

  SetWidgetColourStmt* = ref object of Node
    control*: string
    ckind*: string
    value*: Node

  SetStatusFieldStmt* = ref object of Node
    control*: string
    value*: Node
    field*: int

  SetWindowLayoutStmt* = ref object of Node
    window*: string
    layout*: string

  AutofitStmt* = ref object of Node
    name*: string

  CenterWindowStmt* = ref object of Node
    name*: string

  CancelCloseStmt* = ref object of Node

  SetItemStmt* = ref object of Node
    list*: string
    idx*: Node
    value*: Node

  RemoveTabStmt* = ref object of Node
    tabName*: string
    notebook*: string

  SetDictEntryStmt* = ref object of Node
    dict*: string
    key*: Node
    value*: Node

  SetAttrStmt* = ref object of Node
    obj*: string
    attr*: string
    value*: Node

  # ---- database ----

  OpenDatabaseStmt* = ref object of Node
    path*: Node
    varName*: string

  CloseDatabaseStmt* = ref object of Node
    name*: string

  CreateTableStmt* = ref object of Node
    name*: string
    dbVar*: string
    columns*: seq[DbColumn]
    isRecordForm*: bool

  DbInsertStmt* = ref object of Node
    table*: string
    dbVar*: string
    fields*: seq[(string, Node)]
    blockFields*: seq[(string, Node)]

  DbFindExpr* = ref object of Expr
    table*: string
    dbVar*: string
    cond*: Node

  OpenDatabaseExpr* = ref object of Expr
    path*: Node
    varName*: string

  CreateObjectStmt* = ref object of Node
    clsName*: string
    varName*: string
    args*: seq[Node]
    kwargs*: seq[(string, Node)]

  AskConsoleStmt* = ref object of Node
    prompt*: Node
    target*: string
    ttype*: string

  DbQueryStmt* = ref object of Node
    dbVar*: string
    sql*: Node
    params*: Node

  DbFindStmt* = ref object of Node
    table*: string
    dbVar*: string
    cond*: Node
    isRecordForm*: bool

  DbUpdateStmt* = ref object of Node
    table*: string
    dbVar*: string
    sets*: seq[(string, Node)]
    cond*: Node
    updateAll*: bool

  DbDeleteStmt* = ref object of Node
    table*: string
    dbVar*: string
    cond*: Node

  AddDbColumnStmt* = ref object of Node
    table*: string
    dbVar*: string
    col*: DbColumn

type
  # ---- browser backend (sepl --js) ----

  TimerStmt* = ref object of Node
    tkind*: string     # after / every / stop
    name*: string
    duration*: Node    # nil for stop
    unit*: string      # milliseconds / seconds / minutes
    body*: seq[Node]

  GuiReadExpr* = ref object of Expr
    which*: string     # position / size / maximized / minimized / scroll /
                       # itemcount / selectedrow / selectednumber /
                       # statusfield / clipboard / mouse / dialogresult /
                       # droppedfiles
    target*: string
    extra*: Node       # field number for statusfield
