## SEPL — Simple English Programming Language (Nim runtime)
## Usage: sepl <script.se>
##        sepl --js <script.se>   (write <script>.js and <script>.html)

import os
import strutils
import sepl/lexer
import sepl/parser
import sepl/exec
import sepl/ast
import sepl/jsback
import sepl/jscss
import sepl/jsruntime
import sepl/jsruntime2
import sepl/jsruntime3
import sepl/jsglue
import sepl/webpage
import sepl/webgui


proc showParseError(e: ref SeplParseError, path: string) =
  echo ""
  echo "SEPL cannot read that line."
  if e.line > 0:
    echo "  In " & path & " on line " & $e.line
  echo "  " & e.msgValue
  if e.correction.len > 0:
    echo "  Did you mean: " & e.correction & "?"
  quit(1)

proc runJsBackend(program: seq[Node], path: string) =
  let js = translateToJs(program)
  let dir = parentDir(absolutePath(path))
  let name = splitFile(path).name
  let base = if dir.len > 0: dir / name else: name
  let runtime = RUNTIME_JS & RUNTIME_JS2 & RUNTIME_JS3 & RUNTIME_JS_GLUE &
    "\nvar SEPL = S;\n"
  let jsPath = base & ".js"
  let htmlPath = base & ".html"
  writeFile(jsPath, runtime & "\n" & js & "\n")
  let page = PAGE_TMPL
    .replace("@@CSS@@", RUNTIME_CSS)
    .replace("@@RUNTIME@@", runtime.replace("</script", "<\\/script"))
    .replace("@@PROGRAM@@", js.replace("</script", "<\\/script"))
  writeFile(htmlPath, page)
  echo "Wrote " & jsPath
  echo "Wrote " & htmlPath
  echo "Open " & name & ".html in a browser to run the GUI."
  echo "Or run it with Node: node " & name & ".js"

proc main() =
  var jsBackend = false
  var webBackend = false
  var webPort = 8765
  var argIdx = 1
  if paramCount() >= 1 and paramStr(1) == "--version":
    echo "SEPL (Nim) version 1.0"
    quit(0)
  if paramCount() >= 1 and paramStr(1) == "--js":
    jsBackend = true
    argIdx = 2
  elif paramCount() >= 1 and paramStr(1) == "--web":
    webBackend = true
    argIdx = 2
    if paramCount() >= argIdx and paramStr(argIdx).len > 0 and
        allCharsInSet(paramStr(argIdx), Digits):
      try:
        webPort = parseInt(paramStr(argIdx))
        inc(argIdx)
      except CatchableError:
        discard
  if paramCount() < argIdx:
    stderr.writeLine "Usage: sepl <script.se>"
    stderr.writeLine "       sepl --js <script.se>"
    stderr.writeLine "       sepl --web [port] <script.se>"
    quit(2)
  let path = paramStr(argIdx)
  var src: string
  try:
    src = readFile(path)
  except IOError as e:
    stderr.writeLine "SEPL cannot read the file '" & path & "': " & e.msg
    quit(1)

  var scriptDir = parentDir(absolutePath(path))
  if scriptDir.len == 0:
    scriptDir = "."
  setCurrentDir(scriptDir)

  var program: seq[Node]
  try:
    program = parseProgram(src)
  except SeplParseError as e:
    showParseError(e, path)

  if jsBackend:
    runJsBackend(program, path)
    quit(0)

  if webBackend:
    try:
      discard webGuiStart(webPort, buildWebPage())
    except CatchableError as e:
      stderr.writeLine "SEPL cannot start the web server: " & e.msg
      quit(1)

  var it = SeplInterpreter()
  it.scriptDir = scriptDir
  it.stdoutFn = proc(s: string) {.gcsafe.} =
    stdout.writeLine(s)
    flushFile(stdout)
  it.stdinFn = proc(): string {.gcsafe.} =
    var line = ""
    try:
      line = stdin.readLine()
    except CatchableError:
      discard
    line
  try:
    for node in program:
      it.execute(node, it.globals)
  except SeplError as e:
    echo ""
    echo "SEPL error" & (if e.lineNum > 0: " on line " & $e.lineNum else: "") &
         ": " & e.msg
    if e.correctionStr.len > 0:
      echo "  Did you mean: " & e.correctionStr & "?"
    if webBackend:
      webGuiStop()
    quit(1)
  if webBackend:
    webGuiStop()

when isMainModule:
  main()
