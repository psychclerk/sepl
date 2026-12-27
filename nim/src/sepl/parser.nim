## SEPL recursive-descent parser — mirrors sepl.py's Parser.
import std/strutils
import lexer, ast, value

type
  Parser* = object
    toks*: seq[Token]
    pos*: int

proc peek*(p: Parser, ahead = 0): Token =
  let idx = p.pos + ahead
  if idx < p.toks.len: p.toks[idx] else: p.toks[^1]

proc advance*(p: var Parser): Token =
  result = p.peek()
  if p.pos < p.toks.len - 1:
    inc p.pos

proc matchKeyword*(p: Parser, words: varargs[string]): bool =
  for i, w in words:
    let t = p.peek(i)
    if t.kind notin {tkKeyword, tkIdent}: return false
    if t.text.toLowerAscii() != w.toLowerAscii(): return false
  true

proc consumeKeyword*(p: var Parser, words: varargs[string]) =
  for w in words:
    let t = p.peek()
    if t.kind notin {tkKeyword, tkIdent} or t.text.toLowerAscii() != w.toLowerAscii():
      let e = newParseError("Expected '" & w & "'", t.line, t.raw,
                            "Check the statement's wording")
      raise e
    discard p.advance()

proc expect*(p: var Parser, kind: TokKind, what = ""): Token =
  let t = p.peek()
  if t.kind != kind:
    raise newParseError("Expected " & (if what.len > 0: what else: $kind) &
                        ", got '" & t.raw & "'", t.line, t.raw)
  p.advance()

proc expectOp*(p: var Parser, op: string): Token =
  let t = p.peek()
  if t.text != op or (op.len == 1 and op[0] in "()[]{}," and t.kind != tkOp):
    if t.kind notin {tkOp, tkPunct} or t.text != op:
      raise newParseError("Expected '" & op & "'", t.line, t.raw)
  p.advance()

proc expectPunct*(p: var Parser, ch: string): Token =
  let t = p.peek()
  if t.kind != tkPunct or t.text != ch:
    raise newParseError("Expected '" & ch & "'", t.line, t.raw)
  p.advance()

proc expectName*(p: var Parser): Token =
  let t = p.peek()
  if t.kind notin {tkIdent, tkKeyword}:
    raise newParseError("Expected a name, got '" & t.raw & "'", t.line, t.raw,
                        "Names are lowerCamelCase words")
  p.advance()

proc newParser*(toks: seq[Token]): Parser =
  Parser(toks: toks, pos: 0)

proc parseStatement*(p: var Parser): Node
proc parseBlock*(p: var Parser): seq[Node]
proc parseExpression*(p: var Parser): Node

proc parseCallArguments(p: var Parser): (seq[Node], seq[(string, Node)]) =
  var args: seq[Node] = @[]
  var kwargs: seq[(string, Node)] = @[]
  discard p.expectOp("(")
  if not (p.peek().kind in {tkOp, tkPunct} and p.peek().text == ")"):
    while true:
      if p.peek().kind in {tkIdent, tkKeyword} and
          p.peek(1).kind in {tkOp, tkPunct} and
          p.peek(1).text == "=" and
          not (p.peek(2).kind in {tkOp, tkPunct} and p.peek(2).text == "="):
        let name = p.advance().text
        discard p.advance()  # '='
        kwargs.add((name, p.parseExpression()))
      else:
        args.add(p.parseExpression())
      if p.peek().kind in {tkOp, tkPunct} and
          p.peek().text in [",", ")"]:
        if p.peek().text == ",":
          discard p.advance()
          continue
        break
      else:
        break
  discard p.expectOp(")")
  (args, kwargs)

# ---- expressions -----------------------------------------------------------

proc parsePrimary(p: var Parser): Node

proc parsePostfix(p: var Parser): Node =
  var expr = p.parsePrimary()
  while p.peek().kind == tkPunct and p.peek().text == ".":
    discard p.advance()
    let attr = p.expectName().text
    if p.peek().kind in {tkOp, tkPunct} and p.peek().text == "(":
      let (args, kwargs) = p.parseCallArguments()
      expr = MethodCall(line: expr.line, obj: expr, name: attr,
                        args: args, kwargs: kwargs)
    else:
      expr = AttributeAccess(line: expr.line, obj: expr, attr: attr)
  return expr

proc parseUnary(p: var Parser): Node =
  if p.peek().kind == tkOp and p.peek().text == "-":
    let t = p.advance()
    let operand = p.parseUnary()
    return UnaryOp(line: t.line, op: "-", operand: operand)
  return p.parsePostfix()

proc parsePower(p: var Parser): Node =
  let left = p.parseUnary()
  if p.peek().kind == tkOp and p.peek().text == "^":
    let t = p.advance()
    let right = p.parsePower()
    return BinOp(line: t.line, op: "^", left: left, right: right)
  return left

proc parseMultiplicative(p: var Parser): Node =
  var left = p.parsePower()
  while p.peek().kind == tkOp and p.peek().text in ["*", "/", "%"]:
    let t = p.advance()
    let right = p.parsePower()
    left = BinOp(line: t.line, op: t.text, left: left, right: right)
  return left

proc parseAdditive(p: var Parser): Node =
  var left = p.parseMultiplicative()
  while p.peek().kind == tkOp and p.peek().text in ["+", "-"]:
    let t = p.advance()
    let right = p.parseMultiplicative()
    left = BinOp(line: t.line, op: t.text, left: left, right: right)
  return left

proc parseComparison(p: var Parser): Node =
  var left = p.parseAdditive()
  while true:
    let t = p.peek()
    if t.kind == tkOp and t.text in ["==", "!=", ">", "<", ">=", "<="]:
      discard p.advance()
      let right = p.parseAdditive()
      left = BinOp(line: t.line, op: t.text, left: left, right: right)
    elif t.kind == tkKeyword and t.text == "contains":
      discard p.advance()
      let right = p.parseAdditive()
      if left of Identifier:
        left = DictContains(line: t.line, key: right,
                            varName: Identifier(left).name)
      else:
        left = BinOp(line: t.line, op: "contains", left: left, right: right)
    elif t.kind == tkKeyword and t.text == "has" and
        p.peek(1).kind == tkKeyword and p.peek(1).text == "key":
      discard p.advance()
      discard p.advance()
      let right = p.parseAdditive()
      if left of Identifier:
        left = DictHasKey(line: t.line, key: right,
                          varName: Identifier(left).name)
      else:
        left = BinOp(line: t.line, op: "hasKey", left: left, right: right)
    else:
      break
  return left

proc parseNot(p: var Parser): Node =
  if p.matchKeyword("not"):
    let t = p.advance()
    let operand = p.parseNot()
    return UnaryOp(line: t.line, op: "not", operand: operand)
  return p.parseComparison()

proc parseAnd(p: var Parser): Node =
  var left = p.parseNot()
  while p.matchKeyword("and"):
    let t = p.advance()
    let right = p.parseNot()
    left = BinOp(line: t.line, op: "and", left: left, right: right)
  return left

proc parseOr(p: var Parser): Node =
  var left = p.parseAnd()
  while p.matchKeyword("or"):
    let t = p.advance()
    let right = p.parseAnd()
    left = BinOp(line: t.line, op: "or", left: left, right: right)
  return left

proc parseExpression*(p: var Parser): Node =
  p.parseOr()

proc litNode(line: int, v: SeplValue): Node = Literal(line: line, val: v)

proc parsePrimary(p: var Parser): Node =
  let t = p.peek()
  let line = t.line
  # keyword-named stdlib functions: contains(...), first(...), last(...)
  if t.kind == tkKeyword and p.peek(1).kind in {tkOp, tkPunct} and p.peek(1).text == "(":
    let name = p.advance().text
    let (args, kwargs) = p.parseCallArguments()
    return CallExpr(line: line, name: name, args: args, kwargs: kwargs)
  if t.kind == tkNumber:
    discard p.advance()
    if t.isInt:
      try:
        return litNode(line, vkInt(parseInt(t.text)))
      except CatchableError:
        # doesn't fit int64: keep as float (comparison still works)
        return litNode(line, vkFloat(t.num))
    return litNode(line, vkFloat(t.num))
  if t.kind == tkString:
    # "key" from dictName — dict access
    if p.peek(1).kind in {tkKeyword, tkIdent} and p.peek(1).text == "from":
      let key = p.advance().text
      discard p.advance()  # from
      let dvar = p.expect(tkIdent, "dictionary name").text
      return DictGet(line: line, key: litNode(line, vkStr(key)), varName: dvar)
    discard p.advance()
    return litNode(line, vkStr(t.text))
  if t.kind == tkKeyword and t.text in ["true", "false", "nothing"]:
    discard p.advance()
    case t.text
    of "true": return litNode(line, vkBool(true))
    of "false": return litNode(line, vkBool(false))
    else: return litNode(line, vkNullValue())
  if t.kind == tkPunct and t.text == "[":
    discard p.advance()
    var items: seq[Node] = @[]
    if not (p.peek().kind == tkPunct and p.peek().text == "]"):
      while true:
        items.add(p.parseExpression())
        if p.peek().kind == tkPunct and p.peek().text == ",":
          discard p.advance()
        else:
          break
    discard p.expectPunct("]")
    return ListLiteral(line: line, items: items)
  if t.kind == tkPunct and t.text == "{":
    discard p.advance()
    var items: seq[DictEntry] = @[]
    if not (p.peek().kind == tkPunct and p.peek().text == "}"):
      while true:
        let k = p.parseExpression()
        discard p.expectOp(":")
        let v = p.parseExpression()
        items.add(DictEntry(key: k, val: v))
        if p.peek().kind == tkPunct and p.peek().text == ",":
          discard p.advance()
        else:
          break
    discard p.expectPunct("}")
    return DictLiteral(line: line, items: items)
  if t.kind in {tkOp, tkPunct} and t.text == "(":
    discard p.advance()
    let e = p.parseExpression()
    discard p.expectOp(")")
    return e
  if t.kind == tkKeyword and t.text == "convert":
    discard p.advance()
    let v = p.parsePrimary()
    p.consumeKeyword("to")
    let ttype = p.advance().text
    return Convert(line: line, val: v, ttype: ttype)
  if t.kind == tkKeyword and t.text == "read":
    discard p.advance()
    p.consumeKeyword("the", "file")
    let path = p.parseExpression()
    return FileRead(line: line, path: path)
  if t.kind == tkKeyword and t.text == "ask":
    if p.matchKeyword("ask", "a", "question", "saying"):
      p.consumeKeyword("ask", "a", "question", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "for", "text", "saying"):
      p.consumeKeyword("ask", "for", "text", "saying")
      return InputDialog(line: line, prompt: p.parseExpression(), ttype: "text")
    if p.matchKeyword("ask", "for", "a", "number", "saying"):
      p.consumeKeyword("ask", "for", "a", "number", "saying")
      return InputDialog(line: line, prompt: p.parseExpression(), ttype: "number")
    if p.matchKeyword("ask", "for", "password", "saying"):
      p.consumeKeyword("ask", "for", "password", "saying")
      return InputDialog(line: line, prompt: p.parseExpression(), ttype: "password")
    if p.matchKeyword("ask", "retry", "cancel", "saying"):
      p.consumeKeyword("ask", "retry", "cancel", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "warning", "saying"):
      p.consumeKeyword("ask", "warning", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "error", "saying"):
      p.consumeKeyword("ask", "error", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "information", "saying"):
      p.consumeKeyword("ask", "information", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "for", "long", "text", "saying"):
      p.consumeKeyword("ask", "for", "long", "text", "saying")
      return InputDialog(line: line, prompt: p.parseExpression(), ttype: "text")
    if p.matchKeyword("ask", "from", "choices"):
      p.consumeKeyword("ask", "from", "choices")
      discard p.parseExpression()
      if p.matchKeyword("saying"):
        p.consumeKeyword("saying")
        discard p.parseExpression()
      return QuestionDialog(line: line, prompt: litNode(line, vkStr("")))
    if p.matchKeyword("ask", "ok", "cancel", "saying"):
      p.consumeKeyword("ask", "ok", "cancel", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    if p.matchKeyword("ask", "yes", "no", "cancel", "saying"):
      p.consumeKeyword("ask", "yes", "no", "cancel", "saying")
      return QuestionDialog(line: line, prompt: p.parseExpression())
    # statement-console forms and bare prompt fall through to the caller
    if p.matchKeyword("ask", "for", "a", "number", "called"):
      p.consumeKeyword("ask", "for", "a", "number", "called")
      let name = p.expectName().text
      return InputDialog(line: line, prompt: litNode(line, vkStr("")),
                         ttype: "number", target: name)
    if p.matchKeyword("ask", "for", "text", "called"):
      p.consumeKeyword("ask", "for", "text", "called")
      let name = p.expectName().text
      return InputDialog(line: line, prompt: litNode(line, vkStr("")),
                         ttype: "text", target: name)
    if p.matchKeyword("ask", "for", "a", "boolean", "called"):
      p.consumeKeyword("ask", "for", "a", "boolean", "called")
      let name = p.expectName().text
      return InputDialog(line: line, prompt: litNode(line, vkStr("")),
                         ttype: "boolean", target: name)
    discard p.advance()
    let prompt = p.parseExpression()
    return InputDialog(line: line, prompt: prompt, ttype: "text")
  if t.kind == tkKeyword and t.text == "the" and
      p.peek(1).text == "menu" and p.peek(2).text == "item" and
      p.peek(3).text == "text":
    discard p.advance()
    p.consumeKeyword("menu", "item", "text")
    return MenuLabelText(line: line)
  if t.kind == tkKeyword and t.text == "the" and
      p.peek(1).kind in {tkKeyword, tkIdent} and p.peek(1).text == "file":
    let w3 = p.peek(3)
    if w3.kind in {tkKeyword, tkIdent} and w3.text in ["open", "save", "choose"]:
      # the file to open / save — file dialogs
      discard p.advance()
      discard p.advance()
      discard p.advance()
      discard p.advance()
      if w3.text == "open":
        return FileDialogExpr(line: line, dkind: "open")
      return FileDialogExpr(line: line, dkind: "save")
    discard p.advance()
    discard p.advance()
    let path = p.parseExpression()
    p.consumeKeyword("exists")
    return FileExists(line: line, path: path)
  if t.kind == tkKeyword and t.text == "first" and
      p.peek(1).text == "item" and p.peek(2).text == "in":
    discard p.advance()
    p.consumeKeyword("item", "in")
    let target = p.parsePrimary()
    return ListFirst(line: line, target: target)
  if t.kind == tkKeyword and t.text == "last" and
      p.peek(1).text == "item" and p.peek(2).text == "in":
    discard p.advance()
    p.consumeKeyword("item", "in")
    let target = p.parsePrimary()
    return ListLast(line: line, target: target)
  if t.kind == tkIdent and t.text.toLowerAscii() == "item":
    # item <expr> in <ident> — list access; else a plain identifier
    let save = p.pos
    discard p.advance()
    try:
      let idx = p.parseExpression()
      if p.matchKeyword("in"):
        p.consumeKeyword("in")
        let v = p.expectName().text
        return ListAccess(line: line, varName: v, idx: idx)
    except SeplParseError:
      p.pos = save
    p.pos = save
    discard p.advance()
    return Identifier(line: line, name: "item")
  if t.kind == tkKeyword and t.text == "number" and p.peek(1).text == "of":
    discard p.advance()
    p.consumeKeyword("of")
    if p.peek().kind in {tkIdent, tkKeyword} and
        p.peek().text in ["items", "records"]:
      discard p.advance()
    p.consumeKeyword("in")
    let target = p.parsePrimary()
    return ListCount(line: line, target: target)
  if t.kind == tkKeyword and t.text == "open":
    discard p.advance()
    p.consumeKeyword("the", "database")
    let path = p.parseExpression()
    var vv = ""
    if p.matchKeyword("as"):
      p.consumeKeyword("as")
      vv = p.expectName().text
    return OpenDatabaseExpr(line: line, path: path, varName: vv)
  if t.kind == tkKeyword and t.text == "find":
    discard p.advance()
    if p.matchKeyword("all"):
      p.consumeKeyword("all")
      if p.peek().text == "records" and p.peek(1).text == "in":
        discard p.advance()
        p.consumeKeyword("in")
        let table = p.expectName().text
        p.consumeKeyword("in")
        let db = p.expectName().text
        var cond: Node = nil
        if p.matchKeyword("where"):
          p.consumeKeyword("where")
          cond = p.parseExpression()
        return DbFindExpr(line: line, table: table, dbVar: db, cond: cond)
      let table = p.advance().text
      p.consumeKeyword("in")
      let db = p.expectName().text
      return DbFindExpr(line: line, table: table, dbVar: db, cond: nil)
    raise newParseError("Unknown 'find' form", line)
  if t.kind == tkKeyword and t.text == "keys" and p.peek(1).text == "of":
    discard p.advance()
    p.consumeKeyword("of")
    let v = p.expect(tkIdent, "dictionary name").text
    return DictKeys(line: line, varName: v)
  if t.kind == tkKeyword and t.text == "values" and p.peek(1).text == "of":
    discard p.advance()
    p.consumeKeyword("of")
    let v = p.expect(tkIdent, "dictionary name").text
    return DictValues(line: line, varName: v)
  if t.kind == tkKeyword and t.text == "current" and p.peek(1).text == "directory":
    discard p.advance()
    discard p.advance()
    if p.peek().kind in {tkOp, tkPunct} and p.peek().text == "(":
      discard p.advance()
      discard p.expectOp(")")
    return CallExpr(line: line, name: "currentDirectory", args: @[])
  if (t.kind in {tkKeyword, tkIdent}) and t.text == "text" and
      p.peek(1).text == "in" and
      not (p.peek(2).kind == tkIdent and
           p.peek(2).text in ["red", "green", "blue", "yellow", "magenta",
                              "cyan", "white", "black", "gray"]):
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return ReadControlText(line: line, control: cname)
  if t.kind == tkKeyword and t.text == "the" and
      p.peek(1).kind in {tkKeyword, tkIdent} and
      p.peek(1).text in ["folder", "color"] and
      p.peek(2).text == "to" and
      p.peek(3).kind in {tkKeyword, tkIdent} and
      p.peek(3).text in ["open", "save", "choose"]:
    discard p.advance()
    discard p.advance()
    discard p.advance()
    discard p.advance()
    if p.toks[p.pos - 3].text == "folder":
      return FileDialogExpr(line: line, dkind: "folder")
    return FileDialogExpr(line: line, dkind: "color")
  if t.kind == tkKeyword and t.text == "value" and p.peek(1).text == "in":
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return ReadControlValue(line: line, control: cname)
  if t.kind == tkIdent and t.text == "selection" and p.peek(1).text == "in":
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return ReadSelection(line: line, control: cname)
  if (t.kind in {tkKeyword, tkIdent}) and
      t.text.toLowerAscii() in ["position", "size", "maximized", "minimized",
                                "scroll"] and
      p.peek(1).text == "in" and p.peek(2).kind in {tkIdent, tkKeyword}:
    let which = t.text.toLowerAscii()
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return GuiReadExpr(line: line, which: which, target: cname)
  if (t.kind in {tkKeyword, tkIdent}) and t.text.toLowerAscii() == "item" and
      p.peek(1).text == "count" and p.peek(2).text == "in":
    discard p.advance()
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return GuiReadExpr(line: line, which: "itemcount", target: cname)
  if (t.kind in {tkKeyword, tkIdent}) and t.text.toLowerAscii() == "selected" and
      p.peek(1).text in ["row", "number"] and p.peek(2).text == "in":
    let which = p.peek(1).text
    discard p.advance()
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return GuiReadExpr(line: line,
                       which: (if which == "row": "selectedrow"
                               else: "selectednumber"),
                       target: cname)
  if (t.kind in {tkKeyword, tkIdent}) and t.text.toLowerAscii() == "field" and
      p.peek(1).kind == tkNumber and p.peek(2).text == "of":
    let fnum = litNode(line, vkInt(parseInt(p.peek(1).text)))
    discard p.advance()
    discard p.advance()
    discard p.advance()
    let cname = p.expectName().text
    return GuiReadExpr(line: line, which: "statusfield", target: cname,
                       extra: fnum)
  if t.kind == tkKeyword and t.text == "the":
    if p.peek(1).text == "clipboard" and
        (p.peek(2).kind in {tkDedent, tkEof, tkPunct} or
         p.peek(2).kind == tkOp and p.peek(2).text == ")"):
      discard p.advance()
      discard p.advance()
      return GuiReadExpr(line: line, which: "clipboard", target: "")
    if p.peek(1).text == "mouse" and p.peek(2).text == "position":
      discard p.advance()
      discard p.advance()
      discard p.advance()
      return GuiReadExpr(line: line, which: "mouse", target: "")
    if p.peek(1).text == "dialog" and p.peek(2).text == "result":
      discard p.advance()
      discard p.advance()
      discard p.advance()
      return GuiReadExpr(line: line, which: "dialogresult", target: "")
    if p.peek(1).text == "dropped" and p.peek(2).text == "files":
      discard p.advance()
      discard p.advance()
      discard p.advance()
      return GuiReadExpr(line: line, which: "droppedfiles", target: "")
  if t.kind == tkIdent and t.text == "caret" and
      p.peek(1).text in ["line", "column", "col"]:
    discard p.advance()
    let part = p.advance().text
    p.consumeKeyword("in")
    let cname = p.expectName().text
    return ReadCaret(line: line, control: cname,
                     part: (if part in ["column", "col"]: "column" else: "line"))
  if t.kind == tkIdent:
    let name = p.advance().text
    if p.peek().kind in {tkOp, tkPunct} and p.peek().text == "(":
      let (args, kwargs) = p.parseCallArguments()
      return CallExpr(line: line, name: name, args: args, kwargs: kwargs)
    return Identifier(line: line, name: name)
  if t.kind == tkKeyword:
    discard p.advance()
    return Identifier(line: line, name: t.text)
  raise newParseError("Unexpected token in expression: " & t.raw, line,
                      "Expected a literal, identifier, or expression")

# ---- statements ------------------------------------------------------------

proc parseDefine(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("define")
  if p.matchKeyword("a", "task", "called"):
    p.consumeKeyword("a", "task", "called")
    let name = p.expect(tkIdent, "task name").text
    var params: seq[Param] = @[]
    discard p.expectOp(":")
    if p.peek().kind == tkIndent:
      discard p.advance()
      while p.peek().kind notin {tkDedent, tkEof}:
        if p.peek().kind == tkKeyword and p.peek().text == "receive":
          discard p.advance()
          while true:
            let pname = p.expectName().text
            var deflt: Node = nil
            if p.matchKeyword("with", "default", "value"):
              p.consumeKeyword("with", "default", "value")
              deflt = p.parseExpression()
            params.add(Param(name: pname, default: deflt))
            if p.peek().kind == tkPunct and p.peek().text == ",":
              discard p.advance()
            else:
              break
        else:
          break
      var body: seq[Node] = @[]
      while p.peek().kind notin {tkDedent, tkEof}:
        body.add(p.parseStatement())
      if p.peek().kind == tkDedent:
        discard p.advance()
      return TaskDef(line: line, name: name, params: params, body: body)
    return TaskDef(line: line, name: name, params: params, body: @[])
  if p.matchKeyword("a", "class", "called"):
    p.consumeKeyword("a", "class", "called")
    let name = p.expect(tkIdent, "class name").text
    var parent = ""
    if p.matchKeyword("extends"):
      p.consumeKeyword("extends")
      parent = p.expect(tkIdent, "parent class").text
    discard p.expectOp(":")
    var props: seq[string] = @[]
    var methods: seq[TaskDef] = @[]
    var ctor: TaskDef = nil
    if p.peek().kind == tkIndent:
      discard p.advance()
      while p.peek().kind notin {tkDedent, tkEof}:
        if p.matchKeyword("give", "it", "a", "property", "called"):
          p.consumeKeyword("give", "it", "a", "property", "called")
          props.add(p.expect(tkIdent, "property name").text)
        elif p.matchKeyword("define", "a", "task", "called"):
          methods.add(TaskDef(p.parseDefine()))
        elif p.matchKeyword("constructor"):
          # constructor:  [receive...] body
          let l2 = p.peek().line
          p.consumeKeyword("constructor")
          var cparams: seq[Param] = @[]
          discard p.expectOp(":")
          if p.peek().kind == tkIndent:
            discard p.advance()
            while p.peek().kind notin {tkDedent, tkEof}:
              if p.peek().kind == tkKeyword and p.peek().text == "receive":
                discard p.advance()
                while true:
                  let pn = p.expectName().text
                  var deflt: Node = nil
                  if p.matchKeyword("with", "default", "value"):
                    p.consumeKeyword("with", "default", "value")
                    deflt = p.parseExpression()
                  cparams.add(Param(name: pn, default: deflt))
                  if p.peek().kind == tkPunct and p.peek().text == ",":
                    discard p.advance()
                  else:
                    break
              else:
                break
            var cbody: seq[Node] = @[]
            while p.peek().kind notin {tkDedent, tkEof}:
              cbody.add(p.parseStatement())
            if p.peek().kind == tkDedent:
              discard p.advance()
            ctor = TaskDef(line: l2, name: "__constructor__",
                           params: cparams, body: cbody)
        else:
          discard p.advance()
      if p.peek().kind == tkDedent:
        discard p.advance()
    return ClassDef(line: line, name: name, parent: parent, properties: props,
                    methods: methods, constructor: ctor)
  let value = p.parseExpression()
  p.consumeKeyword("as")
  let name = p.expect(tkIdent, "constant name").text
  return ConstantDefStmt(line: line, value: value, name: name)

proc parseIf(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("if")
  let cond = p.parseExpression()
  let body = p.parseBlock()
  var branches = @[(cond, body)]
  while p.matchKeyword("otherwise", "if"):
    p.consumeKeyword("otherwise", "if")
    let c = p.parseExpression()
    let b = p.parseBlock()
    branches.add((c, b))
  var otherwise: seq[Node] = @[]
  if p.matchKeyword("otherwise"):
    p.consumeKeyword("otherwise")
    otherwise = p.parseBlock()
  return IfStmt(line: line, branches: branches, otherwise: otherwise)

proc parseRepeat(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("repeat")
  if p.matchKeyword("while"):
    p.consumeKeyword("while")
    let cond = p.parseExpression()
    let body = p.parseBlock()
    return RepeatWhileStmt(line: line, cond: cond, body: body)
  if p.matchKeyword("until"):
    p.consumeKeyword("until")
    let cond = p.parseExpression()
    let body = p.parseBlock()
    return RepeatUntilStmt(line: line, cond: cond, body: body)
  let count = p.parseExpression()
  p.consumeKeyword("times")
  let body = p.parseBlock()
  return RepeatTimesStmt(line: line, count: count, body: body)

proc parseForeach(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("for", "each")
  let v = p.expectName().text
  p.consumeKeyword("in")
  let coll = p.parseExpression()
  let body = p.parseBlock()
  return ForEachStmt(line: line, varName: v, coll: coll, body: body)

proc withAlign(p: var Parser, node: Node): Node =
  # consumes an optional "aligned right|left|center" after a control add
  if p.matchKeyword("aligned"):
    p.consumeKeyword("aligned")
    let word = p.advance().text.toLowerAscii()
    if node of GuiStmt:
      GuiStmt(node).c = word
  return node

proc parseAlignWord(p: var Parser): string =
  # consumes "aligned <direction>" if present; returns "" or the direction
  if p.matchKeyword("aligned"):
    p.consumeKeyword("aligned")
    var word = p.advance().text.toLowerAscii()
    if word in ["centered", "centred", "centre"]:
      word = "center"
    return word
  return ""

proc parseGuiControlAdd(p: var Parser, line: int, kind: string): Node =
  # after "add a <kind>"; handles `called N` / `saying "T"` then `to T`
  var name = ""
  var text = ""
  if p.matchKeyword("called"):
    p.consumeKeyword("called")
    name = p.expectName().text
  if p.matchKeyword("saying"):
    p.consumeKeyword("saying")
    text = p.expect(tkString, "caption text").text
  p.consumeKeyword("to")
  let target = p.expectName().text
  var extra: seq[Node] = @[]
  if p.matchKeyword("with", "icon"):
    p.consumeKeyword("with", "icon")
    let icon = p.expect(tkString, "icon name").text
    extra.add(litNode(line, vkStr(icon)))
  if p.matchKeyword("with", "shortcut"):
    p.consumeKeyword("with", "shortcut")
    let sc = p.expect(tkString, "shortcut").text
    extra.add(litNode(line, vkStr(sc)))
  if p.matchKeyword("with") and kind == "statusbar":
    p.consumeKeyword("with")
    let fields = p.expect(tkNumber, "field count").text
    p.consumeKeyword("fields")
    extra.add(litNode(line, vkInt(int64(parseFloat(fields)))))
  let g = GuiStmt(line: line, kind: kind, a: name, b: target, c: "",
                  extra: extra)
  if text.len > 0:
    g.extra.insert(litNode(line, vkStr(text)))
  return p.withAlign(g)

proc parseCreate(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("create")
  if p.matchKeyword("a", "list", "called"):
    p.consumeKeyword("a", "list", "called")
    let name = p.expect(tkIdent, "list name").text
    # `create a list called x` is sugar for assignment to an empty list
    return AssignStmt(line: line, target: Identifier(line: line, name: name),
                      value: litNode(line, newList()))
  if p.matchKeyword("a", "dictionary", "called"):
    p.consumeKeyword("a", "dictionary", "called")
    let name = p.expect(tkIdent, "dictionary name").text
    return AssignStmt(line: line, target: Identifier(line: line, name: name),
                      value: litNode(line, newDict()))
  if p.matchKeyword("a", "program", "called"):
    p.consumeKeyword("a", "program", "called")
    let name = p.expect(tkIdent, "program name").text
    return ProgramNode(line: line, name: name, body: @[])
  if p.matchKeyword("a", "module", "called"):
    p.consumeKeyword("a", "module", "called")
    let name = p.expect(tkIdent, "module name").text
    return ModuleDef(line: line, name: name, body: @[])
  if p.matchKeyword("a", "window", "called"):
    p.consumeKeyword("a", "window", "called")
    let name = p.expect(tkIdent, "window name").text
    return CreateWindowStmt(line: line, name: name)
  if p.matchKeyword("a", "table", "called"):
    p.consumeKeyword("a", "table", "called")
    let tname = p.expect(tkIdent, "table name").text
    p.consumeKeyword("in")
    let db = p.expect(tkIdent, "database name").text
    discard p.expectOp(":")
    var cols: seq[value.DbColumn] = @[]
    if p.peek().kind == tkIndent:
      discard p.advance()
      while p.peek().kind notin {tkDedent, tkEof}:
        if p.matchKeyword("add", "a") or p.matchKeyword("add", "an"):
          p.consumeKeyword("add")
          discard p.advance()  # a / an
          let coltype = p.advance().text
          p.consumeKeyword("column", "called")
          let cname = p.expect(tkIdent, "column name").text
          var prim = false
          if p.matchKeyword("as", "the", "primary", "key"):
            p.consumeKeyword("as", "the", "primary", "key")
            prim = true
          cols.add(value.DbColumn(name: cname, colType: coltype, primary: prim))
        else:
          discard p.advance()
      if p.peek().kind == tkDedent:
        discard p.advance()
    return CreateTableStmt(line: line, name: tname, dbVar: db, columns: cols)
  # GUI creations (window-relative controls, layouts, ...)
  if p.matchKeyword("a", "tab", "layout", "called"):
    p.consumeKeyword("a", "tab", "layout", "called")
    let name = p.expectName().text
    var parent = ""
    if p.matchKeyword("in") and p.peek(1).kind in {tkIdent, tkKeyword}:
      p.consumeKeyword("in")
      parent = p.expectName().text
    return GuiStmt(line: line, kind: "layout", a: "tab", b: name, c: parent)
  if p.matchKeyword("a") or p.matchKeyword("an"):
    let save = p.pos
    discard p.advance()
    if p.peek().kind in {tkKeyword, tkIdent}:
      let what = p.peek().text
      case what
      of "vertical", "horizontal", "grid", "scrollable":
        discard p.advance()
        p.consumeKeyword("layout", "called")
        let name = p.expectName().text
        var parent = ""
        if p.matchKeyword("in") and p.peek(1).kind in {tkIdent, tkKeyword}:
          p.consumeKeyword("in")
          parent = p.expectName().text
        return GuiStmt(line: line, kind: "layout", a: what, b: name, c: parent)
      of "notebook":
        discard p.advance()
        p.consumeKeyword("called")
        let name = p.expectName().text
        var parent = ""
        if p.matchKeyword("in") and p.peek(1).kind in {tkIdent, tkKeyword}:
          p.consumeKeyword("in")
          parent = p.expectName().text
        return GuiStmt(line: line, kind: "layout", a: "tab", b: name, c: parent)
      of "menu":
        discard p.advance()
        p.consumeKeyword("called")
        let name = p.expectName().text
        var label = ""
        if p.matchKeyword("saying"):
          p.consumeKeyword("saying")
          label = p.expect(tkString, "menu caption").text
        return GuiStmt(line: line, kind: "menu", a: name, b: label)
      of "statusbar", "toolbar":
        let kind = p.advance().text
        p.consumeKeyword("called")
        let name = p.expectName().text
        var win = ""
        if p.matchKeyword("on"):
          p.consumeKeyword("on")
          win = p.expectName().text
        var extra: seq[Node] = @[]
        if p.matchKeyword("with"):
          p.consumeKeyword("with")
          let fields = p.expect(tkNumber, "field count").text
          p.consumeKeyword("fields")
          extra.add(litNode(line, vkInt(int64(parseFloat(fields)))))
        return GuiStmt(line: line, kind: kind, a: name, b: win, extra: extra)
      of "tab":
        discard p.advance()
        if p.matchKeyword("called"):
          p.consumeKeyword("called")
          let name = p.expectName().text
          var label = name
          if p.matchKeyword("saying"):
            p.consumeKeyword("saying")
            label = p.expect(tkString, "tab caption").text
          p.consumeKeyword("to")
          let target = p.expectName().text
          return GuiStmt(line: line, kind: "tab", a: name, b: label, c: target)
        # fall through: "add a tab ..." style handled in parse_add
      else:
        # a <control kind> [called N] [saying "T"] [with ...] to T
        const controlKinds = ["button", "label", "text box", "textbox",
          "text area", "textarea", "heading", "drop down", "dropdown",
          "combo box", "list", "list box", "listbox", "list view", "listview",
          "slider", "spinner", "progress bar", "progressbar", "tree",
          "check box", "checkbox", "code editor", "codeeditor",
          "markdown viewer", "markdownviewer", "web view", "webview",
          "image", "picture", "radio button", "date picker", "time picker",
          "font picker", "color picker", "colour picker",
          "three state checkbox", "three state check box"]
        # (multi-word kinds appear as consecutive keywords in the token
        # stream, so match the longest run of kind words)
        var words: seq[string] = @[]
        var k = p.pos
        while p.toks[k].kind in {tkKeyword, tkIdent} and words.len < 4:
          words.add(p.toks[k].text)
          inc k
        # try longest first
        for take in countdown(min(4, words.len), 1):
          let cand = words[0..<take].join(" ")
          if cand in controlKinds:
            for i in 1..<take + 1:
              discard p.advance()
            let kind = case cand
              of "text box", "textbox": "textbox"
              of "text area", "textarea": "textarea"
              of "drop down", "dropdown", "combo box": "dropdown"
              of "list", "list box", "listbox": "list"
              of "list view", "listview": "listview"
              of "progress bar", "progressbar": "progressbar"
              of "check box", "checkbox": "checkbox"
              of "code editor", "codeeditor": "codeeditor"
              of "markdown viewer", "markdownviewer": "markdownviewer"
              of "web view", "webview": "webview"
              of "picture": "image"
              of "three state check box": "three state checkbox"
              of "colour picker": "color picker"
              else: cand
            return p.parseGuiControlAdd(line, kind)
        p.pos = save
  # create a <ClassName> called <var> [(args)]
  if (p.peek().text == "a" or p.peek().text == "an") and
      p.peek(1).kind == tkIdent and p.peek(2).text == "called":
    discard p.advance()
    let cls = p.advance().text
    p.consumeKeyword("called")
    let v = p.expect(tkIdent, "variable name").text
    var args: seq[Node] = @[]
    var kwargs: seq[(string, Node)] = @[]
    if p.peek().kind in {tkOp, tkPunct} and p.peek().text == "(":
      (args, kwargs) = p.parseCallArguments()
    return CreateObjectStmt(line: line, clsName: cls, varName: v,
                            args: args, kwargs: kwargs)
  if p.peek().kind == tkIdent and p.peek(1).text == "called":
    let cls = p.advance().text
    p.consumeKeyword("called")
    let v = p.expect(tkIdent, "variable name").text
    var args: seq[Node] = @[]
    var kwargs: seq[(string, Node)] = @[]
    if p.peek().kind in {tkOp, tkPunct} and p.peek().text == "(":
      (args, kwargs) = p.parseCallArguments()
    return CreateObjectStmt(line: line, clsName: cls, varName: v,
                            args: args, kwargs: kwargs)
  raise newParseError("Unknown 'create' form", line)

proc parseAdd(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("add")
  if p.matchKeyword("a", "new"):
    # add a new <table> to <db> with k = v, ...      (positional dialect)
    # add a new record to <table> in <db> with ...   (record dialect)
    p.consumeKeyword("a", "new")
    var table = ""
    var dbVar = ""
    if p.peek().text == "record":
      discard p.advance()
      p.consumeKeyword("to")
      table = p.expectName().text
      p.consumeKeyword("in")
      dbVar = p.expectName().text
    else:
      table = p.expectName().text
      p.consumeKeyword("to")
      dbVar = p.expectName().text
    var fields: seq[(string, Node)] = @[]
    if p.matchKeyword("with"):
      p.consumeKeyword("with")
      while true:
        let field = p.expectName().text
        discard p.expectOp("=")
        let v = p.parseExpression()
        fields.add((field, v))
        if p.peek().text == ",":
          discard p.advance()
        else:
          break
    elif p.peek().text == ":" and p.peek(1).kind == tkIndent:
      discard p.advance()
      discard p.advance()
      while p.peek().kind notin {tkDedent, tkEof}:
        let field = p.expectName().text
        discard p.expectOp("=")
        let v = p.parseExpression()
        fields.add((field, v))
      if p.peek().kind == tkDedent:
        discard p.advance()
    return DbInsertStmt(line: line, table: table, dbVar: dbVar,
                        fields: fields, blockFields: @[])
  if p.matchKeyword("key"):
    p.consumeKeyword("key")
    let k = p.parseExpression()
    p.consumeKeyword("with", "value")
    let v = p.parseExpression()
    p.consumeKeyword("to")
    let d = p.expect(tkIdent, "dictionary name").text
    return DictAddEntryStmt(line: line, key: k, value: v, target: d)
  if p.matchKeyword("a", "menu", "called") or p.matchKeyword("a", "statusbar",
      "called") or p.matchKeyword("a", "toolbar", "called"):
    # delegated to parse_create's GUI path by re-parsing from "a"
    var g: Node
    if p.matchKeyword("a", "menu", "called"):
      p.consumeKeyword("a", "menu", "called")
      let name = p.expectName().text
      var label = ""
      if p.matchKeyword("saying"):
        p.consumeKeyword("saying")
        label = p.expect(tkString, "menu caption").text
      g = GuiStmt(line: line, kind: "menu", a: name, b: label)
    else:
      let kind = p.peek(1).text
      discard p.advance()
      discard p.advance()
      p.consumeKeyword("called")
      let name = p.expectName().text
      var win = ""
      if p.matchKeyword("on"):
        p.consumeKeyword("on")
        win = p.expectName().text
      var extra: seq[Node] = @[]
      if p.matchKeyword("with"):
        p.consumeKeyword("with")
        let fields = p.expect(tkNumber, "field count").text
        p.consumeKeyword("fields")
        extra.add(litNode(line, vkInt(int64(parseFloat(fields)))))
      g = GuiStmt(line: line, kind: kind, a: name, b: win, extra: extra)
    return g
  if p.matchKeyword("a", "checkable", "menu", "item") or
      p.matchKeyword("a", "radio", "menu", "item") or
      p.matchKeyword("a", "menu", "item"):
    var checkable = false
    var flag = ""
    if p.matchKeyword("a", "checkable", "menu", "item"):
      p.consumeKeyword("a", "checkable", "menu", "item")
      checkable = true
      flag = "checkable"
    elif p.matchKeyword("a", "radio", "menu", "item"):
      p.consumeKeyword("a", "radio", "menu", "item")
      checkable = true
      flag = "radio"
    else:
      p.consumeKeyword("a", "menu", "item")
    var name = ""
    if p.matchKeyword("called"):
      p.consumeKeyword("called")
      name = p.expectName().text
    var label = ""
    var hasLabel = false
    if p.matchKeyword("saying"):
      p.consumeKeyword("saying")
      if p.peek().kind == tkString:
        label = p.advance().text
      else:
        label = p.parseExpression().repr
      hasLabel = true
    if not hasLabel:
      if name.len > 0:
        # legacy short form: add a menu item called X to M
        p.consumeKeyword("to")
        let target = p.expectName().text
        let body = p.parseBlock()
        let g = GuiStmt(line: line, kind: "menuitem", a: name, b: target)
        g.body = body
        g.extra.add(litNode(line, vkStr("")))
        g.extra.add(litNode(line, vkStr(flag)))
        return g
      raise newParseError("Expected 'saying' after 'menu item'", line,
                          "add a menu item saying \"Open\" to fileMenu")
    var sc = ""
    if p.matchKeyword("with", "shortcut"):
      p.consumeKeyword("with", "shortcut")
      sc = p.expect(tkString, "shortcut").text
    p.consumeKeyword("to")
    let target = p.expectName().text
    let body = p.parseBlock()
    let g = GuiStmt(line: line, kind: "menuitem", a: label, b: target, c: sc)
    g.body = body
    g.extra.add(litNode(line, vkStr(name)))
    g.extra.add(litNode(line, vkStr(flag)))
    return g
  if p.matchKeyword("a", "submenu", "called"):
    p.consumeKeyword("a", "submenu", "called")
    let name = p.expectName().text
    var label = name
    if p.matchKeyword("saying"):
      p.consumeKeyword("saying")
      label = p.expect(tkString, "submenu caption").text
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "submenu", a: name, b: label, c: target)
  if p.matchKeyword("a", "menu", "separator"):
    p.consumeKeyword("a", "menu", "separator")
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "menuseparator", a: target)
  if p.matchKeyword("a", "separator", "to"):
    p.consumeKeyword("a", "separator", "to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "separator", a: target)
  if p.matchKeyword("a", "column", "saying"):
    p.consumeKeyword("a", "column", "saying")
    let label = p.expect(tkString, "column caption").text
    var width: Node = nil
    if p.matchKeyword("with", "width"):
      p.consumeKeyword("with", "width")
      width = p.parseExpression()
    p.consumeKeyword("to")
    let target = p.expectName().text
    if p.matchKeyword("with", "width"):
      p.consumeKeyword("with", "width")
      width = p.parseExpression()
    let g = GuiStmt(line: line, kind: "column", a: label, b: target)
    if width != nil: g.extra.add(width)
    return g
  if p.matchKeyword("a", "row", "with"):
    p.consumeKeyword("a", "row", "with")
    let values = p.parseExpression()
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "listrow", a: target, extra: @[values])
  if p.matchKeyword("a", "branch", "called"):
    p.consumeKeyword("a", "branch", "called")
    let name = p.expectName().text
    var label = name
    if p.matchKeyword("saying"):
      p.consumeKeyword("saying")
      if p.peek().kind == tkString:
        label = p.advance().text
      else:
        label = p.parseExpression().repr
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "treebranch", a: name, b: label, c: target)
  if p.matchKeyword("a", "leaf", "saying"):
    p.consumeKeyword("a", "leaf", "saying")
    let label = p.parseExpression()
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "treeleaf", b: target, extra: @[label])
  if p.matchKeyword("a", "tool", "called"):
    p.consumeKeyword("a", "tool", "called")
    let name = p.expectName().text
    var label = name
    var icon = ""
    var sc = ""
    if p.matchKeyword("saying"):
      p.consumeKeyword("saying")
      label = p.expect(tkString, "tool caption").text
    if p.matchKeyword("with", "icon"):
      p.consumeKeyword("with", "icon")
      icon = p.expect(tkString, "icon name").text
    if p.matchKeyword("with", "shortcut"):
      p.consumeKeyword("with", "shortcut")
      sc = p.expect(tkString, "shortcut").text
    p.consumeKeyword("to")
    let target = p.expectName().text
    let body = p.parseBlock()
    let g = GuiStmt(line: line, kind: "tool", a: name & "|" & label,
                    b: target, c: icon & "|" & sc)
    g.body = body
    return g
  if p.matchKeyword("a", "tab", "called"):
    p.consumeKeyword("a", "tab", "called")
    let name = p.expectName().text
    var label = name
    if p.matchKeyword("saying"):
      p.consumeKeyword("saying")
      label = p.expect(tkString, "tab caption").text
    p.consumeKeyword("to")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "tab", a: name, b: label, c: target)
  if p.matchKeyword("a", "date", "column", "called") or
      p.matchKeyword("an", "integer", "column", "called") or
      p.matchKeyword("a", "text", "column", "called") or
      p.matchKeyword("a", "number", "column", "called") or
      p.matchKeyword("a", "decimal", "column", "called") or
      p.matchKeyword("a", "boolean", "column", "called"):
    # add a <type> column called X to <table> in <db>
    let kindWord = p.peek(1).text
    discard p.advance()
    discard p.advance()
    p.consumeKeyword("column", "called")
    let cname = p.expectName().text
    p.consumeKeyword("to")
    let table = p.expectName().text
    p.consumeKeyword("in")
    let db = p.expectName().text
    var col: value.DbColumn
    col.name = cname
    col.colType = kindWord
    col.primary = false
    return AddDbColumnStmt(line: line, table: table, dbVar: db, col: col)
  if (p.matchKeyword("a") or p.matchKeyword("an")) and
      p.peek(1).kind in {tkKeyword, tkIdent}:
    # a <control kind> [called N] [saying "T"] [with ...] to T
    let save = p.pos
    discard p.advance()  # a / an
    const controlKinds = ["button", "label", "text box", "textbox",
      "text area", "textarea", "heading", "drop down", "dropdown",
      "combo box", "list", "list box", "listbox", "list view", "listview",
      "slider", "spinner", "progress bar", "progressbar", "tree",
      "check box", "checkbox", "code editor", "codeeditor",
      "markdown viewer", "markdownviewer", "web view", "webview",
      "image", "picture", "radio button", "date picker", "time picker",
      "font picker", "color picker", "colour picker",
      "three state checkbox", "three state check box"]
    var words: seq[string] = @[]
    var k = p.pos
    while p.toks[k].kind in {tkKeyword, tkIdent} and words.len < 4:
      words.add(p.toks[k].text)
      inc k
    for take in countdown(min(4, words.len), 1):
      let cand = words[0..<take].join(" ")
      var kind = ""
      if cand in controlKinds:
        kind = case cand
          of "text box", "textbox": "textbox"
          of "text area", "textarea": "textarea"
          of "drop down", "dropdown", "combo box": "dropdown"
          of "list", "list box", "listbox": "listbox"
          of "list view", "listview": "listview"
          of "progress bar", "progressbar": "progressbar"
          of "check box", "checkbox": "checkbox"
          of "code editor", "codeeditor": "codeeditor"
          of "markdown viewer", "markdownviewer": "markdownviewer"
          of "web view", "webview": "webview"
          of "picture": "image"
          of "three state check box": "three state checkbox"
          of "colour picker": "color picker"
          else: cand
      elif cand == "date column":
        kind = "dbcolumn-date"
      elif cand == "integer column":
        kind = "dbcolumn-integer"
      if kind.len > 0:
        for i in 1..take:
          discard p.advance()
        if kind.startsWith("dbcolumn-"):
          let dtype = if kind == "dbcolumn-date": "date" else: "integer"
          p.consumeKeyword("column", "called")
          let cname = p.expectName().text
          p.consumeKeyword("to")
          let table = p.expectName().text
          p.consumeKeyword("in")
          let db = p.expectName().text
          var col: value.DbColumn
          col.name = cname
          col.colType = dtype
          col.primary = false
          return AddDbColumnStmt(line: line, table: table, dbVar: db, col: col)
        return p.parseGuiControlAdd(line, kind)
    p.pos = save
  if p.peek().kind in {tkString, tkNumber, tkIdent}:
    let save = p.pos
    try:
      let val = p.parseExpression()
      if p.matchKeyword("to"):
        p.consumeKeyword("to")
        let target = p.expect(tkIdent, "list name").text
        return ListAddStmt(line: line, value: val, target: target)
    except SeplParseError:
      p.pos = save
    p.pos = save
    discard p.advance()
    raise newParseError("Unknown 'add' form", line)
  raise newParseError("Unknown 'add' form", line)

proc parseRemove(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("remove")
  if p.matchKeyword("a", "tab", "called"):
    p.consumeKeyword("a", "tab", "called")
    let tabName = p.expect(tkIdent, "tab name").text
    p.consumeKeyword("from")
    let nb = p.expect(tkIdent, "notebook name").text
    return RemoveTabStmt(line: line, tabName: tabName, notebook: nb)
  if p.matchKeyword("key"):
    p.consumeKeyword("key")
    var k: Node
    if p.peek().kind in {tkString, tkNumber}:
      let t = p.advance()
      if t.kind == tkNumber:
        k = litNode(line, if t.isInt: (block:
  try: vkInt(parseInt(t.text))
  except CatchableError: vkFloat(t.num)) else: vkFloat(t.num))
      else:
        k = litNode(line, vkStr(t.text))
    else:
      k = p.parseExpression()
    p.consumeKeyword("from")
    let d = p.expect(tkIdent, "dictionary name").text
    return DictRemoveStmt(line: line, key: k, target: d)
  if p.peek().kind in {tkString, tkNumber}:
    let t = p.advance()
    let k = if t.kind == tkNumber:
      litNode(line, if t.isInt: (block:
  try: vkInt(parseInt(t.text))
  except CatchableError: vkFloat(t.num)) else: vkFloat(t.num))
    else:
      litNode(line, vkStr(t.text))
    p.consumeKeyword("from")
    let target = p.expect(tkIdent, "list name").text
    return ListRemoveStmt(line: line, value: k, target: target)
  if p.matchKeyword("row"):
    p.consumeKeyword("row")
    let rowE = p.parseExpression()
    p.consumeKeyword("from")
    let target = p.expectName().text
    return GuiStmt(line: line, kind: "removerow", a: target, extra: @[rowE])
  if p.peek().kind == tkIdent:
    let val = p.parseExpression()
    if p.matchKeyword("from"):
      p.consumeKeyword("from")
      let target = p.expect(tkIdent, "dictionary name").text
      return DictRemoveStmt(line: line, key: val, target: target)
  raise newParseError("Unknown 'remove' form", line)

proc parseSet*(p: var Parser): Node =
  let line = p.peek().line
  p.consumeKeyword("set")
  if p.matchKeyword("item"):
    let save = p.pos
    p.consumeKeyword("item")
    try:
      let idx = p.parseExpression()
      if p.matchKeyword("in"):
        p.consumeKeyword("in")
        let lst = p.expect(tkIdent, "list name").text
        p.consumeKeyword("to")
        let v = p.parseExpression()
        return SetItemStmt(line: line, list: lst, idx: idx, value: v)
    except SeplParseError:
      p.pos = save
    p.pos = save
  if p.peek().kind in {tkString, tkNumber}:
    let saveK = p.pos
    var key: Node = nil
    try:
      key = p.parseExpression()
    except SeplParseError:
      p.pos = saveK
    if key != nil and p.matchKeyword("in"):
      p.consumeKeyword("in")
      let d = p.expect(tkIdent, "dictionary name").text
      p.consumeKeyword("to")
      let v = p.parseExpression()
      return SetDictEntryStmt(line: line, dict: d, key: key, value: v)
    p.pos = saveK
  if p.matchKeyword("its"):
    p.consumeKeyword("its")
    let prop = p.advance().text
    if prop == "size":
      p.consumeKeyword("to")
      let w = p.parseExpression()
      p.consumeKeyword("by")
      let h = p.parseExpression()
      return SetWindowPropStmt(line: line, name: "__current__", prop: "size",
                               valueA: w, valueB: h)
    if prop == "position":
      p.consumeKeyword("to")
      let w = p.parseExpression()
      p.consumeKeyword("by")
      let h = p.parseExpression()
      return SetWindowPropStmt(line: line, name: "__current__", prop: "position",
                               valueA: w, valueB: h)
    if prop == "on" and p.peek().text == "top":
      discard p.advance()
      p.consumeKeyword("to")
      let v = p.parseExpression()
      return SetWindowPropStmt(line: line, name: "__current__", prop: "ontop",
                               valueA: v)
    if prop in ["min size", "max size"] or
        (prop == "min" and p.peek().text == "size") or
        (prop == "max" and p.peek().text == "size"):
      var pname = prop
      if pname in ["min", "max"]:
        discard p.advance()
        pname = pname & " size"
      p.consumeKeyword("to")
      let w = p.parseExpression()
      p.consumeKeyword("by")
      let h = p.parseExpression()
      return SetWindowPropStmt(line: line, name: "__current__",
                               prop: (if pname == "min size": "minsize"
                                      else: "maxsize"),
                               valueA: w, valueB: h)
    p.consumeKeyword("to")
    let v = p.parseExpression()
    return SetWindowPropStmt(line: line, name: "__current__", prop: prop,
                             valueA: v)
  # set height of X to N / set width of X to N
  if (p.matchKeyword("height") or p.matchKeyword("width")) and
      p.peek(1).text == "of":
    let prop = p.advance().text
    p.consumeKeyword("of")
    let name = p.expectName().text
    p.consumeKeyword("to")
    let v = p.parseExpression()
    return SetControlPropStmt(line: line, control: name, prop: prop, value: v)
  if p.matchKeyword("the", "scroll", "of"):
    p.consumeKeyword("the", "scroll", "of")
    let name = p.expectName().text
    p.consumeKeyword("to")
    let x = p.parseExpression()
    p.consumeKeyword("by")
    let y = p.parseExpression()
    return GuiStmt(line: line, kind: "scrollset", a: name, extra: @[x, y])
  if p.peek().kind == tkIdent:
    let name = p.advance().text
    if p.peek().kind == tkString and p.peek(1).text == "column":
      let label = p.advance().text
      p.consumeKeyword("column", "width", "to")
      let v = p.parseExpression()
      return GuiStmt(line: line, kind: "colwidth", a: name, b: label,
                     extra: @[v])
    if p.matchKeyword("grid", "lines", "to"):
      p.consumeKeyword("grid", "lines", "to")
      let t = p.peek()
      if t.text notin ["on", "off", "true", "false"]:
        raise newParseError("Expected on or off after 'grid lines to'", t.line,
                            "set priceList grid lines to on")
      discard p.advance()
      let on = t.text in ["on", "true"]
      return SetControlPropStmt(line: line, control: name, prop: "gridlines",
                                value: litNode(line, vkBool(on)))
    if p.matchKeyword("text"):
      p.consumeKeyword("text")
      p.consumeKeyword("to")
      var align = p.parseAlignWord()
      var v: Node = nil
      if align.len == 0:
        v = p.parseExpression()
        if p.matchKeyword("in") and p.peek(1).text == "field":
          p.consumeKeyword("in")
          discard p.advance()
          let field = parseInt(p.expect(tkNumber, "field number").text)
          return SetStatusFieldStmt(line: line, control: name, value: v,
                                    field: field)
        align = p.parseAlignWord()
      if v == nil:
        v = litNode(line, vkStr(""))
      return SetControlPropStmt(line: line, control: name, prop: "text",
                                value: v, align: align)
    if p.matchKeyword("layout", "to"):
      p.consumeKeyword("layout", "to")
      let lay = p.expect(tkIdent, "layout name").text
      return SetWindowLayoutStmt(line: line, window: name, layout: lay)
    if p.matchKeyword("label", "to"):
      p.consumeKeyword("label", "to")
      let v = p.parseExpression()
      let align = p.parseAlignWord()
      return SetControlPropStmt(line: line, control: name, prop: "label",
                                value: v, align: align)
    if p.matchKeyword("image", "to") or p.matchKeyword("picture", "to"):
      if p.matchKeyword("image", "to"):
        p.consumeKeyword("image", "to")
      else:
        p.consumeKeyword("picture", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "image",
                                value: v)
    if p.matchKeyword("value", "to"):
      p.consumeKeyword("value", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "value",
                                value: v)
    if p.matchKeyword("checked", "to"):
      p.consumeKeyword("checked", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "checked",
                                value: v)
    if p.matchKeyword("enabled", "to"):
      p.consumeKeyword("enabled", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "enabled",
                                value: v)
    if p.matchKeyword("items", "to"):
      p.consumeKeyword("items", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "items",
                                value: v)
    if p.matchKeyword("font", "to"):
      p.consumeKeyword("font", "to")
      let fname = p.expect(tkString, "font name").text
      var size: Node = nil
      var bold = false
      var italic = false
      while true:
        if p.matchKeyword("size"):
          p.consumeKeyword("size")
          size = litNode(p.peek().line, vkInt(parseInt(p.expect(tkNumber,
              "font size").text)))
        elif p.matchKeyword("bold"):
          p.consumeKeyword("bold")
          bold = true
        elif p.matchKeyword("italic"):
          p.consumeKeyword("italic")
          italic = true
        else:
          break
      return SetWidgetFontStmt(line: line, control: name, fontName: fname,
                               size: size, bold: bold, italic: italic)
    if p.matchKeyword("title", "to"):
      p.consumeKeyword("title", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "title",
                                value: v)
    if p.matchKeyword("tooltip", "to"):
      p.consumeKeyword("tooltip", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "tooltip",
                                value: v)
    if p.matchKeyword("editable", "to"):
      p.consumeKeyword("editable", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "editable",
                                value: v)
    if p.matchKeyword("row") and p.peek(1).kind == tkNumber:
      let rowE = litNode(line, vkInt(parseInt(p.peek(1).text)))
      discard p.advance()
      discard p.advance()
      p.consumeKeyword("to")
      let v = p.parseExpression()
      return GuiStmt(line: line, kind: "setrow", a: name, extra: @[rowE, v])
    if p.matchKeyword("field", "widths", "to"):
      p.consumeKeyword("field", "widths", "to")
      let v = p.parseExpression()
      return GuiStmt(line: line, kind: "statusbarwidths", a: name, extra: @[v])
    if p.matchKeyword("position", "to"):
      p.consumeKeyword("position", "to")
      let x = p.parseExpression()
      p.consumeKeyword("by")
      let y = p.parseExpression()
      return SetWindowPropStmt(line: line, name: name, prop: "position",
                               valueA: x, valueB: y)
    if p.matchKeyword("width", "to"):
      p.consumeKeyword("width", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "width",
                                value: v)
    if p.matchKeyword("height", "to"):
      p.consumeKeyword("height", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "height",
                                value: v)
    if p.matchKeyword("theme", "to"):
      p.consumeKeyword("theme", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "theme",
                                value: v)
    if p.matchKeyword("language", "to"):
      p.consumeKeyword("language", "to")
      let v = p.parseExpression()
      return SetControlPropStmt(line: line, control: name, prop: "language",
                                value: v)
    if p.matchKeyword("color", "to"):
      p.consumeKeyword("color", "to")
      let v = p.parseExpression()
      return SetWidgetColourStmt(line: line, control: name, ckind: "color",
                                 value: v)
    if p.matchKeyword("background", "to"):
      p.consumeKeyword("background", "to")
      let v = p.parseExpression()
      return SetWidgetColourStmt(line: line, control: name,
                                 ckind: "background", value: v)
    if p.matchKeyword("caption", "to"):
      p.consumeKeyword("caption", "to")
      let v = p.parseExpression()
      let align = p.parseAlignWord()
      return SetControlPropStmt(line: line, control: name, prop: "caption",
                                value: v, align: align)
    # set variable to expr
    if p.peek().text == "to":
      p.consumeKeyword("to")
      let v = p.parseExpression()
      return AssignStmt(line: line, target: Identifier(line: line, name: name),
                        value: v)
    # `set x name of y` (window layout property)? — unsupported
    raise newParseError("Unknown 'set' form", line)
  raise newParseError("Unknown 'set' form", line)

proc parseQueryBody(p: var Parser, line: int): Node =
  # query <db> with "<sql>" [parameters [..]]
  p.consumeKeyword("with")
  let sql = p.parseExpression()
  var params: Node = nil
  if p.matchKeyword("parameters"):
    p.consumeKeyword("parameters")
    params = p.parseExpression()
  return DbQueryStmt(line: line, dbVar: "", sql: sql, params: params)

proc parseStatement*(p: var Parser): Node =
  let t = p.peek()
  let line = t.line
  if t.kind == tkKeyword:
    let kw = t.text
    case kw
    of "define":
      return p.parseDefine()
    of "say":
      discard p.advance()
      let e = p.parseExpression()
      var color = ""
      var colorExpr: Node = nil
      if p.matchKeyword("in"):
        let nxt = p.peek(1)
        if nxt.kind == tkKeyword and nxt.text in [
            "red", "green", "blue", "yellow", "magenta", "cyan", "white",
            "black", "gray", "brightred", "brightgreen", "brightblue",
            "brightyellow", "brightmagenta", "brightcyan", "brightwhite"]:
          discard p.advance()
          color = p.advance().text
        elif nxt.kind in {tkIdent, tkString, tkNumber} or
            (nxt.kind in {tkOp, tkPunct} and nxt.text == "("):
          discard p.advance()
          colorExpr = p.parseExpression()
      var ending: Node = nil
      if p.matchKeyword("end") and p.peek(1).text == "with":
        discard p.advance()
        discard p.advance()
        ending = p.parseExpression()
      return SayStmt(line: line, value: e, color: color, colorExpr: colorExpr,
                     ending: ending)
    of "import":
      discard p.advance()
      var parts: seq[string] = @[]
      parts.add(p.advance().text)
      while p.peek().text == "." and p.peek(1).kind in {tkIdent, tkKeyword}:
        discard p.advance()
        parts.add(p.advance().text)
      var alias = ""
      if p.matchKeyword("as"):
        p.consumeKeyword("as")
        alias = p.expectName().text
      return ImportModuleStmt(line: line, name: parts.join("."),
                              alias: alias)
    of "from":
      discard p.advance()
      var parts: seq[string] = @[]
      parts.add(p.advance().text)
      while p.peek().text == "." and p.peek(1).kind in {tkIdent, tkKeyword}:
        discard p.advance()
        parts.add(p.advance().text)
      p.consumeKeyword("import")
      var names: seq[(string, string)] = @[]
      if p.matchKeyword("star") or p.peek().text == "*":
        # from X import *  (the * is an OP token)
        if p.peek().kind == tkOp:
          discard p.advance()
        else:
          discard p.advance()
        names.add(("*", ""))
      else:
        while true:
          let n = p.expectName().text
          var alias = ""
          if p.matchKeyword("as"):
            p.consumeKeyword("as")
            alias = p.expectName().text
          names.add((n, alias))
          if p.peek().text == ",":
            discard p.advance()
          else:
            break
      return FromImportStmt(line: line, module: parts.join("."), names: names)
    of "cls":
      discard p.advance()
      return ClsStmt(line: line)
    of "close":
      discard p.advance()
      if p.matchKeyword("the", "database"):
        p.consumeKeyword("the", "database")
        let name = p.expectName().text
        return CloseDatabaseStmt(line: line, name: name)
      p.consumeKeyword("the", "window")
      let name = p.expect(tkIdent, "window name").text
      return CloseWindowStmt(line: line, name: name)
    of "open":
      discard p.advance()
      p.consumeKeyword("the", "database")
      let path = p.parseExpression()
      var v = ""
      if p.matchKeyword("as"):
        p.consumeKeyword("as")
        v = p.expectName().text
      return OpenDatabaseStmt(line: line, path: path, varName: v)
    of "ask":
      return p.parseExpression()
    of "if":
      return p.parseIf()
    of "repeat":
      return p.parseRepeat()
    of "for":
      return p.parseForeach()
    of "skip":
      discard p.advance()
      if p.matchKeyword("this", "repetition"):
        p.consumeKeyword("this", "repetition")
      return SkipStmt(line: line)
    of "stop":
      if p.matchKeyword("stop", "the", "timer"):
        p.consumeKeyword("stop", "the", "timer")
        let name = p.expectName().text
        return TimerStmt(line: line, tkind: "stop", name: name)
      discard p.advance()
      if p.matchKeyword("repeating"):
        p.consumeKeyword("repeating")
      return StopLoopStmt(line: line)
    of "return":
      discard p.advance()
      if p.peek().kind in {tkDedent, tkEof} or p.peek().line != line:
        return ReturnStmt(line: line, value: nil)
      return ReturnStmt(line: line, value: p.parseExpression())
    of "call":
      discard p.advance()
      let name = p.expect(tkIdent, "task name").text
      if p.peek().text == "." and p.peek(1).kind in {tkIdent, tkKeyword}:
        discard p.advance()
        let member = p.expectName().text
        let (args, kwargs) = p.parseCallArguments()
        return CallStmt(line: line, call: CallExpr(line: line, name: member,
          args: args, kwargs: kwargs, module: name))
      let (args, kwargs) = p.parseCallArguments()
      return CallStmt(line: line, call: CallExpr(line: line, name: name,
        args: args, kwargs: kwargs))
    of "create":
      return p.parseCreate()
    of "add":
      return p.parseAdd()
    of "remove":
      return p.parseRemove()
    of "set":
      return p.parseSet()
    of "clear":
      if p.matchKeyword("clear", "the", "menu"):
        p.consumeKeyword("clear", "the", "menu")
        let m = p.expectName().text
        return GuiStmt(line: line, kind: "menuclear", a: m)
      discard p.advance()
      let v = p.expect(tkIdent, "list name").text
      return ListClearStmt(line: line, target: v)
    of "sort":
      discard p.advance()
      let v = p.expect(tkIdent, "list name").text
      if p.matchKeyword("by", "column"):
        p.consumeKeyword("by", "column")
        let col = p.parseExpression()
        return GuiStmt(line: line, kind: "sortcol", a: v, extra: @[col])
      return ListSortStmt(line: line, target: v, reverse: false)
    of "reverse":
      discard p.advance()
      let v = p.expect(tkIdent, "list name").text
      return ListSortStmt(line: line, target: v, reverse: true)
    of "center":
      discard p.advance()
      if p.matchKeyword("the", "window"):
        p.consumeKeyword("the", "window")
      let name = p.expectName().text
      return CenterWindowStmt(line: line, name: name)
    of "undo", "redo", "cut", "copy", "paste":
      discard p.advance()
      if kw == "copy" and not p.matchKeyword("in"):
        # copy <expr> to the clipboard
        let v = p.parseExpression()
        p.consumeKeyword("to", "the", "clipboard")
        return CopyToClipboardStmt(line: line, value: v)
      p.consumeKeyword("in")
      let w = p.expectName().text
      return EditorEditOpStmt(line: line, widget: w, op: kw)
    of "select":
      if p.matchKeyword("select", "all", "in"):
        p.consumeKeyword("select", "all", "in")
        let w = p.expectName().text
        return EditorEditOpStmt(line: line, widget: w, op: "selectall")
      if p.matchKeyword("select", "from"):
        p.consumeKeyword("select", "from")
        let startE = p.parseExpression()
        p.consumeKeyword("to")
        let endE = p.parseExpression()
        p.consumeKeyword("in")
        let w = p.expectName().text
        return EditorSelectRangeStmt(line: line, widget: w, start: startE,
                                     endPos: endE)
      discard p.advance()
      raise newParseError("Unknown 'select' form", line)
    of "try":
      p.consumeKeyword("try")
      let body = p.parseBlock()
      var handlerVar = ""
      var handler: seq[Node] = @[]
      if p.matchKeyword("if", "an", "error", "occurs"):
        p.consumeKeyword("if", "an", "error", "occurs")
        if p.matchKeyword("as"):
          p.consumeKeyword("as")
          handlerVar = p.expectName().text
        handler = p.parseBlock()
      return TryStmt(line: line, body: body, handlerVar: handlerVar,
                     handler: handler)
    of "raise":
      p.consumeKeyword("raise")
      p.consumeKeyword("an", "error", "saying")
      return RaiseStmt(line: line, msg: p.parseExpression())
    of "use":
      discard p.advance()
      p.consumeKeyword("the")
      let name = p.expect(tkIdent, "module name").text
      p.consumeKeyword("module")
      return UseModuleStmt(line: line, name: name)
    of "bind":
      discard p.advance()
      let w = p.expectName().text
      p.consumeKeyword("to")
      let ev = p.expectName().text
      let body = p.parseBlock()
      return BindStmt(line: line, widget: w, event: ev, body: body)
    of "when":
      discard p.advance()
      if p.matchKeyword("the", "app", "is", "idle"):
        p.consumeKeyword("the", "app", "is", "idle")
        let body = p.parseBlock()
        return WhenStmt(line: line, widget: "__app__", event: "idle",
                        body: body)
      if p.matchKeyword("files", "are", "dropped", "on"):
        p.consumeKeyword("files", "are", "dropped", "on")
        let w = p.expectName().text
        let body = p.parseBlock()
        return WhenStmt(line: line, widget: w, event: "dropped", body: body)
      let w = p.expectName().text
      p.consumeKeyword("is")
      let ev = p.expectName().text
      let body = p.parseBlock()
      return WhenStmt(line: line, widget: w, event: ev, body: body)
    of "find":
      return p.parseExpression()
    of "write":
      discard p.advance()
      let v = p.parseExpression()
      p.consumeKeyword("to", "the", "file")
      let path = p.parseExpression()
      return WriteFileStmt(line: line, value: v, path: path, appendMode: false)
    of "append":
      discard p.advance()
      let v = p.parseExpression()
      p.consumeKeyword("to", "the", "file")
      let path = p.parseExpression()
      return WriteFileStmt(line: line, value: v, path: path, appendMode: true)
    of "query":
      discard p.advance()
      let db = p.expectName().text
      var q = DbQueryStmt(p.parseQueryBody(line))
      q.dbVar = db
      return q
    of "delete":
      # delete records from T in D [where cond]
      discard p.advance()
      p.consumeKeyword("records", "from")
      let table = p.expectName().text
      p.consumeKeyword("in")
      let db = p.expectName().text
      var cond: Node = nil
      if p.matchKeyword("where"):
        p.consumeKeyword("where")
        cond = p.parseExpression()
      return DbDeleteStmt(line: line, table: table, dbVar: db, cond: cond)
    of "constructor":
      # bare constructor inside a class body is consumed by parseDefine
      discard p.advance()
      raise newParseError("Constructor outside a class", line)
    of "give":
      discard p.advance()
      p.consumeKeyword("it", "a", "property", "called")
      discard p.expectName()
      return SkipStmt(line: line)
    of "exit":
      discard p.advance()
      var code: Node = nil
      if p.peek().kind == tkNumber:
        code = litNode(line, vkInt(parseInt(p.advance().text)))
      return ExitStmt(line: line, code: code)
    of "show":
      discard p.advance()
      if p.matchKeyword("an", "info", "saying"):
        p.consumeKeyword("an", "info", "saying")
        return GuiStmt(line: line, kind: "msgbox", a: "info",
                       extra: @[p.parseExpression()])
      if p.matchKeyword("a", "warning", "saying"):
        p.consumeKeyword("a", "warning", "saying")
        return GuiStmt(line: line, kind: "msgbox", a: "warning",
                       extra: @[p.parseExpression()])
      if p.matchKeyword("an", "error", "saying"):
        p.consumeKeyword("an", "error", "saying")
        return GuiStmt(line: line, kind: "msgbox", a: "error",
                       extra: @[p.parseExpression()])
      if p.peek().text == "the" and p.peek(1).text == "menu" and
          p.peek(3).text == "at":
        p.consumeKeyword("the", "menu")
        let m = p.expectName().text
        p.consumeKeyword("at", "the", "mouse")
        return GuiStmt(line: line, kind: "popupmenu", a: m)
      if p.peek().text == "the" and p.peek(1).text in ["busy", "normal"] and
          p.peek(2).text == "cursor":
        let busy = p.peek(1).text == "busy"
        for i in 1..3:
          discard p.advance()
        return GuiStmt(line: line, kind: "cursor",
                       extra: @[litNode(line, vkBool(busy))])
      let name = p.expect(tkIdent, "window name").text
      var modal = false
      if p.matchKeyword("as", "a", "dialog"):
        p.consumeKeyword("as", "a", "dialog")
        modal = true
      return ShowWindowStmt(line: line, name: name, modal: modal)
    of "run":
      discard p.advance()
      p.consumeKeyword("the", "event", "loop")
      var name = ""
      if p.matchKeyword("for"):
        p.consumeKeyword("for")
        name = p.expect(tkIdent, "window name").text
      return RunEventLoopStmt(line: line, name: name)
    of "insert":
      discard p.advance()
      let v = p.parseExpression()
      p.consumeKeyword("into")
      let name = p.expectName().text
      p.consumeKeyword("at")
      let pos = p.parseExpression()
      return GuiStmt(line: line, kind: "insertat", a: name, extra: @[v, pos])
    else:
      # keywords usable as identifiers in statements fall through
      if p.peek(1).kind == tkOp and p.peek(1).text == "=":
        let name = p.advance().text
        discard p.advance()
        let v = p.parseExpression()
        return AssignStmt(line: line, target: Identifier(line: line, name: name),
                          value: v)
      discard
  if t.kind == tkIdent:
    if t.text == "cancel" and p.peek(1).text == "the" and p.peek(2).text == "close":
      discard p.advance()
      discard p.advance()
      discard p.advance()
      return CancelCloseStmt(line: line)
    if t.text == "scale" and p.peek(1).text == "the" and
        p.peek(2).text == "image":
      discard p.advance()
      p.consumeKeyword("the", "image")
      let name = p.expectName().text
      p.consumeKeyword("to")
      let w = p.parseExpression()
      p.consumeKeyword("by")
      let h = p.parseExpression()
      return GuiStmt(line: line, kind: "scaleimage", a: name, extra: @[w, h])
    if t.text == "move" and p.peek(1).text == "to" and
        p.peek(2).text in ["the", "to"]:
      discard p.advance()
      p.consumeKeyword("to", "the")
      var forward = true
      if p.matchKeyword("next"):
        p.consumeKeyword("next")
      elif p.matchKeyword("previous"):
        p.consumeKeyword("previous")
        forward = false
      p.consumeKeyword("control", "in")
      let w = p.expectName().text
      return GuiStmt(line: line, kind: "focusnav", a: w,
                     extra: @[litNode(line, vkBool(forward))])
    if t.text == "show" and p.peek(1).text == "the" and
        p.peek(2).text in ["busy", "normal"] and p.peek(3).text == "cursor":
      let busy = p.peek(2).text == "busy"
      for i in 1..4:
        discard p.advance()
      return GuiStmt(line: line, kind: "cursor",
                     extra: @[litNode(line, vkBool(busy))])
    if t.text == "show" and p.peek(1).text == "the" and
        p.peek(2).text == "menu" and p.peek(4).text == "at" and
        p.peek(5).text == "the" and p.peek(6).text == "mouse":
      discard p.advance()
      p.consumeKeyword("the", "menu")
      let m = p.expectName().text
      p.consumeKeyword("at", "the", "mouse")
      return GuiStmt(line: line, kind: "popupmenu", a: m)
    if t.text == "remove" and p.peek(1).text == "the" and
        p.peek(2).text == "menu" and p.peek(3).text == "item":
      discard p.advance()
      p.consumeKeyword("the", "menu", "item")
      let m = p.expectName().text
      return GuiStmt(line: line, kind: "menuitemremove", a: m)
    if t.text in ["hide", "focus", "destroy", "maximize", "minimize",
                  "restore"] and p.peek(1).kind in {tkKeyword, tkIdent} and
        not (p.peek(1).kind == tkOp and p.peek(1).text == "="):
      discard p.advance()
      if p.matchKeyword("the", "window"):
        p.consumeKeyword("the", "window")
      if p.matchKeyword("the", "control"):
        p.consumeKeyword("the", "control")
      let name = p.expectName().text
      if t.text == "hide":
        return GuiStmt(line: line, kind: "hide", a: name)
      if t.text == "focus":
        return GuiStmt(line: line, kind: "focus", a: name)
      if t.text == "destroy":
        return GuiStmt(line: line, kind: "destroy", a: name)
      return GuiStmt(line: line, kind: "winstate", a: name, b: t.text)
    if t.text == "autofit" and p.peek(1).kind in {tkKeyword, tkIdent}:
      discard p.advance()
      if p.matchKeyword("the", "window"):
        p.consumeKeyword("the", "window")
      let name = p.expectName().text
      return AutofitStmt(line: line, name: name)
    if t.text == "go" and p.peek(1).text == "to":
      discard p.advance()
      discard p.advance()
      p.consumeKeyword("line")
      let lineE = p.parseExpression()
      p.consumeKeyword("in")
      let w = p.expectName().text
      return GoToLineStmt(line: line, widget: w, lineNo: lineE)
    if t.text == "update" and (p.peek(1).kind in {tkIdent, tkKeyword}):
      # update [all [records]] <table> in <db>: / set f = v [where cond]
      discard p.advance()
      var all = false
      if p.matchKeyword("all"):
        p.consumeKeyword("all")
        p.consumeKeyword("records")
        all = true
      if p.matchKeyword("in"):
        p.consumeKeyword("in")
      let table = p.expectName().text
      p.consumeKeyword("in")
      let db = p.expectName().text
      discard p.expectOp(":")
      var sets: seq[(string, Node)] = @[]
      var cond: Node = nil
      if p.peek().kind == tkIndent:
        discard p.advance()
        while p.peek().kind notin {tkDedent, tkEof}:
          if p.matchKeyword("set"):
            p.consumeKeyword("set")
            let field = p.expectName().text
            discard p.expectOp("=")
            let v = p.parseExpression()
            if p.matchKeyword("where"):
              p.consumeKeyword("where")
              cond = p.parseExpression()
            sets.add((field, v))
          else:
            discard p.advance()
        if p.peek().kind == tkDedent:
          discard p.advance()
      if not all and cond == nil:
        raise newParseError(
          "'update' without a where condition would change every record",
          line, "Add a where condition, or say 'update all records'")
      return DbUpdateStmt(line: line, table: table, dbVar: db, sets: sets,
                          cond: cond, updateAll: all)
    if t.text == "delete" and p.peek(1).text in ["records", "all"]:
      discard p.advance()
      p.consumeKeyword("records", "from")
      let table = p.expectName().text
      p.consumeKeyword("in")
      let db = p.expectName().text
      var cond: Node = nil
      if p.matchKeyword("where"):
        p.consumeKeyword("where")
        cond = p.parseExpression()
      return DbDeleteStmt(line: line, table: table, dbVar: db, cond: cond)
    if t.text in ["after", "every"] and
        p.peek(1).kind in {tkNumber, tkIdent, tkKeyword} and
        not (p.peek(1).kind == tkOp and p.peek(1).text == "="):
      discard p.advance()
      let duration = p.parseExpression()
      let unit = p.advance().text.toLowerAscii()
      if unit notin ["millisecond", "milliseconds", "second", "seconds",
                     "minute", "minutes"]:
        raise newParseError("Unknown time unit '" & unit & "'", line,
                            "Use milliseconds, seconds or minutes")
      var timerName = ""
      if p.matchKeyword("called"):
        p.consumeKeyword("called")
        timerName = p.expectName().text
      let body = p.parseBlock()
      return TimerStmt(line: line, tkind: t.text, name: timerName,
                       duration: duration, unit: unit, body: body)
    if p.peek(1).kind == tkOp and p.peek(1).text == "=":
      let name = p.advance().text
      discard p.advance()
      let v = p.parseExpression()
      return AssignStmt(line: line, target: Identifier(line: line, name: name),
                        value: v)
    if p.peek(1).text == "." and p.peek(2).kind in {tkIdent, tkKeyword} and
        p.peek(3).text == "=":
      let obj = p.advance().text
      discard p.advance()
      let attr = p.advance().text
      discard p.advance()
      let v = p.parseExpression()
      return SetAttrStmt(line: line, obj: obj, attr: attr, value: v)
    # bare expression statement (e.g. a task call)
    return p.parseExpression()
  raise newParseError("Unexpected token '" & t.raw & "'", line,
                      "Start the statement with a keyword or assignment")

proc parseBlock*(p: var Parser): seq[Node] =
  discard p.expectOp(":")
  if p.peek().kind == tkEof:
    raise newParseError("Expected indented block after ':'", p.peek().line)
  if p.peek().kind != tkIndent:
    raise newParseError("Expected an indented instruction after ':'",
                        p.peek().line, "Indent the block by 4 spaces")
  discard p.advance()
  var stmts: seq[Node] = @[]
  while true:
    let t = p.peek()
    if t.kind in {tkDedent, tkEof}:
      break
    let stmt = p.parseStatement()
    if stmt != nil:
      stmts.add(stmt)
  if p.peek().kind == tkDedent:
    discard p.advance()
  return stmts

proc parseProgram*(source: string): seq[Node] =
  var p = newParser(tokenize(source))
  var body: seq[Node] = @[]
  while p.peek().kind notin {tkEof}:
    if p.peek().kind == tkDedent:
      discard p.advance()
      continue
    let stmt = p.parseStatement()
    if stmt != nil:
      body.add(stmt)
  return body
