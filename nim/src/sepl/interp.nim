## SEPL tree-walking interpreter — mirrors sepl.py's semantics.
import std/[strutils, tables, sequtils, math, os, osproc, unicode, json,
            algorithm, times, sets, options, random]
import value, ast, sepl/parser, sepl/gui

type
  SeplError* = object of CatchableError
    lineNum*: int
    codeStr*: string
    correctionStr*: string

  ReturnSignal* = ref object of CatchableError
    val*: SeplValue

  SkipSignal* = ref object of CatchableError
  StopSignal* = ref object of CatchableError

  NativeObject* = ref object
    typeName*: string
    data*: string                      # e.g. an ISO stamp for datetime values

  SeplInterpreter* = ref object
    globals*: OrderedTable[string, SeplValue]
    constants*: HashSet[string]
    tasks*: OrderedTable[string, TaskDef]
    classes*: OrderedTable[string, ClassDef]
    modules*: OrderedTable[string, SeplModuleRuntime]
    stdoutFn*: proc(s: string) {.gcsafe.}
    stdinFn*: proc(): string {.gcsafe.}
    scriptDir*: string
    pythonModules*: OrderedTable[string, SeplValue]   # shimmed module objects

  SeplModuleRuntime* = ref object
    name*: string
    tasks*: OrderedTable[string, TaskDef]

# ---------------------------------------------------------------------------
# errors

proc seplError*(msg: string, line: int, correction = "", code = ""): ref SeplError =
  new(result)
  result[] = SeplError(msg: msg, lineNum: line, correctionStr: correction,
                       codeStr: code)

# ---------------------------------------------------------------------------
# value constructors / helpers

proc dbValue*(h: DbHandle): SeplValue =
  SeplValue(kind: vkDb, db: h)

proc dbOf*(v: SeplValue): DbHandle =
  if v.kind == vkDb: return v.db
  nil

proc keyOf*(v: SeplValue, interp: SeplInterpreter): string =
  ## Dictionary keys are rendered to text.
  toText(v)

# ---------------------------------------------------------------------------
# interpreter basics

proc eval*(interp: SeplInterpreter, node: Node, env: var OrderedTable[string, SeplValue]): SeplValue
proc execute*(interp: SeplInterpreter, node: Node, env: var OrderedTable[string, SeplValue])
proc callTaskByName*(interp: SeplInterpreter, name: string,
                     args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
                     line: int, moduleName: Option[string]): SeplValue
proc callNative*(target: SeplValue, args: seq[SeplValue],
                 kwargs: seq[(string, SeplValue)], line: int): SeplValue
proc openDb*(path: string): DbHandle
proc dbFind*(interp: SeplInterpreter, h: DbHandle, table: string,
             cond: Node, env: OrderedTable[string, SeplValue],
             line: int): SeplValue
proc dbSqlQuery*(interp: SeplInterpreter, h: DbHandle, sql: string,
                 params: seq[SeplValue], line: int): SeplValue
proc callMethodByName*(interp: SeplInterpreter, obj: SeplValue,
                       methodName: string, args: seq[SeplValue],
                       kwargs: seq[(string, SeplValue)],
                       line: int): SeplValue
proc callTask*(interp: SeplInterpreter, task: TaskDef,
               args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
               line: int): SeplValue

proc toTextV*(interp: SeplInterpreter, v: SeplValue): string = toText(v)

proc assignVar*(interp: SeplInterpreter, name: string, v: SeplValue,
                env: var OrderedTable[string, SeplValue]) =
  ## SEPL's assignment rule: an existing global is updated globally
  ## unless shadowed by a task-local; otherwise the value is local.
  if interp.globals.hasKey(name) and not env.hasKey(name):
    interp.globals[name] = v
  else:
    env[name] = v

proc lookupVar*(interp: SeplInterpreter, name: string,
                env: OrderedTable[string, SeplValue], line: int): SeplValue =
  if env.hasKey(name):
    return env[name]
  if interp.globals.hasKey(name):
    return interp.globals[name]
  raise seplError("The name `" & name & "` has not been defined.", line,
                  "Assign a value to the variable before using it", "E2000")

# ---------------------------------------------------------------------------
# stdlib

proc callStdlib*(interp: SeplInterpreter, name: string,
                 args: seq[SeplValue], line: int): SeplValue

proc evalCall(interp: SeplInterpreter, node: CallExpr,
              env: var OrderedTable[string, SeplValue]): SeplValue =
  var args: seq[SeplValue] = @[]
  for a in node.args:
    args.add(interp.eval(a, env))
  var kwargs: seq[(string, SeplValue)] = @[]
  for pair in node.kwargs:
    kwargs.add((pair[0], interp.eval(pair[1], env)))

  if node.module.len > 0:
    # python shim module, sepl module, or object method call
    if interp.modules.hasKey(node.module):
      let modu = interp.modules[node.module]
      if modu.tasks.hasKey(node.name):
        return interp.callTaskByName(node.name, args, kwargs, node.line,
                                     some(node.module))
      raise seplError("Task '" & node.name & "' not found in module '" &
                      node.module & "'", node.line)
    if interp.pythonModules.hasKey(node.module):
      let modObj = interp.pythonModules[node.module]
      # module attribute holding a native function / object
      if modObj.o.fields.hasKey(node.name):
        let target = modObj.o.fields[node.name]
        if target.o.className == "__function__":
          # call the native function
          return callNative(target, args, kwargs, node.line)
        return target
      raise seplError("module '" & node.module & "' has no attribute '" &
                      node.name & "'", node.line)
    if env.hasKey(node.module) or interp.globals.hasKey(node.module):
      let target = (if env.hasKey(node.module): env[node.module]
                    else: interp.globals[node.module])
      if target.kind == vkObject:
        return interp.callMethodByName(target, node.name, args, kwargs,
                                       node.line)
    raise seplError("'" & node.module & "' is neither a loaded module nor an object",
                    node.line)

  if interp.tasks.hasKey(node.name):
    return interp.callTaskByName(node.name, args, kwargs, node.line, none(string))

  if env.hasKey(node.name) or interp.globals.hasKey(node.name):
    let target = (if env.hasKey(node.name): env[node.name]
                  else: interp.globals[node.name])
    if target.kind == vkObject and target.o != nil and
        target.o.className == "__function__":
      return callNative(target, args, kwargs, node.line)

  return callStdlib(interp, node.name, args, node.line)

# ---------------------------------------------------------------------------
# binary operators (exact sepl.py semantics)

proc applyBinop(interp: SeplInterpreter, op: string, a, b: SeplValue,
                line: int): SeplValue =
  case op
  of "and":
    return vkBool(truthy(a) and truthy(b))
  of "or":
    return vkBool(truthy(a) or truthy(b))
  of "+":
    if a.kind == vkStr or b.kind == vkStr:
      return vkStr(toText(a) & toText(b))
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if a.kind == vkInt and b.kind == vkInt:
        return vkInt(a.i + b.i)
      return vkFloat(a.asFloat() + b.asFloat())
    if a.kind == vkList and b.kind == vkList:
      var l = new seq[SeplValue]
      l[] = a.l[] & b.l[]
      return SeplValue(kind: vkList, l: l)
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "-":
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if a.kind == vkInt and b.kind == vkInt:
        return vkInt(a.i - b.i)
      return vkFloat(a.asFloat() - b.asFloat())
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "*":
    if a.kind == vkStr and b.kind == vkInt:
      return vkStr(a.s.repeat(int(b.i)))
    if a.kind == vkInt and b.kind == vkStr:
      return vkStr(b.s.repeat(int(a.i)))
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if a.kind == vkInt and b.kind == vkInt:
        return vkInt(a.i * b.i)
      return vkFloat(a.asFloat() * b.asFloat())
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "/":
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if b.asFloat() == 0.0:
        raise seplError("Cannot divide a number by zero.", line,
                        "", "E2010")
      if a.kind == vkInt and b.kind == vkInt and a.i mod b.i == 0:
        return vkInt(a.i div b.i)
      return vkFloat(a.asFloat() / b.asFloat())
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "%":
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if b.asFloat() == 0.0:
        raise seplError("Cannot divide a number by zero.", line,
                        "", "E2010")
      if a.kind == vkInt and b.kind == vkInt:
        return vkInt(floorMod(a.i, b.i))
      return vkFloat(floorMod(a.asFloat(), b.asFloat()))
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "^":
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      if a.kind == vkInt and b.kind == vkInt and b.i >= 0:
        # exact integer power while it fits in int64
        var acc: int64 = 1
        var base = a.i
        var exp = b.i
        var overflow = false
        while exp > 0 and not overflow:
          if (exp and 1) == 1:
            if acc > high(int64) div (if base == 0: 1 else: base):
              overflow = true
              break
            acc = acc * base
          exp = exp shr 1
          if exp > 0 and base > high(int64) div (if base == 0: 1 else: base):
            overflow = true
            break
          if exp > 0:
            base = base * base
        if not overflow:
          return vkInt(acc)
      return vkFloat(pow(a.asFloat(), b.asFloat()))
    raise seplError("Expected a number but received text.", line,
                    "Ensure both operands are numbers", "E2020")
  of "==":
    return vkBool(sameValue(a, b))
  of "!=":
    return vkBool(not sameValue(a, b))
  of "<", ">", "<=", ">=":
    if a.kind in {vkInt, vkFloat} and b.kind in {vkInt, vkFloat}:
      let x = a.asFloat(); let y = b.asFloat()
      case op
      of "<": return vkBool(x < y)
      of ">": return vkBool(x > y)
      of "<=": return vkBool(x <= y)
      else: return vkBool(x >= y)
    if a.kind == vkStr and b.kind == vkStr:
      let c = cmp(a.s, b.s)
      case op
      of "<": return vkBool(c < 0)
      of ">": return vkBool(c > 0)
      of "<=": return vkBool(c <= 0)
      else: return vkBool(c >= 0)
    raise seplError("Cannot compare these values.", line)
  of "contains":
    case a.kind
    of vkStr: return vkBool(a.s.contains(toText(b)))
    of vkList:
      for it in a.l[]:
        if sameValue(it, b):
          return vkBool(true)
      return vkBool(false)
    of vkDict: return vkBool(a.d.entries.hasKey(keyOf(b, interp)))
    else: raise seplError("Cannot check 'contains' on this value", line)
  of "hasKey":
    if a.kind == vkDict:
      return vkBool(a.d.entries.hasKey(keyOf(b, interp)))
    return vkBool(false)
  else:
    raise seplError("Unknown operator '" & op & "'", line)

# ---------------------------------------------------------------------------
# eval

proc evalIndex(i: int, total: int, line: int): int =
  ## 1-based index check against a collection length.
  if i < 1 or i > total:
    raise seplError("Index " & $i & " is out of range (list has " & $total &
                    " items)", line)
  i

proc eval(interp: SeplInterpreter, node: Node,
          env: var OrderedTable[string, SeplValue]): SeplValue =
  if node of OpenDatabaseExpr:
    let a = OpenDatabaseExpr(node)
    let path = toText(interp.eval(a.path, env))
    let h = openDb(path)
    if a.varName.len > 0:
      interp.assignVar(a.varName, dbValue(h), env)
    return dbValue(h)
  if node of DbFindExpr:
    let a = DbFindExpr(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    return interp.dbFind(h, a.table, a.cond, env, node.line)
  if node of Literal:
    return Literal(node).val
  if node of Identifier:
    return interp.lookupVar(Identifier(node).name, env, node.line)
  if node of BinOp:
    let b = BinOp(node)
    let l = interp.eval(b.left, env)
    let r = interp.eval(b.right, env)
    return interp.applyBinop(b.op, l, r, node.line)
  if node of UnaryOp:
    let u = UnaryOp(node)
    let v = interp.eval(u.operand, env)
    if u.op == "not":
      return vkBool(not truthy(v))
    if u.op == "-":
      if v.kind == vkInt: return vkInt(-v.i)
      if v.kind == vkFloat: return vkFloat(-v.f)
      raise seplError("Expected a number", node.line)
  if node of ListLiteral:
    var items: seq[SeplValue] = @[]
    for it in ListLiteral(node).items:
      items.add(interp.eval(it, env))
    var l = new seq[SeplValue]
    l[] = items
    return SeplValue(kind: vkList, l: l)
  if node of DictLiteral:
    let d = newDict()
    for e in DictLiteral(node).items:
      let k = interp.eval(e.key, env)
      let v = interp.eval(e.val, env)
      d.d.entries[keyOf(k, interp)] = v
    return d
  if node of CallExpr:
    return interp.evalCall(CallExpr(node), env)
  if node of DictGet:
    let g = DictGet(node)
    let container = interp.lookupVar(g.varName, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & g.varName & "' is not a dictionary", node.line)
    let k = interp.eval(g.key, env)
    let key = keyOf(k, interp)
    if not container.d.entries.hasKey(key):
      raise seplError("The dictionary has no key '" & key & "'", node.line)
    return container.d.entries[key]
  if node of ListAccess:
    let a = ListAccess(node)
    let container = interp.lookupVar(a.varName, env, node.line)
    let idx = interp.eval(a.idx, env)
    case container.kind
    of vkList:
      let i = int(idx.asFloat())
      let real = evalIndex(i, container.l[].len, node.line)
      return container.l[real - 1]
    of vkDict:
      return container.d.entries.getOrDefault(keyOf(idx, interp),
                                              vkNullValue())
    else:
      raise seplError("'" & a.varName & "' is not a list", node.line)
  if node of ListFirst:
    let target = interp.eval(ListFirst(node).target, env)
    if target.kind != vkList or target.l[].len == 0:
      raise seplError("The list is empty", node.line)
    return target.l[0]
  if node of ListLast:
    let target = interp.eval(ListLast(node).target, env)
    if target.kind != vkList or target.l[].len == 0:
      raise seplError("The list is empty", node.line)
    return target.l[^1]
  if node of ListCount:
    let target = interp.eval(ListCount(node).target, env)
    case target.kind
    of vkList: return vkInt(target.l[].len)
    of vkDict: return vkInt(target.d.entries.len)
    of vkStr: return vkInt(runeLen(target.s))
    else: raise seplError("Cannot count this value", node.line)
  if node of DictKeys:
    let container = interp.lookupVar(DictKeys(node).varName, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & DictKeys(node).varName & "' is not a dictionary",
                      node.line)
    var items: seq[SeplValue] = @[]
    for k, v in container.d.entries:
      items.add(vkStr(k))
    return newList(items)
  if node of DictValues:
    let container = interp.lookupVar(DictValues(node).varName, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & DictValues(node).varName & "' is not a dictionary",
                      node.line)
    var items: seq[SeplValue] = @[]
    for k, v in container.d.entries:
      items.add(v)
    return newList(items)
  if node of DictContains:
    let c = DictContains(node)
    let container = interp.lookupVar(c.varName, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & c.varName & "' is not a dictionary", node.line)
    let k = interp.eval(c.key, env)
    return vkBool(container.d.entries.hasKey(keyOf(k, interp)))
  if node of DictHasKey:
    let c = DictHasKey(node)
    let container = interp.lookupVar(c.varName, env, node.line)
    if container.kind != vkDict:
      return vkBool(false)
    let k = interp.eval(c.key, env)
    return vkBool(container.d.entries.hasKey(keyOf(k, interp)))
  if node of FileRead:
    let path = toText(interp.eval(FileRead(node).path, env))
    try:
      return vkStr(readFile(path))
    except CatchableError:
      raise seplError("Cannot read the file '" & path & "'", node.line)
  if node of FileExists:
    let path = toText(interp.eval(FileExists(node).path, env))
    return vkBool(fileExists(path))
  if node of Convert:
    let c = Convert(node)
    let v = interp.eval(c.val, env)
    case c.ttype
    of "number":
      case v.kind
      of vkInt, vkFloat: return v
      of vkStr:
        try:
          if '.' in v.s:
            return vkFloat(parseFloat(v.s.strip()))
          return vkInt(parseInt(v.s.strip()))
        except CatchableError:
          raise seplError("Cannot convert '" & v.s & "' to a number", node.line)
      else: raise seplError("Cannot convert this value to a number", node.line)
    of "text":
      return vkStr(toText(v))
    of "decimal":
      case v.kind
      of vkFloat: return v
      of vkInt: return vkFloat(float64(v.i))
      of vkStr:
        try: return vkFloat(parseFloat(v.s.strip()))
        except CatchableError:
          raise seplError("Cannot convert '" & v.s & "' to decimal", node.line)
      else:
        raise seplError("Cannot convert this value to decimal", node.line)
    of "whole":
      case v.kind
      of vkInt: return v
      of vkFloat: return vkInt(int64(v.f.trunc))
      of vkStr:
        try: return vkInt(int64(parseFloat(v.s.strip()).trunc))
        except CatchableError:
          raise seplError("Cannot convert '" & v.s & "' to whole", node.line)
      else:
        raise seplError("Cannot convert this value to whole", node.line)
    of "boolean":
      if v.kind == vkBool: return v
      if v.kind == vkStr:
        let lv = v.s.toLowerAscii()
        if lv in ["true", "yes", "1"]: return vkBool(true)
        if lv in ["false", "no", "0"]: return vkBool(false)
        raise seplError("Cannot convert '" & v.s & "' to boolean", node.line)
      return vkBool(truthy(v))
    else:
      raise seplError("Unknown conversion type '" & c.ttype & "'", node.line)
  if node of ReadControlText:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("GUI elements need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      var cname = ReadControlText(node).control
      if not gui.nameKnown(cname):
        try:
          let rv = interp.lookupVar(cname, env, node.line)
          if rv.kind == vkStr and gui.nameKnown(rv.s):
            cname = rv.s
        except CatchableError: discard
      if not gui.nameKnown(cname):
        raise seplError("Control '" & cname &
                        "' not found", node.line)
      return vkStr(gui.readControlText(cname))
    else:
          raise seplError("GUI elements need the graphical runtime (Python)", node.line)
  if node of ReadControlValue:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("GUI elements need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      var cname = ReadControlValue(node).control
      if not gui.nameKnown(cname):
        try:
          let rv = interp.lookupVar(cname, env, node.line)
          if rv.kind == vkStr and (gui.isMenuItem(rv.s) or
                                   gui.nameKnown(rv.s)):
            cname = rv.s
        except CatchableError: discard
      if gui.isMenuItem(cname):
        return vkBool(gui.menuItemChecked(cname))
      if not gui.nameKnown(cname):
        raise seplError("Control '" & cname & "' not found", node.line)
      let cv = gui.readControlValueAny(cname)
      case cv.kind
      of guiValueInt: return vkInt(cv.i)
      of guiValueBool: return vkBool(cv.b)
      else: return vkStr(cv.s)
    else:
          raise seplError("GUI elements need the graphical runtime (Python)", node.line)
  if node of ReadSelection:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("GUI elements need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      var cname = ReadSelection(node).control
      if not gui.nameKnown(cname):
        try:
          let rv = interp.lookupVar(cname, env, node.line)
          if rv.kind == vkStr and gui.nameKnown(rv.s):
            cname = rv.s
        except CatchableError: discard
      if not gui.nameKnown(cname):
        raise seplError("Control '" & cname & "' not found", node.line)
      return vkStr(gui.readControlSelection(cname))
    else:
          raise seplError("GUI elements need the graphical runtime (Python)", node.line)
  if node of ReadCaret:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("GUI elements need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      var cname = ReadCaret(node).control
      if not gui.nameKnown(cname):
        try:
          let rv = interp.lookupVar(cname, env, node.line)
          if rv.kind == vkStr and gui.nameKnown(rv.s):
            cname = rv.s
        except CatchableError: discard
      if not gui.nameKnown(cname):
        raise seplError("Control '" & cname & "' not found", node.line)
      return vkInt(gui.readControlCaret(cname, ReadCaret(node).part))
    else:
          raise seplError("GUI elements need the graphical runtime (Python)", node.line)
  if node of GuiReadExpr:
    let r = GuiReadExpr(node)
    if not gui.webActive():
      raise seplError("GUI elements need sepl --web", node.line)
    var target = r.target
    if target.len > 0 and not gui.nameKnown(target):
      try:
        let rv = interp.lookupVar(target, env, node.line)
        if rv.kind == vkStr and gui.nameKnown(rv.s):
          target = rv.s
      except CatchableError: discard
    var part = ""
    if r.extra != nil:
      part = toText(interp.eval(r.extra, env))
    let v = gui.webReadAny(r.which, target, part)
    if v.isNil: return vkNullValue()
    case v.kind
    of JInt: return vkInt(v.getInt())
    of JFloat: return vkFloat(v.getFloat())
    of JBool: return vkBool(v.getBool())
    of JString: return vkStr(v.getStr())
    of JArray:
      var items: seq[SeplValue] = @[]
      for it in v:
        if it.kind == JString: items.add(vkStr(it.getStr()))
        elif it.kind == JInt: items.add(vkInt(it.getInt()))
        elif it.kind == JFloat: items.add(vkFloat(it.getFloat()))
      return newList(items)
    else: return vkNullValue()
  if node of QuestionDialog:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("Dialogs need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      let prompt = toText(interp.eval(QuestionDialog(node).prompt, env))
      return vkStr(gui.controlMessageBox(prompt, "question"))
    else:
          raise seplError("Dialogs need the graphical runtime (Python)", node.line)
  if node of InputDialog:
    let d = InputDialog(node)
    if d.target.len > 0:
      # console input
      let raw = interp.stdinFn()
      case d.ttype
      of "number":
        try:
          if '.' in raw:
            interp.assignVar(d.target, vkFloat(parseFloat(raw)), env)
          else:
            interp.assignVar(d.target, vkInt(parseInt(raw)), env)
        except CatchableError:
          raise seplError("Please enter a number", node.line)
      of "boolean":
        interp.assignVar(d.target, vkBool(raw.toLowerAscii() == "true"), env)
      else:
        interp.assignVar(d.target, vkStr(raw), env)
      return vkNullValue()
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("Dialogs need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      let prompt = toText(interp.eval(d.prompt, env))
      let res = gui.controlInputDialog(prompt, d.ttype, @[])
      if not res.ok:
        return vkNullValue()
      case d.ttype
      of "number":
        try:
          if '.' in res.text:
            return vkFloat(parseFloat(res.text))
          return vkInt(parseInt(res.text))
        except CatchableError:
          raise seplError("Cannot convert '" & res.text & "' to number", node.line)
      else:
        return vkStr(res.text)
    else:
          raise seplError("Dialogs need the graphical runtime (Python)", node.line)
  if node of FileDialogExpr:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("File dialogs need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      case FileDialogExpr(node).dkind
      of "open": return vkStr(gui.controlFileDialog(false))
      of "save": return vkStr(gui.controlFileDialog(true))
      of "folder": return vkStr(gui.controlFolderDialog())
      of "color": return vkStr(gui.controlColorDialog())
      else: return vkStr("")
    else:
          raise seplError("File dialogs need the graphical runtime (Python)", node.line)
  if node of MenuLabelText:
    when true:
      when not defined(windows):
        if not gui.webActive():
          raise seplError("Menu items need the graphical runtime (Python) or sepl --web", node.line)
    when true:
      return vkStr(gui.controlMenuLabelText())
    else:
          raise seplError("Menu items need the graphical runtime (Python)", node.line)
  if node of AttributeAccess:
    let a = AttributeAccess(node)
    let target = interp.eval(a.obj, env)
    case target.kind
    of vkObject:
      if target.o.fields.hasKey(a.attr):
        return target.o.fields[a.attr]
      raise seplError("'" & target.o.className & "' has no property '" &
                      a.attr & "'", node.line)
    of vkDict:
      if target.d.entries.hasKey(a.attr):
        return target.d.entries[a.attr]
      raise seplError("No key '" & a.attr & "' in the dictionary", node.line)
    of vkList:
      case a.attr
      of "count": return vkInt(target.l[].len)
      of "first":
        if target.l[].len == 0:
          raise seplError("The list is empty", node.line)
        return target.l[0]
      of "last":
        if target.l[].len == 0:
          raise seplError("The list is empty", node.line)
        return target.l[^1]
      of "isEmpty": return vkBool(target.l[].len == 0)
      else:
        raise seplError("Lists have no property '" & a.attr & "'", node.line)
    of vkStr:
      case a.attr
      of "length": return vkInt(runeLen(target.s))
      else:
        raise seplError("Text has no property '" & a.attr & "'", node.line)
    else:
      raise seplError("Cannot access a property on this value", node.line)
  if node of MethodCall:
    let m = MethodCall(node)
    if m.obj of Identifier and interp.modules.hasKey(Identifier(m.obj).name):
      let modu = interp.modules[Identifier(m.obj).name]
      if modu.tasks.hasKey(m.name):
        var margs: seq[SeplValue] = @[]
        for a in m.args:
          margs.add(interp.eval(a, env))
        var mkwargs: seq[(string, SeplValue)] = @[]
        for pair in m.kwargs:
          mkwargs.add((pair[0], interp.eval(pair[1], env)))
        return interp.callTask(modu.tasks[m.name], margs, mkwargs, node.line)
      raise seplError("Task '" & m.name & "' not found in module '" &
                      Identifier(m.obj).name & "'", node.line)
    let target = interp.eval(m.obj, env)
    # native object methods (datetime values etc.)
    if target.kind == vkObject and target.o.className == "module":
      if target.o.fields.hasKey(m.name):
        let attr = target.o.fields[m.name]
        if attr.kind == vkObject and attr.o != nil and
            attr.o.className == "__function__":
          var margs: seq[SeplValue] = @[]
          for a in m.args:
            margs.add(interp.eval(a, env))
          var mkwargs: seq[(string, SeplValue)] = @[]
          for pair in m.kwargs:
            mkwargs.add((pair[0], interp.eval(pair[1], env)))
          return callNative(attr, margs, mkwargs, node.line)
        return attr
      raise seplError("module has no attribute '" & m.name & "'", node.line)
    if target.kind == vkObject and target.o.className == "datetime":
      case m.name
      of "isoformat":
        return vkStr(target.o.fields.getOrDefault("__data__", vkStr("")).s)
      else:
        raise seplError("datetime has no method '" & m.name & "'", node.line)
    # SEPL object methods via dot-call
    if target.kind == vkObject:
      let cls = interp.classes.getOrDefault(target.o.className)
      if cls != nil:
        var mdef: TaskDef = nil
        for mm in cls.methods:
          if mm.name == m.name:
            mdef = mm
            break
        if mdef != nil:
          var margs: seq[SeplValue] = @[]
          for a in m.args:
            margs.add(interp.eval(a, env))
          var mkwargs: seq[(string, SeplValue)] = @[]
          for pair in m.kwargs:
            mkwargs.add((pair[0], interp.eval(pair[1], env)))
          return interp.callMethodByName(target, m.name, margs, mkwargs, node.line)
    raise seplError("Methods are not available on this value in the Nim runtime",
                    node.line)
  raise seplError("Cannot evaluate this expression", node.line)

# ---------------------------------------------------------------------------
# stdlib

proc pyRound(x: float64): int64 =
  ## Python's round(): banker's rounding at .5
  let fl = floor(x)
  let diff = x - fl
  if abs(diff - 0.5) < 1e-9:
    if floorMod(int64(fl), 2.int64) == 0: int64(fl) else: int64(fl) + 1
  else:
    int64(round(x))

proc toIntValue(v: SeplValue, line: int): SeplValue =
  case v.kind
  of vkInt: return v
  of vkFloat: return vkInt(int64(v.f.trunc))
  of vkStr:
    try:
      if v.s.strip().contains('.'):
        return vkInt(int64(parseFloat(v.s.strip()).trunc))
      return vkInt(parseInt(v.s.strip()))
    except CatchableError:
      raise seplError("Cannot convert '" & v.s & "' to a whole number", line)
  else:
    raise seplError("Expected a number", line)

proc needNumber(v: SeplValue, line: int, who: string): float64 =
  if v.kind notin {vkInt, vkFloat}:
    raise seplError(who & " expects a number", line)
  v.asFloat()

proc numResult(x: float64): SeplValue =
  ## floats that are whole come back as floats (Python semantics keep them
  ## float); callers compare across int/float anyway.
  vkFloat(x)

proc callStdlib*(interp: SeplInterpreter, name: string,
                 args: seq[SeplValue], line: int): SeplValue =
  template arg(k: int): SeplValue =
    (if k < args.len: args[k] else: vkNullValue())

  case name
  of "newline": return vkStr("\n")
  of "length":
    let v = arg(0)
    case v.kind
    of vkStr: return vkInt(runeLen(v.s))
    of vkList: return vkInt(v.l[].len)
    of vkDict: return vkInt(v.d.entries.len)
    else: raise seplError("length expects text or a list", line)
  of "uppercase":
    let v = arg(0)
    if v.kind != vkStr: raise seplError("uppercase expects text", line)
    return vkStr(v.s.toUpper())
  of "lowercase":
    let v = arg(0)
    if v.kind != vkStr: raise seplError("lowercase expects text", line)
    return vkStr(v.s.toLower())
  of "trim":
    let v = arg(0)
    if v.kind != vkStr: raise seplError("trim expects text", line)
    return vkStr(v.s.strip())
  of "contains":
    let a = arg(0)
    let b = arg(1)
    case a.kind
    of vkStr: return vkBool(a.s.contains(toText(b)))
    of vkList:
      for it in a.l[]:
        if sameValue(it, b): return vkBool(true)
      return vkBool(false)
    of vkDict: return vkBool(a.d.entries.hasKey(keyOf(b, interp)))
    else: raise seplError("contains expects text, a list or a dictionary", line)
  of "startsWith":
    let a = arg(0); let b = arg(1)
    return vkBool(a.s.startsWith(toText(b)))
  of "endsWith":
    let a = arg(0); let b = arg(1)
    return vkBool(a.s.endsWith(toText(b)))
  of "position":
    let a = arg(0); let b = arg(1)
    var fromIdx = 1
    if args.len > 2:
      fromIdx = int(arg(2).asFloat())
    if fromIdx < 1: fromIdx = 1
    let runeA = toRunes(a.s)
    let runeB = toRunes(toText(b))
    if runeB.len == 0: return vkInt(fromIdx.clamp(1, int(runeA.len) + 1))
    var i = fromIdx - 1
    while i + runeB.len <= runeA.len:
      var ok = true
      for j in 0..<runeB.len:
        if runeA[i + j] != runeB[j]:
          ok = false
          break
      if ok: return vkInt(i + 1)
      inc i
    return vkInt(0)
  of "substring":
    let a = arg(0)
    var start = int(arg(1).asFloat())
    var count = int(arg(2).asFloat())
    let runeA = toRunes(a.s)
    if start < 1: start = 1
    if count < 0: count = 0
    if start > runeA.len: return vkStr("")
    let e = min(start - 1 + count, runeA.len)
    return vkStr($toRunes(a.s)[start - 1..<e])
  of "split":
    let a = arg(0); let sep = arg(1)
    var parts: seq[SeplValue] = @[]
    for p in a.s.split(sep.s):
      parts.add(vkStr(p))
    return newList(parts)
  of "join":
    let a = arg(0); let sep = arg(1)
    if a.kind != vkList: raise seplError("join expects a list", line)
    var parts: seq[string] = @[]
    for it in a.l[]:
      parts.add(toText(it))
    return vkStr(parts.join(sep.s))
  of "replace":
    let a = arg(0); let b = arg(1); let c = arg(2)
    return vkStr(a.s.replace(toText(b), toText(c)))
  of "reverseText":
    return vkStr(join(toRunes(arg(0).s).reversed(), ""))
  of "repeated":
    let a = arg(0); let n = int(arg(1).asFloat())
    if n <= 0: return vkStr("")
    return vkStr(a.s.repeat(n))
  of "charCode":
    let a = arg(0)
    let r = toRunes(a.s)
    if r.len == 0: raise seplError("charCode expects text", line)
    return vkInt(int64(ord(r[0])))
  of "character":
    let n = int(arg(0).asFloat())
    return vkStr($Rune(n))
  of "titleCase":
    let a = arg(0)
    var parts: seq[string] = @[]
    for w in a.s.split(Whitespace):
      if w.len > 0:
        var r = toRunes(w)
        r[0] = toUpper(r[0])
        for j in 1..<r.len:
          r[j] = toLower(r[j])
        parts.add($r)
    return vkStr(parts.join(" "))
  of "leftOf":
    let a = arg(0); let sep = arg(1).s
    let i = a.s.find(sep)
    if i < 0: return vkStr("")
    return vkStr(a.s[0..<i])
  of "rightOf":
    let a = arg(0); let sep = arg(1).s
    let i = a.s.find(sep)
    if i < 0: return vkStr("")
    return vkStr(a.s[(i + sep.len)..^1])
  of "countOf":
    let a = arg(0); let sub = arg(1).s
    if sub.len == 0: return vkInt(0)
    return vkInt(a.s.count(sub))
  of "padLeft":
    let a = arg(0); let n = int(arg(1).asFloat())
    var ch = " "
    if args.len > 2 and arg(2).s.len > 0: ch = $(arg(2).s[0])
    let cur = runeLen(a.s)
    if cur >= n: return vkStr(a.s)
    return vkStr(ch.repeat(n - cur) & a.s)
  of "padRight":
    let a = arg(0); let n = int(arg(1).asFloat())
    var ch = " "
    if args.len > 2 and arg(2).s.len > 0: ch = $(arg(2).s[0])
    let cur = runeLen(a.s)
    if cur >= n: return vkStr(a.s)
    return vkStr(a.s & ch.repeat(n - cur))
  of "lines":
    var parts: seq[SeplValue] = @[]
    for p in arg(0).s.split('\n'):
      parts.add(vkStr(p))
    return newList(parts)
  of "newlineJoin":
    return vkStr(args.mapIt(toText(it)).join("\n"))
  of "tostring":
    return vkStr(toText(arg(0)))
  of "tointeger":
    return toIntValue(arg(0), line)
  of "tofloat":
    let v = arg(0)
    case v.kind
    of vkInt: return vkFloat(float64(v.i))
    of vkFloat: return v
    of vkStr:
      try:
        return vkFloat(parseFloat(v.s.strip()))
      except CatchableError:
        raise seplError("Cannot convert '" & v.s & "' to a number", line)
    else:
      raise seplError("Expected a number or numeric text", line)
  of "round":
    let x = needNumber(arg(0), line, "round")
    return vkInt(pyRound(x))
  of "floor":
    let x = needNumber(arg(0), line, "floor")
    return vkInt(int64(floor(x)))
  of "ceiling":
    let x = needNumber(arg(0), line, "ceiling")
    return vkInt(int64(ceil(x)))
  of "truncate":
    let x = needNumber(arg(0), line, "truncate")
    return vkInt(int64(x.trunc))
  of "clamp":
    let x = needNumber(arg(0), line, "clamp")
    let lo = needNumber(arg(1), line, "clamp")
    let hi = needNumber(arg(2), line, "clamp")
    return numResult(min(max(x, lo), hi))
  of "integer":
    return toIntValue(arg(0), line)
  of "float":
    let v = arg(0)
    case v.kind
    of vkInt: return vkFloat(float64(v.i))
    of vkFloat: return v
    of vkStr:
      try: return vkFloat(parseFloat(v.s.strip()))
      except CatchableError:
        raise seplError("Cannot convert '" & v.s & "' to a decimal", line)
    else: raise seplError("float expects a number or text", line)
  of "minimum":
    let a = arg(0); let b = arg(1)
    if a.kind == vkInt and b.kind == vkInt:
      return vkInt(min(a.i, b.i))
    return vkFloat(min(a.asFloat(), b.asFloat()))
  of "maximum":
    let a = arg(0); let b = arg(1)
    if a.kind == vkInt and b.kind == vkInt:
      return vkInt(max(a.i, b.i))
    return vkFloat(max(a.asFloat(), b.asFloat()))
  of "typeOf":
    let v = arg(0)
    case v.kind
    of vkNull: return vkStr("nothing")
    of vkBool: return vkStr("boolean")
    of vkInt, vkFloat: return vkStr("number")
    of vkStr: return vkStr("text")
    of vkList: return vkStr("list")
    of vkDict: return vkStr("dictionary")
    of vkObject: return vkStr(v.o.className)
    of vkDb: return vkStr("database")
  of "isNumber":
    return vkBool(arg(0).kind in {vkInt, vkFloat})
  of "isText":
    return vkBool(arg(0).kind == vkStr)
  of "isList":
    return vkBool(arg(0).kind == vkList)
  of "isDictionary":
    return vkBool(arg(0).kind == vkDict)
  of "isNothing":
    return vkBool(arg(0).kind == vkNull)
  of "isNumeric":
    let v = arg(0)
    if v.kind in {vkInt, vkFloat}: return vkBool(true)
    if v.kind == vkStr:
      let t = v.s.strip()
      if t.len == 0: return vkBool(false)
      try:
        discard parseFloat(t)
        return vkBool(true)
      except CatchableError:
        return vkBool(false)
    return vkBool(false)
  of "isBoolean":
    return vkBool(arg(0).kind == vkBool)
  of "chars":
    var items: seq[SeplValue] = @[]
    for r in toRunes(arg(0).s):
      items.add(vkStr($r))
    return newList(items)
  of "clock":
    return vkFloat(epochTime())
  of "absolute":
    let v = arg(0)
    if v.kind == vkInt: return vkInt(abs(v.i))
    return numResult(abs(needNumber(v, line, "absolute")))
  of "squareRoot":
    let v = arg(0)
    let x = (if v.kind == vkStr: parseFloat(v.s.strip()) else: needNumber(v, line, "squareRoot"))
    if x < 0:
      raise seplError("Cannot take the square root of a negative number", line)
    return numResult(sqrt(x))
  of "sum":
    let a = arg(0)
    if a.kind != vkList: raise seplError("sum expects a list", line)
    var total: SeplValue = vkInt(0)
    for it in a.l[]:
      if it.kind notin {vkInt, vkFloat}:
        raise seplError("sum expects numbers", line)
      if total.kind == vkInt and it.kind == vkInt:
        total = vkInt(total.i + it.i)
      else:
        total = vkFloat(total.asFloat() + it.asFloat())
    return total
  of "average":
    let a = arg(0)
    if a.kind != vkList or a.l[].len == 0:
      raise seplError("average expects a list with items", line)
    var total = 0.0
    for it in a.l[]:
      total += it.asFloat()
    return numResult(total / float64(a.l[].len))
  of "minimumOf", "maximumOf":
    let a = arg(0)
    if a.kind != vkList or a.l[].len == 0:
      raise seplError(name & " expects a list with items", line)
    var best = a.l[0]
    for it in a.l[1..<a.l[].len]:
      let c = compareValues(it, best)
      let better = if name == "minimumOf": c < 0 else: c > 0
      if better: best = it
    return best
  of "sorted", "reversed":
    let a = arg(0)
    if a.kind != vkList: raise seplError(name & " expects a list", line)
    var items = a.l[]
    if name == "sorted":
      var hasNum = false
      var hasStr = false
      for it in items:
        if it.kind in {vkInt, vkFloat}: hasNum = true
        elif it.kind == vkStr: hasStr = true
        else:
          raise seplError("Cannot sort these values", line)
      if hasNum and hasStr:
        raise seplError("sorted() needs items that can be compared", line,
                        "Mixing text and numbers cannot be sorted")
      items.sort() do (x, y: SeplValue) -> int:
        compareValues(x, y)
    else:
      items.reverse()
    return newList(items)
  of "indexOf":
    let a = arg(0); let v = arg(1)
    if a.kind != vkList: raise seplError("indexOf expects a list", line)
    for i in 0..<a.l[].len:
      if sameValue(a.l[][i], v):
        return vkInt(i + 1)
    return vkInt(0)
  of "first":
    let a = arg(0)
    if a.kind != vkList or a.l[].len == 0:
      raise seplError("The list is empty", line)
    return a.l[0]
  of "last":
    let a = arg(0)
    if a.kind != vkList or a.l[].len == 0:
      raise seplError("The list is empty", line)
    return a.l[^1]
  of "count":
    let a = arg(0)
    if a.kind == vkList: return vkInt(a.l[].len)
    if a.kind == vkDict: return vkInt(a.d.entries.len)
    if a.kind == vkStr: return vkInt(runeLen(a.s))
    raise seplError("count expects a list", line)
  of "range":
    let hi = int(arg(0).asFloat())
    var items: seq[SeplValue] = @[]
    for i in 1..hi: items.add(vkInt(i))
    return newList(items)
  of "today":
    return vkStr(now().format("yyyy-MM-dd"))
  of "currentTime":
    return vkStr(now().format("HH:mm:ss"))
  of "addDays":
    let d = arg(0).s
    let n = int(arg(1).asFloat())
    let t = parse(d, "yyyy-MM-dd") + initDuration(days = n)
    return vkStr(t.format("yyyy-MM-dd"))
  of "weekday":
    let d = arg(0).s
    let t = parse(d, "yyyy-MM-dd")
    return vkStr(t.format("dddd"))
  of "daysBetween":
    let d1 = parse(arg(0).s, "yyyy-MM-dd")
    let d2 = parse(arg(1).s, "yyyy-MM-dd")
    return vkInt((d2 - d1).inDays)
  of "addMonths":
    let d0 = parse(arg(0).s, "yyyy-MM-dd")
    let n = int(arg(1).asFloat())
    var m = d0.month.ord - 1 + n
    let y = d0.year + floorDiv(m, 12)
    m = floorMod(m, 12)
    var day = d0.monthday
    let dim = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    let monthEnum = cast[Month](m + 1)
    if day > dim[m]: day = dim[m]
    let d = dateTime(y, monthEnum, day, 0, 0, 0, zone = utc())
    return vkStr(d.format("yyyy-MM-dd"))
  of "addYears":
    let d0 = parse(arg(0).s, "yyyy-MM-dd")
    let n = int(arg(1).asFloat())
    var day = d0.monthday
    let y = d0.year + n
    let dim = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    var maxDay = dim[d0.month.ord - 1]
    if d0.month.ord == 2 and isLeapYear(y): maxDay = 29
    if day > maxDay: day = maxDay
    let d = dateTime(y, d0.month, day, 0, 0, 0, zone = utc())
    return vkStr(d.format("yyyy-MM-dd"))
  of "startOfMonth":
    let d0 = parse(arg(0).s, "yyyy-MM-dd")
    let d = dateTime(d0.year, d0.month, 1, 0, 0, 0, zone = utc())
    return vkStr(d.format("yyyy-MM-dd"))
  of "daysInMonth":
    let s = toText(arg(0))
    let y = parseInt(s[0..<4])
    let m = parseInt(s[5..<7])
    if m == 12:
      let nxt = dateTime(y + 1, mJan, 1, 0, 0, 0, zone = utc())
      let cur = dateTime(y, mJan, 1, 0, 0, 0, zone = utc())
      return vkInt((nxt - cur).inDays)
    let cur = dateTime(y, cast[Month](m), 1, 0, 0, 0, zone = utc())
    let nxt = dateTime(y, cast[Month](m + 1), 1, 0, 0, 0, zone = utc())
    return vkInt((nxt - cur).inDays)
  of "readFile":
    let p = arg(0).s
    try:
      return vkStr(readFile(p))
    except CatchableError:
      raise seplError("Cannot read the file '" & p & "'", line)
  of "writeFile":
    let p = arg(0).s; let c = toText(arg(1))
    writeFile(p, c)
    return vkNullValue()
  of "fileExists":
    return vkBool(fileExists(arg(0).s))
  of "deleteFile":
    try:
      removeFile(arg(0).s)
    except CatchableError:
      discard
    return vkNullValue()
  of "fileSize":
    try:
      return vkInt(getFileSize(arg(0).s))
    except CatchableError:
      raise seplError("Cannot read the file '" & arg(0).s & "'", line)
  of "isDirectory":
    return vkBool(dirExists(arg(0).s))
  of "isFile":
    return vkBool(fileExists(arg(0).s))
  of "makeDirectory":
    createDir(arg(0).s)
    return vkNullValue()
  of "removeDirectory":
    try:
      removeDir(arg(0).s)
    except CatchableError:
      discard
    return vkNullValue()
  of "currentDirectory":
    return vkStr(getCurrentDir())
  of "changeDirectory":
    setCurrentDir(arg(0).s)
    return vkNullValue()
  of "copyFile":
    copyFile(arg(0).s, arg(1).s)
    return vkNullValue()
  of "moveFile":
    moveFile(arg(0).s, arg(1).s)
    return vkNullValue()
  of "wait":
    sleep(int(arg(0).asFloat() * 1000))
    return vkNullValue()
  of "exit":
    let code = if args.len > 0: int(arg(0).asFloat()) else: 0
    quit(code)
  of "osName":
    when defined(windows): return vkStr("windows")
    elif defined(macosx): return vkStr("macos")
    else: return vkStr("linux")
  of "homeDir":
    return vkStr(getHomeDir())
  of "tempDir":
    return vkStr(getTempDir())
  of "pathJoin":
    var parts: seq[string] = @[]
    for a in args: parts.add(toText(a))
    return vkStr(joinPath(parts))
  of "baseName":
    return vkStr(extractFilename(toText(arg(0))))
  of "commandArgs":
    var items: seq[SeplValue] = @[]
    for a in commandLineParams():
      items.add(vkStr(a))
    return newList(items)
  of "runProgramNewCli", "runJITNewCli":
    let target = absolutePath(toText(arg(0)))
    if not fileExists(target):
      raise seplError("Cannot run '" & toText(arg(0)) &
                      "': the file does not exist", line)
    let dir = splitFile(target).dir
    when defined(windows):
      # open a new console running the script (cmd /k keeps it open);
      # pass an argument list: quoting the whole /c string would escape
      # the embedded quotes as \" which cmd.exe cannot parse
      discard startProcess("cmd.exe", dir,
                           ["/c", "start", "", "cmd", "/k",
                            getAppFilename(), target])
    else:
      discard startProcess(getAppFilename(), dir, [target])
    return vkStr("")
  of "runProgram", "runJIT":
    # run another SEPL file in this process with a fresh interpreter,
    # like sepl.py's execute_file(restore_cwd=True) / jit_execute_file
    let target = absolutePath(toText(arg(0)))
    if not fileExists(target):
      raise seplError("Cannot run '" & toText(arg(0)) &
                      "': the file does not exist", line)
    let prevCwd = getCurrentDir()
    try:
      setCurrentDir(splitFile(target).dir)
      let src = readFile(target)
      let prog = parseProgram(src)
      var child = SeplInterpreter()
      child.scriptDir = splitFile(target).dir
      child.stdoutFn = interp.stdoutFn
      child.stdinFn = interp.stdinFn
      for node in prog:
        child.execute(node, child.globals)
    finally:
      try: setCurrentDir(prevCwd)
      except CatchableError: discard
    return vkStr("")
  of "getEnvironment":
    return vkStr(getEnv(toText(arg(0))))
  of "listDirectory":
    var path = toText(arg(0))
    if path.len == 0: path = "."
    var names: seq[string] = @[]
    for kind, entry in walkDir(path):
      names.add(entry.lastPathPart)
    names.sort()
    var items: seq[SeplValue] = @[]
    for n in names: items.add(vkStr(n))
    return newList(items)
  of "lineAt":
    # 1-based line number of the character at 0-based position pos
    let s = toText(arg(0))
    let pos = int(arg(1).asFloat())
    let upto = clamp(pos, 0, s.len)
    return vkInt(s[0 ..< upto].count('\n') + 1)
  of "openInBrowser":
    let url = toText(arg(0))
    when defined(windows):
      # rundll32 avoids cmd.exe quoting problems with embedded quotes
      discard startProcess("rundll32.exe", "",
                           ["url.dll,FileProtocolHandler", url])
    elif defined(macosx):
      discard startProcess("open", "", [url])
    else:
      try:
        discard startProcess("xdg-open", "", [url])
      except CatchableError:
        discard
    return vkStr("")
  of "runProgramSilent":
    let target = absolutePath(toText(arg(0)))
    if not fileExists(target):
      raise seplError("Cannot run '" & toText(arg(0)) &
                      "': the file does not exist", line)
    let dir = splitFile(target).dir
    # CREATE_NO_WINDOW on Windows (like sepl.py's _launch_silent),
    # a new session on POSIX
    discard startProcess(getAppFilename(), dir, [target],
                         options = {poDaemon})
    return vkStr("")
  of "randomInteger":
    let lo = int(arg(0).asFloat())
    let hi = int(arg(1).asFloat())
    return vkInt(rand(lo..hi))
  of "randomDecimal":
    return vkFloat(rand(0.0..1.0))
  of "randomFrom":
    let a = arg(0)
    if a.kind != vkList or a.l[].len == 0:
      raise seplError("randomFrom expects a list with items", line)
    return a.l[rand(0..<a.l[].len)]
  else:
    raise seplError("The task `" & name & "` has not been defined.", line,
                    "Check the task name is spelled correctly", "E2001")
