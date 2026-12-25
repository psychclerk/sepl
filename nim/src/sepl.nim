## SEPL — Simple English Programming Language (Nim runtime)
## Usage: sepl <script.se>

import os
import sepl/lexer
import sepl/parser
import sepl/exec
import sepl/ast
import std/[tables, sets]

proc showParseError(e: ref SeplParseError, path: string) =
  echo ""
  echo "SEPL cannot read that line."
  if e.line > 0:
    echo "  In " & path & " on line " & $e.line
  echo "  " & e.msgValue
  if e.correction.len > 0:
    echo "  Did you mean: " & e.correction & "?"
  quit(1)

proc main() =
  if paramCount() < 1:
    stderr.writeLine "Usage: sepl <script.se>"
    quit(2)
  let path = paramStr(1)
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

  let toks = tokenize(src)
  var program: seq[Node]
  try:
    program = parseProgram(src)
  except SeplParseError as e:
    showParseError(cast[ref SeplParseError](e), path)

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
    let err = (ref SeplError)(e)
    echo ""
    echo "SEPL error" & (if err.lineNum > 0: " on line " & $err.lineNum else: "") &
         ": " & err.msg
    if err.correctionStr.len > 0:
      echo "  Did you mean: " & err.correctionStr & "?"
    quit(1)

when isMainModule:
  main()
