## SEPL — Simple English Programming Language (Nim runtime)
## Usage: sepl <script.se>
##        sepl --web [port] <script.se>   (GUI runs in a browser)

import os
import strutils
import sepl/lexer
import sepl/parser
import sepl/exec
import sepl/ast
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

proc needsGui(n: Node): bool =
  ## does this statement use the GUI? (auto-starts the web server)
  if n of CreateWindowStmt or n of GuiStmt or n of WhenStmt or
      n of BindStmt or n of RunEventLoopStmt or n of EditorEditOpStmt or
      n of EditorSelectRangeStmt or n of GoToLineStmt or
      n of ShowWindowStmt or n of CloseWindowStmt or
      n of SetWindowPropStmt or n of SetControlPropStmt or
      n of SetWidgetFontStmt or n of SetWidgetColourStmt or
      n of SetStatusFieldStmt or n of SetWindowLayoutStmt or
      n of AutofitStmt or n of CenterWindowStmt or
      n of CancelCloseStmt or n of RemoveTabStmt or
      n of CopyToClipboardStmt or n of TimerStmt:
    return true
  if n of TaskDef:
    for child in TaskDef(n).body:
      if needsGui(child): return true
  if n of IfStmt:
    let i = IfStmt(n)
    for (cond, body) in i.branches:
      for child in body:
        if needsGui(child): return true
    for child in i.otherwise:
      if needsGui(child): return true
  if n of RepeatTimesStmt:
    for child in RepeatTimesStmt(n).body:
      if needsGui(child): return true
  if n of RepeatWhileStmt:
    for child in RepeatWhileStmt(n).body:
      if needsGui(child): return true
  if n of RepeatUntilStmt:
    for child in RepeatUntilStmt(n).body:
      if needsGui(child): return true
  if n of ForEachStmt:
    for child in ForEachStmt(n).body:
      if needsGui(child): return true
  if n of TryStmt:
    let t = TryStmt(n)
    for child in t.body:
      if needsGui(child): return true
    for child in t.handler:
      if needsGui(child): return true
  false

proc main() =
  var webBackend = false
  var webPort = 8765
  var argIdx = 1
  if paramCount() >= 1 and paramStr(1) == "--version":
    echo "SEPL (Nim) version 1.0"
    quit(0)
  if paramCount() >= 1 and paramStr(1) == "--web":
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

  if webBackend:
    try:
      discard webGuiStart(webPort, buildWebPage())
    except CatchableError as e:
      stderr.writeLine "SEPL cannot start the web server: " & e.msg
      quit(1)
  else:
    for node in program:
      if needsGui(node):
        try:
          discard webGuiStart(webPort, buildWebPage())
        except CatchableError as e:
          stderr.writeLine "SEPL cannot start the web server: " & e.msg
          quit(1)
        break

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
    if webgui.webGuiActive():
      webGuiStop()
    quit(1)
  if webgui.webGuiActive():
    webGuiStop()

when isMainModule:
  main()
