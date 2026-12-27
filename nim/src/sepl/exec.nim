## Included after interp.nim: they are mutually recursive.
include interp
import sepl/parser
include sepl/guiexec


# ---------------------------------------------------------------------------
# tasks, classes, modules

proc callTask*(interp: SeplInterpreter, task: TaskDef,
               args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
               line: int): SeplValue =
  var local = initOrderedTable[string, SeplValue]()
  let nparams = task.params.len
  if args.len > nparams:
    raise seplError("Too many arguments: expected at most " & $nparams &
                    ", got " & $args.len, line)
  var i = 0
  for p in task.params:
    if i < args.len:
      local[p.name] = args[i]
      inc i
    elif p.default != nil:
      local[p.name] = interp.eval(p.default, local)
  for pair in kwargs:
    var found = false
    for p in task.params:
      if p.name == pair[0]:
        local[p.name] = pair[1]
        found = true
    if not found:
      raise seplError("Unknown parameter '" & pair[0] & "'", line)
  for p in task.params:
    if not local.hasKey(p.name):
      raise seplError("Missing argument for parameter '" & p.name & "'", line)
  try:
    for n in task.body:
      interp.execute(n, local)
  except ReturnSignal as r:
    return r.val
  return vkNullValue()

proc callTaskByName*(interp: SeplInterpreter, name: string,
                     args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
                     line: int, moduleName: Option[string]): SeplValue =
  if moduleName.isSome:
    let modu = interp.modules[moduleName.get()]
    if modu.tasks.hasKey(name):
      return interp.callTask(modu.tasks[name], args, kwargs, line)
    raise seplError("Task '" & name & "' not found in module '" &
                    moduleName.get() & "'", line)
  if interp.tasks.hasKey(name):
    return interp.callTask(interp.tasks[name], args, kwargs, line)
  raise seplError("The task `" & name & "` has not been defined.", line,
                  "Check the task name is spelled correctly", "E2001")

proc callMethodByName*(interp: SeplInterpreter, obj: SeplValue, method_name: string,
                args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
                line: int): SeplValue =
  var cls: ClassDef = nil
  if interp.classes.hasKey(obj.o.className):
    cls = interp.classes[obj.o.className]
  else:
    raise seplError("Method '" & method_name & "' not found on object '" &
                    obj.o.className & "'", line)
  var task: TaskDef = nil
  var cur: ClassDef = cls
  while cur != nil and task == nil:
    for m in cur.methods:
      if m.name == method_name:
        task = m
        break
    if task == nil and cur.parent.len > 0 and interp.classes.hasKey(cur.parent):
      cur = interp.classes[cur.parent]
    else:
      cur = nil
  if task == nil:
    raise seplError("Method '" & method_name & "' not found on object '" &
                    obj.o.className & "'", line)
  var local = initOrderedTable[string, SeplValue]()
  for k, v in obj.o.fields:
    local[k] = v
  var i = 0
  for p in task.params:
    if i < args.len:
      local[p.name] = args[i]
      inc i
    elif p.default != nil:
      local[p.name] = interp.eval(p.default, local)
  for pair in kwargs:
    local[pair[0]] = pair[1]
  for p in task.params:
    if not local.hasKey(p.name):
      raise seplError("Missing argument for parameter '" & p.name & "'", line)
  try:
    for n in task.body:
      interp.execute(n, local)
  except ReturnSignal as r:
    for k, v in local:
      if obj.o.fields.hasKey(k):
        obj.o.fields[k] = v
    return r.val
  for k, v in local:
    if obj.o.fields.hasKey(k):
      obj.o.fields[k] = v
  return vkNullValue()

proc newObject*(interp: SeplInterpreter, cls: ClassDef,
                args: seq[SeplValue], kwargs: seq[(string, SeplValue)],
                line: int): SeplValue =
  var chain: seq[ClassDef] = @[]
  var cur: ClassDef = cls
  while cur != nil:
    chain.insert(cur, 0)
    if cur.parent.len > 0 and interp.classes.hasKey(cur.parent):
      cur = interp.classes[cur.parent]
    else:
      cur = nil
  var props = initOrderedTable[string, SeplValue]()
  for c in chain:
    for p in c.properties:
      props[p] = vkNullValue()
  let obj = SeplValue(kind: vkObject,
                      o: SeplObject(className: cls.name, fields: props))
  for c in chain:
    if c.constructor != nil:
      var local = initOrderedTable[string, SeplValue]()
      for k, v in obj.o.fields:
        local[k] = v
      let ctor = c.constructor
      var i = 0
      for p in ctor.params:
        if i < args.len:
          local[p.name] = args[i]
          inc i
        elif p.default != nil:
          local[p.name] = interp.eval(p.default, local)
      for pair in kwargs:
        local[pair[0]] = pair[1]
      for k, v in obj.o.fields:
        if not local.hasKey(k):
          local[k] = v
      try:
        for n in ctor.body:
          interp.execute(n, local)
      except ReturnSignal:
        discard
      for k, v in local:
        if obj.o.fields.hasKey(k):
          obj.o.fields[k] = v
  return obj

# ---------------------------------------------------------------------------
# database (a small file-backed engine with the same surface as sepl.py's)

proc saveDb(h: DbHandle) =
  var j = newJObject()
  for tname, tbl in h.tables:
    var cols = newJArray()
    for c in tbl.columns:
      var co = newJObject()
      co["name"] = %c.name
      co["type"] = %c.colType
      co["primary"] = %c.primary
      cols.add(co)
    var rows = newJArray()
    for row in tbl.rows:
      var r = newJObject()
      for k, v in row:
        case v.kind
        of vkNull: r[k] = newJNull()
        of vkBool: r[k] = %v.b
        of vkInt: r[k] = %v.i
        of vkFloat: r[k] = %v.f
        of vkStr: r[k] = %v.s
        else: r[k] = %toText(v)
      rows.add(r)
    var t = newJObject()
    t["columns"] = cols
    t["rows"] = rows
    j[tname] = t
  writeFile(h.path, $j)

proc openDb*(path: string): DbHandle =
  let h = DbHandle(path: path)
  if fileExists(path):
    try:
      let j = parseFile(path)
      for tname, t in j:
        var tbl = value.DbTable(columns: @[], rows: @[])
        for c in t["columns"]:
          tbl.columns.add(value.DbColumn(name: c["name"].getStr(),
                                         colType: c["type"].getStr(),
                                         primary: c["primary"].getBool()))
        for r in t["rows"]:
          var row = initOrderedTable[string, SeplValue]()
          for k, v in r:
            case v.kind
            of JNull: row[k] = vkNullValue()
            of JBool: row[k] = vkBool(v.getBool())
            of JInt: row[k] = vkInt(v.getInt())
            of JFloat: row[k] = vkFloat(v.getFloat())
            of JString: row[k] = vkStr(v.getStr())
            else: discard
          tbl.rows.add(row)
        h.tables[tname] = tbl
    except CatchableError:
      discard
  h

proc saveDbChecked(h: DbHandle, line: int) =
  try:
    saveDb(h)
  except CatchableError:
    raise seplError("Cannot write the database file '" & h.path & "'", line)

proc evalCondInRow(interp: SeplInterpreter, cond: Node,
                   row: OrderedTable[string, SeplValue],
                   outer: OrderedTable[string, SeplValue]): bool =
  var rowEnv = initOrderedTable[string, SeplValue]()
  for k, v in outer:
    rowEnv[k] = v
  for k, v in row:
    rowEnv[k] = v
  return truthy(interp.eval(cond, rowEnv))

proc dbFind(interp: SeplInterpreter, h: DbHandle, table: string,
            cond: Node, env: OrderedTable[string, SeplValue],
            line: int): SeplValue =
  if not h.tables.hasKey(table):
    raise seplError("The database has no table '" & table & "'", line)
  var items: seq[SeplValue] = @[]
  for row in h.tables[table].rows:
    if cond == nil or interp.evalCondInRow(cond, row, env):
      var d = newDict()
      for k, v in row:
        d.d.entries[k] = v
      items.add(d)
  return newList(items)

proc dbSqlQuery(interp: SeplInterpreter, h: DbHandle, sql: string,
                params: seq[SeplValue], line: int): SeplValue =
  # supports: SELECT * FROM <table> [WHERE <col> <op> <?|literal>]
  let parts = sql.strip().split(Whitespace)
  if parts.len < 4 or parts[0].toUpperAscii() != "SELECT" or
      parts[1].toUpperAscii() != "*" or parts[2].toUpperAscii() != "FROM":
    raise seplError("Only 'SELECT * FROM <table> [WHERE ...]' is supported",
                    line)
  let table = parts[3].toLowerAscii()
  if not h.tables.hasKey(table):
    raise seplError("The database has no table '" & table & "'", line)
  var condCol = ""
  var condOp = ""
  var condParam = false
  var condLit: SeplValue = vkNullValue()
  if parts.len >= 6 and parts[4].toUpperAscii() == "WHERE":
    condCol = parts[5]
    if parts.len >= 7:
      condOp = parts[6]
    if parts.len >= 8:
      if parts[7] == "?":
        condParam = true
      else:
        let lit = parts[7].strip(chars = {'\''})
        try:
          if '.' in lit:
            condLit = vkFloat(parseFloat(lit))
          else:
            condLit = vkInt(parseInt(lit))
        except CatchableError:
          condLit = vkStr(lit)
  var items: seq[SeplValue] = @[]
  for row in h.tables[table].rows:
    var keep = true
    if condCol.len > 0:
      let cell = row.getOrDefault(condCol, vkNullValue())
      var needle: SeplValue = condLit
      if condParam and params.len > 0:
        needle = params[0]
      case condOp
      of "=": keep = sameValue(cell, needle)
      of "!=": keep = not sameValue(cell, needle)
      of ">", "<", ">=", "<=":
        let c = compareValues(cell, needle)
        if c == high(int):
          keep = false
        else:
          case condOp
          of ">": keep = c > 0
          of "<": keep = c < 0
          of ">=": keep = c >= 0
          else: keep = c <= 0
      else:
        raise seplError("Unsupported comparison '" & condOp & "' in the query",
                        line)
    if keep:
      var d = newDict()
      for k, v in row:
        d.d.entries[k] = v
      items.add(d)
  return newList(items)

# ---------------------------------------------------------------------------
# python-interop shim (native implementations instead of a Python process)

proc shimFunc(moduleName, fnName: string): SeplValue =
  var o = SeplObject(className: "__function__",
                     fields: initOrderedTable[string, SeplValue]())
  o.fields["__module__"] = vkStr(moduleName)
  o.fields["__name__"] = vkStr(fnName)
  SeplValue(kind: vkObject, o: o)

proc callNative(target: SeplValue, args: seq[SeplValue],
                kwargs: seq[(string, SeplValue)], line: int): SeplValue =
  let module = target.o.fields["__module__"].s
  let fn = target.o.fields["__name__"].s
  template arg(k: int): SeplValue = (if k < args.len: args[k] else: vkNullValue())
  case module
  of "math":
    case fn
    of "sqrt": return vkFloat(sqrt(arg(0).asFloat()))
    of "floor": return vkInt(int64(floor(arg(0).asFloat())))
    of "ceil": return vkInt(int64(ceil(arg(0).asFloat())))
    of "factorial":
      var r: int64 = 1
      for i in 2..int(arg(0).asFloat()): r *= i
      return vkInt(r)
    of "gcd":
      var x = abs(int(arg(0).asFloat()))
      var y = abs(int(arg(1).asFloat()))
      while y != 0:
        let t = x mod y
        x = y
        y = t
      return vkInt(x)
    of "fabs": return vkFloat(abs(arg(0).asFloat()))
    of "pow": return vkFloat(pow(arg(0).asFloat(), arg(1).asFloat()))
    else:
      raise seplError("module 'math' has no attribute '" & fn & "'", line)
  of "string":
    case fn
    of "capwords":
      var parts: seq[string] = @[]
      for w in arg(0).s.split(Whitespace):
        if w.len > 0:
          var r = toRunes(w)
          r[0] = toUpper(r[0])
          for j in 1..<r.len: r[j] = toLower(r[j])
          parts.add($r)
      return vkStr(parts.join(" "))
    else:
      raise seplError("module 'string' has no attribute '" & fn & "'", line)
  of "os":
    case fn
    of "getcwd": return vkStr(getCurrentDir())
    else:
      raise seplError("module 'os' has no attribute '" & fn & "'", line)
  of "datetime":
    case fn
    of "now":
      var props = initOrderedTable[string, SeplValue]()
      props["__data__"] = vkStr(now().format("yyyy-MM-dd'T'HH:mm:ss"))
      return SeplValue(kind: vkObject,
                       o: SeplObject(className: "datetime", fields: props))
    else:
      raise seplError("module 'datetime' has no attribute '" & fn & "'", line)
  else:
    raise seplError("Module '" & module & "' has no attribute '" & fn & "'",
                    line)

proc importPythonModule*(interp: SeplInterpreter, name: string,
                         line: int): SeplValue =
  ## The Nim runtime replaces Python interop with native equivalents.
  case name
  of "math":
    let m = SeplObject(className: "module", fields: initOrderedTable[string, SeplValue]())
    for fn in ["sqrt", "floor", "ceil", "factorial", "gcd", "fabs", "pow"]:
      m.fields[fn] = shimFunc("math", fn)
    m.fields["pi"] = vkFloat(PI)
    m.fields["e"] = vkFloat(E)
    return SeplValue(kind: vkObject, o: m)
  of "string":
    let m = SeplObject(className: "module", fields: initOrderedTable[string, SeplValue]())
    m.fields["capwords"] = shimFunc("string", "capwords")
    return SeplValue(kind: vkObject, o: m)
  of "os":
    let m = SeplObject(className: "module", fields: initOrderedTable[string, SeplValue]())
    m.fields["getcwd"] = shimFunc("os", "getcwd")
    return SeplValue(kind: vkObject, o: m)
  of "datetime":
    let inner = SeplObject(className: "module", fields: initOrderedTable[string, SeplValue]())
    inner.fields["now"] = shimFunc("datetime", "now")
    let m = SeplObject(className: "module", fields: initOrderedTable[string, SeplValue]())
    m.fields["datetime"] = SeplValue(kind: vkObject, o: inner)
    return SeplValue(kind: vkObject, o: m)
  else:
    raise seplError("Cannot import Python module '" & name & "': the Nim " &
                    "runtime provides native modules instead", line)

# ---------------------------------------------------------------------------
# statements

proc execute*(interp: SeplInterpreter, node: Node,
              env: var OrderedTable[string, SeplValue]) =
  if node of SayStmt:
    let s = SayStmt(node)
    var text = toText(interp.eval(s.value, env))
    var color = s.color
    if s.colorExpr != nil:
      let cv = interp.eval(s.colorExpr, env)
      color = toText(cv)
    let colors = {"black": "30", "red": "31", "green": "32", "yellow": "33",
                  "blue": "34", "magenta": "35", "cyan": "36", "white": "37",
                  "gray": "90", "brightred": "91", "brightgreen": "92",
                  "brightblue": "94", "brightyellow": "93",
                  "brightmagenta": "95", "brightcyan": "96",
                  "brightwhite": "97"}.toTable
    if color.len > 0:
      if not colors.hasKey(color):
        raise seplError("Unknown color '" & color & "'", node.line,
                        "Use a color name like \"red\" or \"blue\"")
      text = "\e[" & colors[color] & "m" & text & "\e[0m"
    if s.ending != nil:
      let e = toText(interp.eval(s.ending, env))
      stdout.write(text & e)
      flushFile(stdout)
    else:
      interp.stdoutFn(text)
    return
  if node of ClsStmt:
    stdout.write("\e[2J\e[H")
    flushFile(stdout)
    return
  if node of AssignStmt:
    let a = AssignStmt(node)
    if a.target of Identifier:
      let name = Identifier(a.target).name
      if interp.constants.contains(name):
        raise seplError("Cannot reassign constant '" & name & "'", node.line)
      let v = interp.eval(a.value, env)
      interp.assignVar(name, v, env)
      return
    if a.target of AttributeAccess:
      let t = AttributeAccess(a.target)
      let target = interp.eval(t.obj, env)
      let v = interp.eval(a.value, env)
      if target.kind == vkObject:
        target.o.fields[t.attr] = v
        return
      if target.kind == vkDict:
        target.d.entries[t.attr] = v
        return
      raise seplError("Cannot assign a property on this value", node.line)
    raise seplError("Cannot assign to this expression", node.line)
  if node of ConstantDefStmt:
    let c = ConstantDefStmt(node)
    let v = interp.eval(c.value, env)
    interp.constants.incl(c.name)
    env[c.name] = v
    return
  if node of TaskDef:
    let t = TaskDef(node)
    interp.tasks[t.name] = t
    return
  if node of ClassDef:
    let c = ClassDef(node)
    interp.classes[c.name] = c
    return
  if node of IfStmt:
    let i = IfStmt(node)
    for branch in i.branches:
      if truthy(interp.eval(branch[0], env)):
        for n in branch[1]:
          interp.execute(n, env)
        return
    for n in i.otherwise:
      interp.execute(n, env)
    return
  if node of RepeatTimesStmt:
    let r = RepeatTimesStmt(node)
    let count = int(interp.eval(r.count, env).asFloat())
    for i in 1..count:
      try:
        for n in r.body:
          interp.execute(n, env)
      except SkipSignal:
        continue
      except StopSignal:
        break
    return
  if node of RepeatWhileStmt:
    let r = RepeatWhileStmt(node)
    while true:
      if not truthy(interp.eval(r.cond, env)):
        break
      try:
        for n in r.body:
          interp.execute(n, env)
      except SkipSignal:
        continue
      except StopSignal:
        break
    return
  if node of RepeatUntilStmt:
    let r = RepeatUntilStmt(node)
    while true:
      if truthy(interp.eval(r.cond, env)):
        break
      try:
        for n in r.body:
          interp.execute(n, env)
      except SkipSignal:
        continue
      except StopSignal:
        break
    return
  if node of ForEachStmt:
    let f = ForEachStmt(node)
    let coll = interp.eval(f.coll, env)
    if coll.kind == vkList:
      for it in coll.l[]:
        env[f.varName] = it
        try:
          for n in f.body:
            interp.execute(n, env)
        except SkipSignal:
          continue
        except StopSignal:
          break
      return
    if coll.kind == vkDict:
      for k, v in coll.d.entries:
        env[f.varName] = vkStr(k)
        try:
          for n in f.body:
            interp.execute(n, env)
        except SkipSignal:
          continue
        except StopSignal:
          break
      return
    raise seplError("for each expects a list or a dictionary", node.line)
  if node of SkipStmt:
    var sk: SkipSignal
    new(sk)
    raise sk
  if node of StopLoopStmt:
    var st: StopSignal
    new(st)
    raise st
  if node of ReturnStmt:
    let r = ReturnStmt(node)
    var sig: ReturnSignal
    new(sig)
    if r.value != nil:
      sig.val = interp.eval(r.value, env)
    else:
      sig.val = vkNullValue()
    raise sig
  if node of CallStmt:
    discard interp.evalCall(CallStmt(node).call, env)
    return
  if node of ListAddStmt:
    let a = ListAddStmt(node)
    let v = interp.eval(a.value, env)
    if interp.globals.hasKey(a.target):
      if interp.globals[a.target].kind != vkList:
        raise seplError("'" & a.target & "' is not a list", node.line)
      interp.globals[a.target].l[].add(v)
    elif env.hasKey(a.target):
      if env[a.target].kind != vkList:
        raise seplError("'" & a.target & "' is not a list", node.line)
      env[a.target].l[].add(v)
    else:
      raise seplError("The list '" & a.target & "' has not been defined.",
                      node.line)
    return
  if node of ListClearStmt:
    let t = ListClearStmt(node).target
    let container = interp.lookupVar(t, env, node.line)
    if container.kind != vkList:
      raise seplError("'" & t & "' is not a list", node.line)
    container.l[].setLen(0)
    return
  if node of ListSortStmt:
    let t = ListSortStmt(node).target
    let container = interp.lookupVar(t, env, node.line)
    if container.kind != vkList:
      raise seplError("'" & t & "' is not a list", node.line)
    for it in container.l[]:
      if it.kind notin {vkInt, vkFloat, vkStr}:
        raise seplError("Cannot sort these values", node.line)
    if ListSortStmt(node).reverse:
      container.l[].sort() do (x, y: SeplValue) -> int: -compareValues(x, y)
    else:
      container.l[].sort() do (x, y: SeplValue) -> int: compareValues(x, y)
    return
  if node of ListRemoveStmt:
    let a = ListRemoveStmt(node)
    let v = interp.eval(a.value, env)
    let container = interp.lookupVar(a.target, env, node.line)
    if container.kind != vkList:
      raise seplError("'" & a.target & "' is not a list", node.line)
    for i, it in container.l[]:
      if sameValue(it, v):
        container.l[].delete(i)
        return
    raise seplError("'" & toText(v) & "' is not in the list", node.line)
  if node of SetItemStmt:
    let a = SetItemStmt(node)
    let container = interp.lookupVar(a.list, env, node.line)
    if container.kind != vkList:
      raise seplError("'" & a.list & "' is not a list", node.line)
    let idx = int(interp.eval(a.idx, env).asFloat())
    if idx < 1 or idx > container.l[].len:
      raise seplError("Item " & $idx & " is out of range (list has " &
                      $container.l[].len & " items)", node.line)
    container.l[idx - 1] = interp.eval(a.value, env)
    return
  if node of SetDictEntryStmt:
    let a = SetDictEntryStmt(node)
    let container = interp.lookupVar(a.dict, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & a.dict & "' is not a dictionary", node.line)
    let k = interp.eval(a.key, env)
    container.d.entries[keyOf(k, interp)] = interp.eval(a.value, env)
    return
  if node of DictAddEntryStmt:
    let a = DictAddEntryStmt(node)
    let container = interp.lookupVar(a.target, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & a.target & "' is not a dictionary", node.line)
    let k = interp.eval(a.key, env)
    container.d.entries[keyOf(k, interp)] = interp.eval(a.value, env)
    return
  if node of DictRemoveStmt:
    let a = DictRemoveStmt(node)
    let container = interp.lookupVar(a.target, env, node.line)
    if container.kind != vkDict:
      raise seplError("'" & a.target & "' is not a dictionary", node.line)
    let k = interp.eval(a.key, env)
    container.d.entries.del(keyOf(k, interp))
    return
  if node of WriteFileStmt:
    let a = WriteFileStmt(node)
    let v = interp.eval(a.value, env)
    let path = toText(interp.eval(a.path, env))
    try:
      if a.appendMode:
        let f = open(path, fmAppend)
        f.write(toText(v))
        f.close()
      else:
        writeFile(path, toText(v))
    except CatchableError:
      raise seplError("Cannot write the file '" & path & "'", node.line)
    return
  if node of DeleteFileStmt:
    try:
      removeFile(toText(interp.eval(DeleteFileStmt(node).path, env)))
    except CatchableError:
      discard
    return
  if node of MakeDirStmt:
    createDir(toText(interp.eval(MakeDirStmt(node).path, env)))
    return
  if node of RemoveDirStmt:
    try:
      removeDir(toText(interp.eval(RemoveDirStmt(node).path, env)))
    except CatchableError:
      discard
    return
  if node of CopyFileStmt:
    let a = CopyFileStmt(node)
    copyFile(toText(interp.eval(a.src, env)), toText(interp.eval(a.dst, env)))
    return
  if node of MoveFileStmt:
    let a = MoveFileStmt(node)
    moveFile(toText(interp.eval(a.src, env)), toText(interp.eval(a.dst, env)))
    return
  if node of SetCurrentDirStmt:
    setCurrentDir(toText(interp.eval(SetCurrentDirStmt(node).path, env)))
    return
  if node of ImportModuleStmt:
    let a = ImportModuleStmt(node)
    let modu = interp.importPythonModule(a.name, node.line)
    let key = if a.alias.len > 0: a.alias else: a.name
    interp.assignVar(key, modu, env)
    return
  if node of FromImportStmt:
    let a = FromImportStmt(node)
    let modu = interp.importPythonModule(a.module, node.line)
    for nameAlias in a.names:
      let n = nameAlias[0]
      let alias = nameAlias[1]
      if n == "*":
        for k, v in modu.o.fields:
          if k notin ["__module__", "__name__"]:
            env[k] = v
        continue
      if not modu.o.fields.hasKey(n):
        raise seplError("Cannot import name '" & n & "' from '" & a.module & "'",
                        node.line)
      interp.assignVar(if alias.len > 0: alias else: n, modu.o.fields[n], env)
    return
  if node of UseModuleStmt:
    let a = UseModuleStmt(node)
    let path = joinPath(interp.scriptDir, a.name & ".se")
    if not fileExists(path):
      raise seplError("Cannot find the module file '" & a.name & ".se'",
                      node.line)
    let src = readFile(path)
    let body = parseProgram(src)
    let modu = SeplModuleRuntime(name: a.name)
    var modEnv = initOrderedTable[string, SeplValue]()
    for n in body:
      if n of TaskDef:
        modu.tasks[TaskDef(n).name] = TaskDef(n)
      elif n of AssignStmt:
        let asg = AssignStmt(n)
        if asg.target of Identifier:
          modEnv[Identifier(asg.target).name] = interp.eval(asg.value, modEnv)
    interp.modules[a.name] = modu
    return
  if node of TryStmt:
    let t = TryStmt(node)
    try:
      for n in t.body:
        interp.execute(n, env)
    except SeplError as e:
      if t.handlerVar.len > 0:
        env[t.handlerVar] = vkStr(e.msg)
      for n in t.handler:
        interp.execute(n, env)
    return
  if node of RaiseStmt:
    let msg = toText(interp.eval(RaiseStmt(node).msg, env))
    raise seplError(msg, node.line)
  if node of WaitStmt:
    sleep(int(interp.eval(WaitStmt(node).seconds, env).asFloat() * 1000))
    return
  if node of ExitStmt:
    let e = ExitStmt(node)
    let code = if e.code != nil: int(interp.eval(e.code, env).asFloat()) else: 0
    quit(code)
  if node of SetAttrStmt:
    let a = SetAttrStmt(node)
    let target = interp.lookupVar(a.obj, env, node.line)
    let v = interp.eval(a.value, env)
    if target.kind == vkObject:
      target.o.fields[a.attr] = v
      return
    if target.kind == vkDict:
      target.d.entries[a.attr] = v
      return
    raise seplError("Cannot assign a property on this value", node.line)
  # ---- GUI statements: the Nim runtime has no window system yet ----
  if node of CreateObjectStmt:
    let a = CreateObjectStmt(node)
    if not interp.classes.hasKey(a.clsName):
      raise seplError("Unknown class '" & a.clsName & "'", node.line)
    var args: seq[SeplValue] = @[]
    for x in a.args:
      args.add(interp.eval(x, env))
    var kwargs: seq[(string, SeplValue)] = @[]
    for kp in a.kwargs:
      kwargs.add((kp[0], interp.eval(kp[1], env)))
    let obj = interp.newObject(interp.classes[a.clsName], args, kwargs,
                               node.line)
    interp.assignVar(a.varName, obj, env)
    return
  if node of ProgramNode:
    let pn = ProgramNode(node)
    for n in pn.body:
      interp.execute(n, env)
    return
  if node of ModuleDef:
    let md = ModuleDef(node)
    let modu = SeplModuleRuntime(name: md.name)
    interp.modules[md.name] = modu
    for n in md.body:
      if n of TaskDef:
        modu.tasks[TaskDef(n).name] = TaskDef(n)
    return
  if node of CreateWindowStmt or node of GuiStmt or node of WhenStmt or
      node of BindStmt or node of RunEventLoopStmt or node of EditorEditOpStmt or
      node of EditorSelectRangeStmt or node of GoToLineStmt or
      node of ShowWindowStmt or node of CloseWindowStmt or
      node of SetWindowPropStmt or node of SetControlPropStmt or
      node of SetWidgetFontStmt or node of SetWidgetColourStmt or
      node of SetStatusFieldStmt or node of SetWindowLayoutStmt or
      node of AutofitStmt or node of CenterWindowStmt or
      node of CancelCloseStmt or node of RemoveTabStmt or
      node of CopyToClipboardStmt or node of TimerStmt:
    when defined(windows):
      if execGuiStmt(interp, node, env):
        return
    else:
      if gui.webActive():
        if execGuiStmt(interp, node, env):
          return
        raise seplError("Unknown GUI statement", node.line)
    raise seplError("GUI features are not available in the Nim runtime yet",
                    node.line)
  # ---- database ----
  if node of OpenDatabaseStmt:
    let a = OpenDatabaseStmt(node)
    let path = toText(interp.eval(a.path, env))
    let h = openDb(path)
    let key = if a.varName.len > 0: a.varName else: "database"
    interp.assignVar(key, dbValue(h), env)
    return
  if node of CloseDatabaseStmt:
    let a = CloseDatabaseStmt(node)
    let h = interp.lookupVar(a.name, env, node.line).dbOf()
    if h != nil:
      h.saveDbChecked(node.line)
    return
  if node of CreateTableStmt:
    let a = CreateTableStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    var newTbl: value.DbTable
    newTbl.columns = a.columns
    newTbl.rows = @[]
    h.tables[a.name.toLowerAscii()] = newTbl
    h.saveDbChecked(node.line)
    return
  if node of DbInsertStmt:
    let a = DbInsertStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    let tname = a.table.toLowerAscii()
    if not h.tables.hasKey(tname):
      raise seplError("The database has no table '" & tname & "'", node.line)
    var row: OrderedTable[string, SeplValue] = initOrderedTable[string, SeplValue]()
    for fp in a.fields:
      row[fp[0]] = interp.eval(fp[1], env)
    for fp in a.blockFields:
      row[fp[0]] = interp.eval(fp[1], env)
    h.tables[tname].rows.add(row)
    h.saveDbChecked(node.line)
    return
  if node of DbQueryStmt:
    let a = DbQueryStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    let sql = toText(interp.eval(a.sql, env))
    var params: seq[SeplValue] = @[]
    if a.params != nil:
      let pv = interp.eval(a.params, env)
      if pv.kind == vkList:
        for it in pv.l[]: params.add(it)
    interp.globals["queryResult"] =
      interp.dbSqlQuery(h, sql, params, node.line)
    return
  if node of DbFindStmt:
    let a = DbFindStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    interp.globals["queryResult"] =
      interp.dbFind(h, a.table.toLowerAscii(), a.cond, env, node.line)
    return
  if node of DbUpdateStmt:
    let a = DbUpdateStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    let tname = a.table.toLowerAscii()
    if not h.tables.hasKey(tname):
      raise seplError("The database has no table '" & tname & "'", node.line)
    for i in 0..<h.tables[tname].rows.len:
      var row = h.tables[tname].rows[i]
      var match = a.updateAll
      if a.cond != nil:
        match = interp.evalCondInRow(a.cond, row, env)
      if match:
        for setPair in a.sets:
          var rowEnv = initOrderedTable[string, SeplValue]()
          for k, v in env: rowEnv[k] = v
          for k, v in row: rowEnv[k] = v
          row[setPair[0]] = interp.eval(setPair[1], rowEnv)
        h.tables[tname].rows[i] = row
    h.saveDbChecked(node.line)
    return
  if node of DbDeleteStmt:
    let a = DbDeleteStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    let tname = a.table.toLowerAscii()
    if not h.tables.hasKey(tname):
      raise seplError("The database has no table '" & tname & "'", node.line)
    var keep: seq[OrderedTable[string, SeplValue]] = @[]
    for row in h.tables[tname].rows:
      if a.cond != nil and interp.evalCondInRow(a.cond, row, env):
        continue
      keep.add(row)
    h.tables[tname].rows = keep
    h.saveDbChecked(node.line)
    return
  if node of AddDbColumnStmt:
    let a = AddDbColumnStmt(node)
    let h = interp.lookupVar(a.dbVar, env, node.line).dbOf()
    if h == nil:
      raise seplError("'" & a.dbVar & "' is not a database", node.line)
    let tname = a.table.toLowerAscii()
    if not h.tables.hasKey(tname):
      raise seplError("The database has no table '" & tname & "'", node.line)
    h.tables[tname].columns.add(a.col)
    h.dirty = true
    h.saveDbChecked(node.line)
    return
  if node of Expr and node of CallExpr:
    discard interp.eval(node, env)
    return
  raise seplError("This statement is not supported by the Nim runtime yet",
                  node.line)
