## SEPL JavaScript backend: translates a SEPL program into JavaScript
## that runs in the browser (or Node), backed by the SEPL.js runtime.
##
## Usage: sepl --js program.se
##   writes program.js  (the translated program; needs sepl.html or Node)
##   writes program.html (a self-contained page: runtime + CSS + program)

import std/[strutils, sequtils, os, tables, typetraits]
import sepl/ast
import sepl/value
import sepl/parser

type
  JsError* = object of CatchableError
    lineNum*: int

proc jsErr(line: int, msg: string): ref JsError =
  new(result)
  result.lineNum = line
  result.msg = msg

proc jstr(s: string): string =
  ## Quote a string as a JavaScript literal.
  var outp = "\""
  for c in s:
    case c
    of '\\': outp.add("\\\\")
    of '"': outp.add("\\\"")
    of '\n': outp.add("\\n")
    of '\r': outp.add("\\r")
    of '\t': outp.add("\\t")
    else:
      if ord(c) < 32:
        outp.add("\\x" & toHex(ord(c), 2).toLowerAscii())
      else:
        outp.add(c)
  outp.add("\"")
  return outp

proc jnum(v: SeplValue): string =
  case v.kind
  of vkInt: return $v.i
  of vkFloat: return $v.f
  else: return "0"

proc jbool(v: bool): string =
  if v: "true" else: "false"

type
  Translator = object
    lines: seq[string]
    indent: int
    tasks: seq[string]          # task names defined in the program
    taskBodies: Table[string, TaskDef]
    varNames: seq[string]
    importedFuncs: seq[string]
    classes: seq[string]
    classProps: Table[string, seq[string]]
    classParents: Table[string, string]
    currentClass: string        # "" outside class methods
    modules: seq[string]        # sepl modules inlined (name)
    programName: string

proc emit(t: var Translator, line: string) =
  if line.len == 0:
    t.lines.add("")
  else:
    t.lines.add(repeat("    ", t.indent) & line)

proc jsIdent(name: string): string =
  ## SEPL identifiers are ASCII word characters; only guard JS reserved words.
  const reserved = ["default", "class", "const", "let", "var", "function",
                    "return", "if", "else", "for", "while", "new", "delete",
                    "typeof", "void", "this", "null", "true", "false",
                    "switch", "case", "break", "continue", "do", "in",
                    "instanceof", "import", "export", "try", "catch",
                    "finally", "throw", "extends", "super", "await", "async",
                    "yield", "static", "get", "set", "of"]
  if name in reserved:
    return "v$" & name
  return name

# ---- expressions -----------------------------------------------------------

proc genExpr(t: var Translator, n: Node): string
proc genRowCond(t: var Translator, cond: Node): string

proc genArgs(t: var Translator, args: seq[Node]): string =
  var parts: seq[string] = @[]
  for a in args:
    parts.add(t.genExpr(a))
  return parts.join(", ")

proc genExpr(t: var Translator, n: Node): string =
  if n of Literal:
    let v = Literal(n).val
    case v.kind
    of vkNull: return "null"
    of vkBool: return jbool(v.b)
    of vkInt: return $v.i
    of vkFloat: return jnum(v)
    of vkStr: return jstr(v.s)
    else: return "null"
  if n of Identifier:
    return jsIdent(Identifier(n).name)
  if n of BinOp:
    let b = BinOp(n)
    let l = t.genExpr(b.left)
    let r = t.genExpr(b.right)
    case b.op
    of "+": return "S.add(" & l & ", " & r & ")"
    of "-": return "S.sub(" & l & ", " & r & ")"
    of "*": return "S.mul(" & l & ", " & r & ")"
    of "/": return "S.div(" & l & ", " & r & ")"
    of "^": return "S.pow(" & l & ", " & r & ")"
    of "%": return "S.rem(" & l & ", " & r & ")"
    of "contains": return "S.contains(" & l & ", " & r & ")"
    of "==": return "S.eq(" & l & ", " & r & ")"
    of "!=": return "!S.eq(" & l & ", " & r & ")"
    of "<", ">", "<=", ">=":
      return "S.cmp(" & jstr(b.op) & ", " & l & ", " & r & ")"
    of "and": return "(S.truth(" & l & ") && S.truth(" & r & "))"
    of "or": return "(S.truth(" & l & ") || S.truth(" & r & "))"
    else:
      raise jsErr(n.line, "Operator '" & b.op & "' is not supported " &
                            "in the browser backend")
  if n of UnaryOp:
    let u = UnaryOp(n)
    if u.op == "not":
      return "(!S.truth(" & t.genExpr(u.operand) & "))"
    if u.op == "-":
      return "S.neg(" & t.genExpr(u.operand) & ")"
    raise jsErr(n.line, "Unary operator '" & u.op & "' is not supported")
  if n of ListLiteral:
    var parts: seq[string] = @[]
    for item in ListLiteral(n).items:
      parts.add(t.genExpr(item))
    return "[" & parts.join(", ") & "]"
  if n of DictLiteral:
    var parts: seq[string] = @[]
    for entry in DictLiteral(n).items:
      parts.add("[" & t.genExpr(entry.key) & ", " & t.genExpr(entry.val) & "]")
    return "S.dict([" & parts.join(", ") & "])"
  if n of CallExpr:
    let c = CallExpr(n)
    var kwInner = ""
    if c.kwargs.len > 0:
      var kparts: seq[string] = @[]
      for pair in c.kwargs:
        kparts.add(jstr(pair[0]) & ": " & t.genExpr(pair[1]))
      kwInner = "{ __kw: {" & kparts.join(", ") & "} }"
    var argList = t.genArgs(c.args)
    if kwInner.len > 0:
      if argList.len > 0: argList.add(", " & kwInner)
      else: argList = kwInner
    if c.module.len > 0 and c.module in t.modules:
      return "S.modcall(" & jstr(c.module) & ", " & jstr(c.name) & ", [" &
             argList & "])"
    if c.module.len > 0:
      # object.method() — dotted call on a variable, not a module
      return "S.methodcall(" & jsIdent(c.module) & ", " & jstr(c.name) & ", [" &
             argList & "])"
    if c.name in t.tasks:
      return "await " & jsIdent(c.name) & "(" & argList & ")"
    if c.name in t.importedFuncs and c.module.len == 0:
      return jsIdent(c.name) & "(" & argList & ")"
    return "S.fn(" & jstr(c.name) & ", [" & argList & "])"
  if n of MethodCall:
    let m = MethodCall(n)
    if m.kwargs.len > 0:
      var kparts: seq[string] = @[]
      for pair in m.kwargs:
        kparts.add(jstr(pair[0]) & ": " & t.genExpr(pair[1]))
      return "await S.methodcall(" & t.genExpr(m.obj) & ", " & jstr(m.name) &
             ", [" & t.genArgs(m.args) & "], {" & kparts.join(", ") & "})"
    return "await S.methodcall(" & t.genExpr(m.obj) & ", " & jstr(m.name) &
           ", [" & t.genArgs(m.args) & "])"
  if n of AttributeAccess:
    return "S.getattr(" & t.genExpr(AttributeAccess(n).obj) & ", " &
           jstr(AttributeAccess(n).attr) & ")"
  if n of DictGet:
    let d = DictGet(n)
    return "S.dget(" & jsIdent(d.varName) & ", " & t.genExpr(d.key) & ")"
  if n of ListAccess:
    let a = ListAccess(n)
    return "S.lget(" & jsIdent(a.varName) & ", " & t.genExpr(a.idx) & ")"
  if n of ListFirst:
    return "S.first(" & t.genExpr(ListFirst(n).target) & ")"
  if n of ListLast:
    return "S.last(" & t.genExpr(ListLast(n).target) & ")"
  if n of ListCount:
    return "S.countOf(" & t.genExpr(ListCount(n).target) & ")"
  if n of DictKeys:
    return "S.dkeys(" & jsIdent(DictKeys(n).varName) & ")"
  if n of DictValues:
    return "S.dvalues(" & jsIdent(DictValues(n).varName) & ")"
  if n of DictContains or n of DictHasKey:
    if n of DictContains:
      let d = DictContains(n)
      return "S.haskey(" & jsIdent(d.varName) & ", " & t.genExpr(d.key) & ")"
    let d = DictHasKey(n)
    return "S.haskey(" & jsIdent(d.varName) & ", " & t.genExpr(d.key) & ")"
  if n of FileRead:
    return "await S.fread(" & t.genExpr(FileRead(n).path) & ")"
  if n of FileExists:
    return "S.fexists(" & t.genExpr(FileExists(n).path) & ")"
  if n of Convert:
    let c = Convert(n)
    return "S.convert(" & t.genExpr(c.val) & ", " & jstr(c.ttype) & ")"
  if n of ReadControlText:
    return "S.text_in(" & jstr(ReadControlText(n).control) & ")"
  if n of ReadControlValue:
    return "S.value_in(" & jstr(ReadControlValue(n).control) & ")"
  if n of ReadSelection:
    return "S.selection_in(" & jstr(ReadSelection(n).control) & ")"
  if n of ReadCaret:
    let r = ReadCaret(n)
    return "S.caret(" & jstr(r.control) & ", " & jstr(r.part) & ")"
  if n of GuiReadExpr:
    let r = GuiReadExpr(n)
    var extra = "null"
    if r.extra != nil:
      extra = t.genExpr(r.extra)
    return "await S.read(" & jstr(r.which) & ", " & jstr(r.target) & ", " &
           extra & ")"
  if n of QuestionDialog:
    return "S.confirmBox(" & t.genExpr(QuestionDialog(n).prompt) & ")"
  if n of InputDialog:
    let d = InputDialog(n)
    return "S.inputBox(" & t.genExpr(d.prompt) & ", " & jstr(d.ttype) & ")"
  if n of FileDialogExpr:
    return "await S.fileDialog(" & jstr(FileDialogExpr(n).dkind) & ")"
  if n of MenuLabelText:
    return "S.lastMenuLabel"
  if n of OpenDatabaseExpr:
    return "S.dbopen(" & t.genExpr(OpenDatabaseExpr(n).path) & ")"
  if n of DbFindExpr:
    let f = DbFindExpr(n)
    var cond = "null"
    if f.cond != nil:
      cond = t.genRowCond(f.cond)
    return "S.dbfind(" & jsIdent(f.dbVar) & ", " & jstr(f.table) & ", " & cond &
           ")"
  raise jsErr(n.line, "This expression is not supported in the browser " &
                      "backend yet: " & $(type(n)))

proc collectIdents(n: Node, names: var seq[string]) =
  if n of Identifier:
    let name = Identifier(n).name
    if name notin names:
      names.add(name)
  elif n of BinOp:
    collectIdents(BinOp(n).left, names)
    collectIdents(BinOp(n).right, names)
  elif n of UnaryOp:
    collectIdents(UnaryOp(n).operand, names)
  elif n of CallExpr:
    for a in CallExpr(n).args:
      collectIdents(a, names)

proc genRowCond(t: var Translator, cond: Node): string =
  ## where-conditions run once per record: identifiers that are not program
  ## variables are record fields, destructured from the row object
  var idents: seq[string] = @[]
  collectIdents(cond, idents)
  var fields: seq[string] = @[]
  for i in idents:
    if i notin t.varNames:
      fields.add(jsIdent(i))
  var outp = "{ __fn: (row) => {"
  if fields.len > 0:
    outp &= " const {" & fields.join(", ") & "} = row;"
  outp &= " return " & t.genExpr(cond) & "; } }"
  return outp

# ---- statements ------------------------------------------------------------

proc genStmts(t: var Translator, body: seq[Node])

proc genBlockBody(t: var Translator, body: seq[Node]) =
  t.indent += 1
  t.genStmts(body)
  t.indent -= 1

proc genStmt(t: var Translator, n: Node) =
  if n of InputDialog:
    let d = InputDialog(n)
    if d.target.len > 0:
      t.emit(jsIdent(d.target) & " = S.inputBox(" & t.genExpr(d.prompt) &
             ", " & jstr(d.ttype) & ");")
      return
  if n of OpenDatabaseExpr:
    let o = OpenDatabaseExpr(n)
    if o.varName.len > 0:
      t.emit(jsIdent(o.varName) & " = S.dbopen(" & t.genExpr(o.path) & ");")
      return
  if n of Literal or n of Identifier or n of BinOp or n of UnaryOp or
      n of ListLiteral or n of DictLiteral or n of CallExpr or n of
      MethodCall or n of QuestionDialog or n of InputDialog or
      n of FileDialogExpr:
    # bare expression statement
    t.emit(t.genExpr(n) & ";")
    return
  if n of SayStmt:
    let s = SayStmt(n)
    var color = "null"
    if s.colorExpr != nil:
      color = t.genExpr(s.colorExpr)
    elif s.color.len > 0:
      color = jstr(s.color)
    var ending = "null"
    if s.ending != nil:
      ending = t.genExpr(s.ending)
    t.emit("S.say(S.text(" & t.genExpr(s.value) & "), " & color & ", " &
           ending & ");")
    return
  if n of ClsStmt:
    t.emit("S.cls();")
    return
  if n of AssignStmt:
    let a = AssignStmt(n)
    if a.target of Identifier:
      t.emit(jsIdent(Identifier(a.target).name) & " = " & t.genExpr(a.value) &
             ";")
      return
    if a.target of AttributeAccess:
      let at = AttributeAccess(a.target)
      t.emit("S.setattr(" & t.genExpr(at.obj) & ", " & jstr(at.attr) & ", " &
             t.genExpr(a.value) & ");")
      return
    raise jsErr(n.line, "Unsupported assignment target")
  if n of ConstantDefStmt:
    let c = ConstantDefStmt(n)
    t.emit(jsIdent(c.name) & " = " & t.genExpr(c.value) & ";")
    return
  if n of IfStmt:
    let s = IfStmt(n)
    var first = true
    for branch in s.branches:
      let cond = t.genExpr(branch[0])
      if first:
        t.emit("if (S.truth(" & cond & ")) {")
        first = false
      else:
        t.emit("} else if (S.truth(" & cond & ")) {")
      t.genBlockBody(branch[1])
    if s.otherwise.len > 0:
      t.emit("} else {")
      t.genBlockBody(s.otherwise)
    t.emit("}")
    return
  if n of RepeatTimesStmt:
    let r = RepeatTimesStmt(n)
    let v = "__n" & $n.line
    t.emit("for (let " & v & " = 0; " & v & " < S.toNum(" & t.genExpr(r.count) &
           "); " & v & "++) {")
    t.genBlockBody(r.body)
    t.emit("}")
    return
  if n of RepeatWhileStmt:
    t.emit("while (S.truth(" & t.genExpr(RepeatWhileStmt(n).cond) & ")) {")
    t.genBlockBody(RepeatWhileStmt(n).body)
    t.emit("}")
    return
  if n of RepeatUntilStmt:
    t.emit("while (!S.truth(" & t.genExpr(RepeatUntilStmt(n).cond) & ")) {")
    t.genBlockBody(RepeatUntilStmt(n).body)
    t.emit("}")
    return
  if n of ForEachStmt:
    let f = ForEachStmt(n)
    t.emit("for (const " & jsIdent(f.varName) & " of S.iter(" &
           t.genExpr(f.coll) & ")) {")
    t.genBlockBody(f.body)
    t.emit("}")
    return
  if n of SkipStmt:
    t.emit("continue;")
    return
  if n of StopLoopStmt:
    t.emit("break;")
    return
  if n of TaskDef:
    let task = TaskDef(n)
    var params: seq[string] = @[]
    for param in task.params:
      params.add(jsIdent(param.name))
    t.emit("async function " & jsIdent(task.name) & "(...__ta) {")
    t.indent += 1
    t.emit("let __kwArgs = {};")
    t.emit("if (__ta.length > 0 && __ta[__ta.length - 1] && " &
           "__ta[__ta.length - 1].__kw) __kwArgs = __ta.pop().__kw;")
    t.emit("let [" & params.join(", ") & "] = __ta;")
    for param in task.params:
      t.emit("if (" & jsIdent(param.name) & " === undefined && " &
             "__kwArgs.hasOwnProperty(" & jstr(param.name) & ")) " &
             jsIdent(param.name) & " = __kwArgs[" & jstr(param.name) & "];")
    for param in task.params:
      if param.default != nil:
        t.emit("if (" & jsIdent(param.name) & " === undefined) " &
               jsIdent(param.name) & " = S.dflt(" & jsIdent(param.name) &
               ", " & t.genExpr(param.default) & ");")
    t.genStmts(task.body)
    t.indent -= 1
    t.emit("}")
    return
  if n of ReturnStmt:
    let r = ReturnStmt(n)
    if r.value != nil:
      t.emit("return " & t.genExpr(r.value) & ";")
    else:
      t.emit("return null;")
    return
  if n of CallStmt:
    t.emit(t.genExpr(CallStmt(n).call) & ";")
    return
  if n of ListAddStmt:
    let a = ListAddStmt(n)
    t.emit(jsIdent(a.target) & ".push(S.conv(" & t.genExpr(a.value) & "));")
    return
  if n of ListClearStmt:
    t.emit(jsIdent(ListClearStmt(n).target) & ".length = 0;")
    return
  if n of ListSortStmt:
    let st = ListSortStmt(n)
    let v = jsIdent(st.target)
    if st.reverse:
      t.emit(v & ".sort(S.cmpFn).reverse();")
    else:
      t.emit(v & ".sort(S.cmpFn);")
    return
  if n of ListRemoveStmt:
    let a = ListRemoveStmt(n)
    t.emit("S.listremove(" & jsIdent(a.target) & ", " & t.genExpr(a.value) &
           ");")
    return
  if n of SetItemStmt:
    let a = SetItemStmt(n)
    t.emit("S.setidx(" & jsIdent(a.list) & ", " & t.genExpr(a.idx) & ", " &
           t.genExpr(a.value) & ");")
    return
  if n of DictAddEntryStmt:
    let a = DictAddEntryStmt(n)
    t.emit("S.dset(" & jsIdent(a.target) & ", " & t.genExpr(a.key) & ", " &
           t.genExpr(a.value) & ");")
    return
  if n of SetDictEntryStmt:
    let a = SetDictEntryStmt(n)
    t.emit("S.dset(" & jsIdent(a.dict) & ", " & t.genExpr(a.key) & ", " &
           t.genExpr(a.value) & ");")
    return
  if n of DictRemoveStmt:
    let a = DictRemoveStmt(n)
    t.emit("S.dremove(" & jsIdent(a.target) & ", " & t.genExpr(a.key) & ");")
    return
  if n of WriteFileStmt:
    let w = WriteFileStmt(n)
    t.emit("await S.fwrite(" & t.genExpr(w.path) & ", " & t.genExpr(w.value) &
           ", " & jbool(w.appendMode) & ");")
    return
  if n of DeleteFileStmt:
    t.emit("S.fdelete(" & t.genExpr(DeleteFileStmt(n).path) & ");")
    return
  if n of MakeDirStmt:
    t.emit("S.mkdir(" & t.genExpr(MakeDirStmt(n).path) & ");")
    return
  if n of RemoveDirStmt:
    t.emit("S.rmdir(" & t.genExpr(RemoveDirStmt(n).path) & ");")
    return
  if n of CopyFileStmt:
    let c = CopyFileStmt(n)
    t.emit("await S.fcopy(" & t.genExpr(c.src) & ", " & t.genExpr(c.dst) & ");")
    return
  if n of MoveFileStmt:
    let m = MoveFileStmt(n)
    t.emit("await S.fmove(" & t.genExpr(m.src) & ", " & t.genExpr(m.dst) & ");")
    return
  if n of SetCurrentDirStmt:
    t.emit("S.chdir(" & t.genExpr(SetCurrentDirStmt(n).path) & ");")
    return
  if n of ImportModuleStmt:
    let m = ImportModuleStmt(n)
    let base = m.name.split(".")[0]
    t.emit("const " & jsIdent(if m.alias.len > 0: m.alias else: base) &
           " = S.module(" & jstr(base) & ");")
    return
  if n of FromImportStmt:
    let m = FromImportStmt(n)
    for pair in m.names:
      if pair[0] == "*":
        t.emit("S.moduleStar(" & jstr(m.module) & ");")
      else:
        let bound = if pair[1].len > 0: pair[1] else: pair[0]
        if bound notin t.importedFuncs:
          t.importedFuncs.add(bound)
        t.emit("const " & jsIdent(bound) &
               " = S.moduleMember(" & jstr(m.module) & ", " & jstr(pair[0]) &
               ");")
    return
  if n of UseModuleStmt:
    let u = UseModuleStmt(n)
    t.modules.add(u.name)
    let path = u.name & ".se"
    if not fileExists(path):
      raise jsErr(n.line, "Module file '" & path & "' not found next to " &
                          "the program (the browser backend inlines SEPL " &
                          "modules at translate time)")
    let modProgram = parseProgram(readFile(path))
    t.emit("const " & jsIdent(u.name) & " = {")
    t.indent += 1
    for node in modProgram:
      if node of TaskDef:
        let task = TaskDef(node)
        var params: seq[string] = @[]
        for param in task.params:
          params.add(jsIdent(param.name))
        t.emit(jsIdent(task.name) & ": async function (" &
               params.join(", ") & ") {")
        t.indent += 1
        for param in task.params:
          if param.default != nil:
            t.emit(jsIdent(param.name) & " = S.dflt(" & jsIdent(param.name) &
                   ", " & t.genExpr(param.default) & ");")
        t.genStmts(task.body)
        t.indent -= 1
        t.emit("},")
    t.indent -= 1
    t.emit("};")
    return
  if n of TryStmt:
    let s = TryStmt(n)
    t.emit("try {")
    t.genBlockBody(s.body)
    t.emit("} catch (__seplErr) {")
    t.indent += 1
    if s.handlerVar.len > 0:
      t.emit("const " & jsIdent(s.handlerVar) & " = S.errmsg(__seplErr);")
    t.genStmts(s.handler)
    t.indent -= 1
    t.emit("}")
    return
  if n of RaiseStmt:
    t.emit("throw new SeplError(S.text(" & t.genExpr(RaiseStmt(n).msg) & "));")
    return
  if n of WaitStmt:
    t.emit("await S.wait(S.toNum(" & t.genExpr(WaitStmt(n).seconds) & "));")
    return
  if n of ExitStmt:
    t.emit("throw new SeplExit(" &
           (if ExitStmt(n).code != nil: t.genExpr(ExitStmt(n).code)
            else: "0") & ");")
    return
  if n of TimerStmt:
    let s = TimerStmt(n)
    case s.tkind
    of "stop":
      t.emit("S.stopTimer(" & jstr(s.name) & ");")
    of "after":
      let ms = "(S.toNum(" & t.genExpr(s.duration) & ") * " &
               $(case s.unit
                 of "millisecond", "milliseconds": 1
                 of "second", "seconds": 1000
                 else: 60000) & ")"
      t.emit("S.after(" & ms & ", async () => {")
      t.genBlockBody(s.body)
      t.emit("});")
    else:
      let ms = "(S.toNum(" & t.genExpr(s.duration) & ") * " &
               $(case s.unit
                 of "millisecond", "milliseconds": 1
                 of "second", "seconds": 1000
                 else: 60000) & ")"
      t.emit("S.every(" & ms & ", " & jstr(s.name) & ", async () => {")
      t.genBlockBody(s.body)
      t.emit("});")
    return
  if n of CreateWindowStmt:
    t.emit("S.window(" & jstr(CreateWindowStmt(n).name) & ");")
    return
  if n of ShowWindowStmt:
    let s = ShowWindowStmt(n)
    if s.modal:
      t.emit("await S.showDialog(" & jstr(s.name) & ");")
    else:
      t.emit("S.show(" & jstr(s.name) & ");")
    return
  if n of CopyToClipboardStmt:
    t.emit("S.setClipboard(" & t.genExpr(CopyToClipboardStmt(n).value) & ");")
    return
  if n of CloseWindowStmt:
    t.emit("S.closewin(" & jstr(CloseWindowStmt(n).name) & ");")
    return
  if n of SetWindowPropStmt:
    let s = SetWindowPropStmt(n)
    var b = "null"
    if s.valueB != nil:
      b = t.genExpr(s.valueB)
    t.emit("S.winprop(" & jstr(s.name) & ", " & jstr(s.prop) & ", " &
           t.genExpr(s.valueA) & ", " & b & ");")
    return
  if n of SetWindowLayoutStmt:
    let s = SetWindowLayoutStmt(n)
    t.emit("S.winlayout(" & jstr(s.window) & ", " & jstr(s.layout) & ");")
    return
  if n of AutofitStmt:
    t.emit("S.autofit(" & jstr(AutofitStmt(n).name) & ");")
    return
  if n of CenterWindowStmt:
    t.emit("S.center(" & jstr(CenterWindowStmt(n).name) & ");")
    return
  if n of CancelCloseStmt:
    t.emit("S.cancelClose();")
    return
  if n of RemoveTabStmt:
    let s = RemoveTabStmt(n)
    t.emit("S.removeTab(" & jstr(s.notebook) & ", " & jstr(s.tabName) & ");")
    return
  if n of SetStatusFieldStmt:
    let s = SetStatusFieldStmt(n)
    t.emit("S.statusfield(" & jstr(s.control) & ", " & t.genExpr(s.value) &
           ", " & $s.field & ");")
    return
  if n of SetWidgetFontStmt:
    let s = SetWidgetFontStmt(n)
    var size = "0"
    if s.size != nil:
      size = t.genExpr(s.size)
    t.emit("S.font(" & jstr(s.control) & ", " & jstr(s.fontName) & ", " &
           size & ", " & jbool(s.bold) & ", " & jbool(s.italic) & ");")
    return
  if n of SetWidgetColourStmt:
    let s = SetWidgetColourStmt(n)
    t.emit("S.colour(" & jstr(s.control) & ", " & jstr(s.ckind) & ", " &
           t.genExpr(s.value) & ");")
    return
  if n of SetControlPropStmt:
    let s = SetControlPropStmt(n)
    t.emit("S.ctlprop(" & jstr(s.control) & ", " & jstr(s.prop) & ", " &
           t.genExpr(s.value) & ");")
    if s.align.len > 0 and s.prop in ["text", "caption", "label"]:
      t.emit("S.ctlprop(" & jstr(s.control) & ", \"alignment\", " &
             jstr(s.align) & ");")
    return
  if n of WhenStmt:
    let s = WhenStmt(n)
    t.emit("S.on(" & jstr(s.widget) & ", " & jstr(s.event) & ", async () => {")
    t.genBlockBody(s.body)
    t.emit("});")
    return
  if n of BindStmt:
    let s = BindStmt(n)
    t.emit("S.on(" & jstr(s.widget) & ", " & jstr(s.event) & ", async () => {")
    t.genBlockBody(s.body)
    t.emit("});")
    return
  if n of RunEventLoopStmt:
    t.emit("await S.run(" &
           (if RunEventLoopStmt(n).name.len > 0:
              jstr(RunEventLoopStmt(n).name) else: "null") & ");")
    return
  if n of EditorEditOpStmt:
    let s = EditorEditOpStmt(n)
    t.emit("S.editop(" & jstr(s.widget) & ", " & jstr(s.op) & ");")
    return
  if n of EditorSelectRangeStmt:
    let s = EditorSelectRangeStmt(n)
    t.emit("S.selrange(" & jstr(s.widget) & ", " & t.genExpr(s.start) & ", " &
           t.genExpr(s.endPos) & ");")
    return
  if n of GoToLineStmt:
    let s = GoToLineStmt(n)
    t.emit("S.gotoline(" & jstr(s.widget) & ", " & t.genExpr(s.lineNo) & ");")
    return
  if n of GuiStmt:
    let g = GuiStmt(n)
    var parts: seq[string] = @[]
    parts.add(jstr(g.kind))
    parts.add(jstr(g.a))
    parts.add(jstr(g.b))
    parts.add(jstr(g.c))
    var extras: seq[string] = @[]
    for e in g.extra:
      extras.add(t.genExpr(e))
    if g.body.len > 0:
      # statements with bodies (menu items, tools) pass a handler
      let handler = "__h" & $n.line
      t.emit("const " & handler & " = async () => {")
      t.genBlockBody(g.body)
      t.emit("};")
      parts.add(handler)
    else:
      parts.add("null")
    for e in extras:
      parts.add(e)
    t.emit("S.gui(" & parts.join(", ") & ");")
    return
  if n of OpenDatabaseStmt:
    let o = OpenDatabaseStmt(n)
    if o.varName.len > 0:
      t.emit(jsIdent(o.varName) & " = S.dbopen(" & t.genExpr(o.path) & ");")
    else:
      t.emit("S.dbopen(" & t.genExpr(o.path) & ");")
    return
  if n of CloseDatabaseStmt:
    t.emit("S.dbclose(" & jsIdent(CloseDatabaseStmt(n).name) & ");")
    return
  if n of CreateTableStmt:
    let c = CreateTableStmt(n)
    var cols: seq[string] = @[]
    for col in c.columns:
      cols.add("[" & jstr(col.name) & ", " & jstr(col.colType) & ", " &
               jbool(col.primary) & "]")
    t.emit("S.dbcreate(" & jsIdent(c.dbVar) & ", " & jstr(c.name) & ", [" &
           cols.join(", ") & "]);")
    return
  if n of DbInsertStmt:
    let d = DbInsertStmt(n)
    var fields: seq[string] = @[]
    for pair in d.fields:
      fields.add("[" & jstr(pair[0]) & ", " & t.genExpr(pair[1]) & "]")
    t.emit("S.dbinsert(" & jsIdent(d.dbVar) & ", " & jstr(d.table) & ", [" &
           fields.join(", ") & "]);")
    return
  if n of DbQueryStmt:
    let d = DbQueryStmt(n)
    t.emit("queryResult = S.dbquery(" & jsIdent(d.dbVar) & ", " &
           t.genExpr(d.sql) & ", " & t.genExpr(d.params) & ");")
    return
  if n of DbUpdateStmt:
    let d = DbUpdateStmt(n)
    var sets: seq[string] = @[]
    for pair in d.sets:
      sets.add("[" & jstr(pair[0]) & ", " & t.genRowCond(pair[1]) & "]")
    var cond = "null"
    if d.cond != nil:
      cond = t.genRowCond(d.cond)
    t.emit("S.dbupdate(" & jsIdent(d.dbVar) & ", " & jstr(d.table) & ", [" &
           sets.join(", ") & "], " & cond & ", " & jbool(d.updateAll) & ");")
    return
  if n of DbDeleteStmt:
    let d = DbDeleteStmt(n)
    var cond = "null"
    if d.cond != nil:
      cond = t.genRowCond(d.cond)
    t.emit("S.dbdelete(" & jsIdent(d.dbVar) & ", " & jstr(d.table) & ", " & cond &
           ");")
    return
  if n of AddDbColumnStmt:
    let d = AddDbColumnStmt(n)
    t.emit("S.dbaddcol(" & jsIdent(d.dbVar) & ", " & jstr(d.table) & ", [" &
           jstr(d.col.name) & ", " & jstr(d.col.colType) & ", " &
           jbool(d.col.primary) & "]);")
    return
  if n of ClassDef:
    let c = ClassDef(n)
    t.classes.add(c.name)
    var props: seq[string] = @[]
    for p in c.properties:
      props.add(p)
    t.classProps[c.name] = props
    if c.parent.len > 0:
      t.classParents[c.name] = c.parent
    t.currentClass = c.name
    t.emit("class " & jsIdent(c.name) &
           (if c.parent.len > 0: " extends " & jsIdent(c.parent)
            else: "") & " {")
    t.indent += 1
    t.emit("constructor(...__args) {")
    t.indent += 1
    if c.parent.len > 0:
      t.emit("super(...__args);")
    t.emit("this.__class = " & jstr(c.name) & ";")
    if c.parent.len > 0:
      t.emit("if (!this.f) this.f = {};")
    else:
      t.emit("this.f = {};")
    for p in c.properties:
      t.emit("if (!(" & jstr(p) & " in this.f)) this.f[" & jstr(p) & "] = null;")
    if c.constructor != nil:
      var params: seq[string] = @[]
      for param in c.constructor.params:
        params.add(jsIdent(param.name))
      t.emit("const [" & params.join(", ") & "] = __args;")
      for param in c.constructor.params:
        if param.default != nil:
          t.emit("if (" & jsIdent(param.name) & " === undefined) " &
                 jsIdent(param.name) & " = " & t.genExpr(param.default) & ";")
      t.genStmts(c.constructor.body)
      for param in c.constructor.params:
        if param.name in props:
          t.emit("this.f[" & jstr(param.name) & "] = " &
                 jsIdent(param.name) & ";")
    t.indent -= 1
    t.emit("}")
    for m in c.methods:
      var mparams: seq[string] = @[]
      var mdflts: seq[string] = @[]
      for param in m.params:
        mparams.add(jsIdent(param.name))
        if param.default != nil:
          mdflts.add("if (" & jsIdent(param.name) & " === undefined) " &
                     jsIdent(param.name) & " = S.dflt(" &
                     jsIdent(param.name) & ", " & t.genExpr(param.default) &
                     ");")
      t.emit("async " & jsIdent(m.name) & "(...__ma) {")
      t.indent += 1
      t.emit("let __kwArgs = {};")
      t.emit("if (__ma.length > 0 && __ma[__ma.length - 1] && " &
             "__ma[__ma.length - 1].__kw) __kwArgs = __ma.pop().__kw;")
      t.emit("let [" & mparams.join(", ") & "] = __ma;")
      for param in m.params:
        t.emit("if (" & jsIdent(param.name) & " === undefined && " &
               "__kwArgs.hasOwnProperty(" & jstr(param.name) & ")) " &
               jsIdent(param.name) & " = __kwArgs[" & jstr(param.name) & "];")
      for d in mdflts:
        t.emit(d)
      var propParts: seq[string] = @[]
      let paramNames = m.params.mapIt(it.name)
      var chain = c.name
      while chain.len > 0:
        for p in t.classProps.getOrDefault(chain, @[]):
          if p notin propParts:
            propParts.add(p)
        chain = t.classParents.getOrDefault(chain, "")
      for p in paramNames:
        let idx = propParts.find(p)
        if idx >= 0:
          propParts.delete(idx)
      if propParts.len > 0:
        t.emit("const {" & propParts.join(", ") & "} = this.f;")
      t.genStmts(m.body)
      t.indent -= 1
      t.emit("}")
    t.indent -= 1
    t.emit("}")
    t.currentClass = ""
    return
  if n of CreateObjectStmt:
    let c = CreateObjectStmt(n)
    var parts: seq[string] = @[]
    for a in c.args:
      parts.add(t.genExpr(a))
    for pair in c.kwargs:
      parts.add(t.genExpr(pair[1]))
    t.emit(jsIdent(c.varName) & " = new " & jsIdent(c.clsName) & "(" &
           parts.join(", ") & ");")
    return
  if n of SetAttrStmt:
    let s = SetAttrStmt(n)
    t.emit("S.setattr(" & jsIdent(s.obj) & ", " & jstr(s.attr) & ", " &
           t.genExpr(s.value) & ");")
    return
  if n of AskConsoleStmt:
    let a = AskConsoleStmt(n)
    if a.target.len > 0:
      t.emit(jsIdent(a.target) & " = S.inputBox(" & t.genExpr(a.prompt) &
             ", " & jstr(a.ttype) & ");")
    else:
      t.emit("S.inputBox(" & t.genExpr(a.prompt) & ", " & jstr(a.ttype) & ");")
    return
  if n of ProgramNode:
    t.genStmts(ProgramNode(n).body)
    return
  if n of ModuleDef:
    return
  if n of SkipStmt:
    t.emit("continue;")
    return
  raise jsErr(n.line, "Statement not supported in the browser backend: " &
                      $(type(n)))

proc genStmts(t: var Translator, body: seq[Node]) =
  for node in body:
    t.genStmt(node)

proc collectVarNames(body: seq[Node], names: var seq[string]) =
  for n in body:
    if n of AssignStmt:
      let a = AssignStmt(n)
      if a.target of Identifier:
        let name = Identifier(a.target).name
        if name notin names:
          names.add(name)
      collectVarNames(@[a.value], names)
    elif n of ConstantDefStmt:
      let c = ConstantDefStmt(n)
      if c.name notin names:
        names.add(c.name)
    elif n of IfStmt:
      for b in IfStmt(n).branches:
        collectVarNames(b[1], names)
      collectVarNames(IfStmt(n).otherwise, names)
    elif n of RepeatTimesStmt:
      collectVarNames(RepeatTimesStmt(n).body, names)
    elif n of RepeatWhileStmt:
      collectVarNames(RepeatWhileStmt(n).body, names)
    elif n of RepeatUntilStmt:
      collectVarNames(RepeatUntilStmt(n).body, names)
    elif n of ForEachStmt:
      if ForEachStmt(n).varName notin names:
        names.add(ForEachStmt(n).varName)
      collectVarNames(ForEachStmt(n).body, names)
    elif n of TaskDef:
      collectVarNames(TaskDef(n).body, names)
    elif n of TryStmt:
      collectVarNames(TryStmt(n).body, names)
      collectVarNames(TryStmt(n).handler, names)
    elif n of WhenStmt:
      collectVarNames(WhenStmt(n).body, names)
    elif n of BindStmt:
      collectVarNames(BindStmt(n).body, names)
    elif n of TimerStmt:
      collectVarNames(TimerStmt(n).body, names)
    elif n of GuiStmt:
      collectVarNames(GuiStmt(n).body, names)
    elif n of ClassDef:
      for m in ClassDef(n).methods:
        collectVarNames(m.body, names)
      if ClassDef(n).constructor != nil:
        collectVarNames(ClassDef(n).constructor.body, names)
    elif n of CreateObjectStmt:
      if CreateObjectStmt(n).varName notin names:
        names.add(CreateObjectStmt(n).varName)
    elif n of SetAttrStmt:
      if SetAttrStmt(n).obj notin names:
        names.add(SetAttrStmt(n).obj)

proc translateToJs*(program: seq[Node]): string =
  var t: Translator
  t.indent = 1
  for node in program:
    if node of TaskDef:
      t.tasks.add(TaskDef(node).name)
      t.taskBodies[TaskDef(node).name] = TaskDef(node)
    elif node of ClassDef:
      t.classes.add(ClassDef(node).name)
  var varNames: seq[string] = @[]
  collectVarNames(program, varNames)
  if "queryResult" notin varNames:
    varNames.add("queryResult")
  t.varNames = varNames

  t.lines.add("(async () => {")
  t.indent = 1
  for name in varNames:
    t.emit("let " & jsIdent(name) & " = null;")
  if varNames.len > 0:
    t.emit("")
  for node in program:
    t.genStmt(node)
  t.indent = 0
  t.emit("})().catch(e => { if (e instanceof SeplExit) { return; }" &
         " SEPL.fatal(e); });")
  return t.lines.join("\n") & "\n"
