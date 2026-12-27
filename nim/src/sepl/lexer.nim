## SEPL tokenizer — mirrors sepl.py's Lexer exactly.
import std/[strutils, sets]

type
  TokKind* = enum
    tkKeyword, tkIdent, tkNumber, tkString, tkOp, tkPunct,
    tkIndent, tkDedent, tkEof

  Token* = object
    kind*: TokKind
    text*: string          # lowercased for keywords; verbatim otherwise
    raw*: string           # original spelling (identifiers keep case)
    num*: float64
    isInt*: bool
    line*: int
    col*: int

  SeplParseError* = object of CatchableError
    msgValue*: string
    line*: int
    sourceLine*: string
    correction*: string
    code*: string

proc newParseError*(msg: string, line: int, sourceLine = "",
                    correction = "", code = ""): ref SeplParseError =
  new(result)
  result[] = SeplParseError(msgValue: msg, line: line, sourceLine: sourceLine,
                            correction: correction, code: code)

const
  Keywords* = [
    # structure
    "create", "program", "called", "module", "class", "task",
    "define", "as", "receive", "return", "call",
    # io
    "say", "ask", "for", "answer", "number", "text", "boolean",
    # control
    "if", "otherwise", "repeat", "times", "while", "until",
    "each", "in", "skip", "this", "repetition", "stop", "repeating",
    # logic
    "and", "or", "not",
    # values
    "true", "false", "nothing",
    # collections
    "list", "dictionary", "add", "remove", "from", "to", "set",
    "clear", "sort", "reverse", "first", "last", "of", "items",
    "contains", "keys", "values", "has", "key",
    # errors
    "try", "an", "error", "occurs", "raise", "saying",
    # files
    "read", "the", "file", "write", "append", "exists",
    # modules
    "use", "import", "menu", "submenu",
    # editing
    "undo", "redo", "cut", "copy", "paste", "select",
    "aligned", "center",
    # types
    "convert",
    # oop
    "give", "it", "property", "new", "constructor", "extends",
    # gui
    "window", "button", "label", "box", "heading", "layout",
    "vertical", "horizontal", "grid", "scrollable", "tab",
    "its", "title", "size", "by", "show", "caption", "when",
    "clicked", "entered", "run", "event", "loop", "bind",
    # database
    "open", "database", "table", "column", "find", "all", "whose",
    "is", "change", "query", "parameters",
    # common
    "with", "default", "value", "current", "directory",
    # output colors and screen
    "cls", "close", "red", "green", "blue", "yellow", "magenta", "cyan",
    "white", "black", "gray", "brightred", "brightgreen", "brightblue",
    "brightyellow", "brightmagenta", "brightcyan", "brightwhite",
  ]

var keywordSet {.threadvar.}: HashSet[string]

proc isKeywordWord*(w: string): bool =
  if keywordSet.len == 0:
    for k in Keywords: keywordSet.incl(k)
  keywordSet.contains(w.toLowerAscii())

proc isIdentStartChar(c: char): bool =
  c in {'a'..'z', 'A'..'Z', '_'}

proc isIdentContChar(c: char): bool =
  c in {'a'..'z', 'A'..'Z', '_', '0'..'9'}

proc tokenize*(source: string): seq[Token] =
  var toks: seq[Token] = @[]
  var indentStack: seq[int] = @[0]
  var parenDepth = 0
  var lineNo = 0

  for line in source.split('\n'):
    inc lineNo
    let stripped = line.strip()
    if stripped.len == 0 or stripped.startsWith("#") or
        stripped.toLowerAscii().startsWith("note that"):
      continue

    var indent = 0
    while indent < line.len and line[indent] == ' ':
      inc indent
    if indent mod 4 != 0:
      raise newParseError("Invalid indentation", lineNo, stripped,
                          "Indentation must be a multiple of 4 spaces")

    if parenDepth == 0:
      if indent > indentStack[^1]:
        indentStack.add(indent)
        toks.add(Token(kind: tkIndent, text: $indent, line: lineNo, col: 0))
      else:
        while indent < indentStack[^1]:
          discard indentStack.pop()
          toks.add(Token(kind: tkDedent, line: lineNo, col: 0))
        if indent != indentStack[^1]:
          raise newParseError("Inconsistent indentation", lineNo, stripped,
                              "Indentation must match a previous block level")

    var pos = indent
    let n = line.len
    while pos < n:
      let ch = line[pos]
      if ch == ' ' or ch == '\t':
        inc pos
        continue
      if ch == '#':
        break
      if ch == '"':
        var e = pos + 1
        var buf = ""
        while e < n and line[e] != '"':
          if line[e] == '\\' and e + 1 < n:
            case line[e + 1]
            of 'n': buf.add('\n')
            of 't': buf.add('\t')
            of 'r': buf.add('\r')
            of '\\': buf.add('\\')
            of '"': buf.add('"')
            else:
              # unknown escape: keep the backslash (Windows paths survive)
              buf.add('\\')
              buf.add(line[e + 1])
            inc e
          else:
            buf.add(line[e])
          inc e
        if e >= n:
          raise newParseError("Unterminated string", lineNo, stripped,
                              "Add closing quote")
        toks.add(Token(kind: tkString, text: buf, raw: buf, line: lineNo, col: pos))
        pos = e + 1
        continue
      let negNumber = ch == '-' and pos + 1 < n and line[pos + 1] in {'0'..'9'} and
        (pos == 0 or line[pos - 1] in " (,=<>+-*/%")
      if ch in {'0'..'9'} or negNumber:
        let start = pos
        if ch == '-':
          inc pos
        while pos < n and (line[pos] in {'0'..'9'} or line[pos] == '.'):
          inc pos
        let val = line[start..<pos]
        let isInt = '.' notin val
        let numf = parseFloat(val)
        toks.add(Token(kind: tkNumber, text: val, raw: val, num: numf,
                       isInt: isInt, line: lineNo, col: start))
        continue
      if isIdentStartChar(ch):
        let start = pos
        while pos < n and isIdentContChar(line[pos]):
          inc pos
        let word = line[start..<pos]
        let low = word.toLowerAscii()
        if isKeywordWord(word):
          toks.add(Token(kind: tkKeyword, text: low, raw: word, line: lineNo, col: start))
        else:
          toks.add(Token(kind: tkIdent, text: word, raw: word, line: lineNo, col: start))
        continue
      if pos + 1 < n:
        let two = line[pos..<pos + 2]
        if two in ["==", "!=", ">=", "<=", "->"]:
          toks.add(Token(kind: tkOp, text: two, raw: two, line: lineNo, col: pos))
          pos += 2
          continue
      if ch in "+-*/%^=<>()[],:{}.":
        if ch == '(':
          inc parenDepth
        elif ch == ')':
          if parenDepth > 0:
            dec parenDepth
        let kind = if ch in "+-*/%^=<>!": tkOp else: tkPunct
        toks.add(Token(kind: kind, text: $ch, raw: $ch, line: lineNo, col: pos))
        inc pos
        continue
      raise newParseError("Unexpected character '" & ch & "'", lineNo, stripped,
                          "Remove or escape the character")

  let nlines = lineNo
  while indentStack.len > 1:
    discard indentStack.pop()
    toks.add(Token(kind: tkDedent, line: nlines, col: 0))
  toks.add(Token(kind: tkEof, line: nlines, col: 0))
  return toks
