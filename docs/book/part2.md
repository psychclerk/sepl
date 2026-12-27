# Part V — Projects

## Project 1: Guess the Number (console)

A complete game in thirty lines. It uses loops, decisions, input and a
little randomness — every skill from Part I.

```sepl
Note that guess.se - a number guessing game

cls
say "=== Guess the Number ===" in brightcyan
say ""

secret = randomInteger(1, 100)
tries = 0
won = false

say "I am thinking of a number between 1 and 100."

repeat while not won:
    try:
        ask for a number called guess
    if an error occurs:
        say "Please type a number."
        skip this repetition
    tries = tries + 1

    if guess == secret:
        won = true
    otherwise if guess < 1 or guess > 100:
        say "Please guess from 1 to 100."
    otherwise if guess < secret:
        say "Too low!"
    otherwise:
        say "Too high!"

say "You got it in " + tostring(tries) + " tries!" in green
```

The input statement is `ask for a number called guess`: it prints the
prompt `Guess: `, reads a line from the terminal, and puts the number in
`guess`. There are three console forms — `ask for a number called <name>`,
`ask for text called <name>` and `ask for a boolean called <name>`. If the
user types something that is not a number, SEPL raises an error, so the
`try` block turns bad input into a friendly retry.

Ideas to extend it: keep a high-score table in a list of dictionaries, save
the best score to a file, or ask `play again?` with an outer `repeat` loop.

## Project 2: A Phone Book with a Database (console)

This project exercises Part III: tasks, dictionaries and the database
layer. It is a real persistent app — close it and the data is still there.

```sepl
Note that phonebook.se - contacts that survive restarts

cls

db = open the database "contacts.db"
create a table called contacts in db:
    add a text column called contactName
    add a text column called phone

define a task called addContact:
    receive cname
    receive cphone
    add a new contacts to db with contactName = cname, phone = cphone
    say "Saved " + cname in green

define a task called listContacts:
    rows = find all contacts in db
    if rows.count == 0:
        say "(no contacts yet)"
        return
    for each r in rows:
        say r.contactName + "  " + r.phone

define a task called findContact:
    receive cname
    rows = find all records in contacts in db where contactName == cname
    if rows.count == 0:
        say "No contact called " + cname
    otherwise:
        say rows.first.contactName + ": " + rows.first.phone

addContact("Anika", "555-0101")
addContact("Rahul", "555-0102")
listContacts()
findContact("Anika")

close the database db
```

Notice how little ceremony a persistent app needs: one `open the database`,
one table, and the English verbs do the rest.

## Project 3: A Desktop Calculator (GUI)

The calculator in `examples/calculator.se` is the classic first GUI app.
Here is how it is built, piece by piece.

**The shell.** A window, a vertical layout, and a text box that will become
the display:

```sepl
create a window called calcWindow
set its title to "Calculator"
set its size to 340 by 460
show the calcWindow

create a vertical layout called calcCol on calcWindow

add a text box called displayBox to calcCol
set displayBox font to "Consolas" size 16
set displayBox height to 44
set displayBox text to aligned right
```

**The keypad.** Each row of buttons is a horizontal layout inside the
vertical column:

```sepl
create a horizontal layout called row3 on calcCol
add a button called btn7 to row3
set btn7 caption to "7"
set btn7 width to 70
add a button called btn8 to row3
set btn8 caption to "8"
add a button called btn9 to row3
add a button called btnDivide to row3
set btnDivide caption to "÷"
```

**Colors.** Buttons get background colors by role — numbers pale, operators
blue, equals green:

```sepl
set btn7 background to "#ECEFF1"
set btnDivide background to "#BBDEFB"
set btnEquals background to "#A5D6A7"
```

**State.** Four variables hold everything the calculator knows:

```sepl
currentEntry = "0"
firstOperand = nothing
pendingOperator = ""
startNewEntry = false
```

**The digit task.** Typing digits either starts a new number, replaces the
leading zero, or extends the current one:

```sepl
define a task called pressDigit:
    receive d
    if currentEntry == "Error" or startNewEntry:
        currentEntry = d
        startNewEntry = false
    otherwise if currentEntry == "0":
        currentEntry = d
    otherwise:
        currentEntry = currentEntry + d
    showEntry()
```

**The operator and equals tasks.** Operators remember the first operand;
equals performs the pending calculation:

```sepl
define a task called applyOperator:
    receive op
    if currentEntry != "Error" and not startNewEntry:
        if pendingOperator != "":
            calculateResult()
        if currentEntry != "Error":
            firstOperand = tofloat(currentEntry)
    pendingOperator = op
    startNewEntry = true

define a task called calculateResult:
    if pendingOperator == "":
        return
    b = tofloat(currentEntry)
    result = nothing
    if pendingOperator == "+":
        result = firstOperand + b
    if pendingOperator == "−":
        result = firstOperand - b
    if pendingOperator == "÷":
        if b != 0:
            result = firstOperand / b
    if result == nothing:
        currentEntry = "Error"
    otherwise:
        currentEntry = formatNumber(result)
    pendingOperator = ""
    startNewEntry = true
```

**The display task.** One place updates the screen — right-aligned, as a
calculator display should be:

```sepl
define a task called showEntry:
    set displayBox text to tostring(currentEntry)
```

**Wiring.** Every button gets a `when` block. The pattern is uniform, so
sixteen buttons take sixteen two-line blocks:

```sepl
when btn7 is clicked:
    call pressDigit("7")
when btnDivide is clicked:
    call applyOperator("÷")
when btnEquals is clicked:
    call calculateResult()

set displayBox text to "0"
run the event loop
```

The whole calculator is under 240 lines — read the full file in
`examples/calculator.se`.

## Project 4: A Task Manager (GUI with tabs and a database)

This walkthrough condenses `examples/example.se` into the app skeleton you
will reuse for your own tools: tabs for views, a statusbar for feedback,
menus for actions, and a database underneath.

**The frame:**

```sepl
create a window called mainWindow
set its title to "Task Manager"
set its size to 760 by 600

create a statusbar called statusBar on mainWindow with 2 fields
set statusBar text to "Ready."

create a vertical layout called mainCol on mainWindow
create a tab layout called mainTabs on mainCol
```

**Two tabs, each with a layout:**

```sepl
add a tab called addTab saying "Add Task" to mainTabs
create a vertical layout called addCol on addTab

add a tab called browseTab saying "Task List" to mainTabs
create a vertical layout called browseCol on browseTab
```

**The input form on the first tab:**

```sepl
create a horizontal layout called nameRow on addCol
add a label called nameLabel to nameRow
set nameLabel caption to "Task: "
add a text box called taskBox to nameRow

add a label called prioLabel to addCol
set prioLabel caption to "Priority:"
add a dropdown called priorityChoice to addCol
set priorityChoice items to ["High", "Normal", "Low"]

add a button called addButton to addCol
set addButton caption to "Add task"
```

**The report table on the second tab:**

```sepl
add a list view called taskList to browseCol
add a column saying "Task" to taskList with width 300
add a column saying "Priority" to taskList
add a column saying "Hours" to taskList
```

**The database and the add-task logic:**

```sepl
taskDb = open the database "tasks.db"
create a table called tasks in taskDb:
    add a text column called taskName
    add a text column called priority

define a task called addTask:
    tname = text in taskBox
    if tname == "":
        show a warning saying "Type a task name first"
        return
    prio = value in priorityChoice
    add a row with [tname, prio] to taskList
    add a new tasks to taskDb with taskName = tname, priority = prio
    set taskBox text to ""
    set statusBar text to "Added task: " + tname
```

**Events — including two at once:**

```sepl
when addButton is clicked:
    call addTask()
when taskBox is entered:
    call addTask()
when taskList is changed:
    set statusBar text to "Selected: " + selection in taskList
```

**Menus to load and save the list:**

```sepl
add a menu called fileMenu saying "&File"
add a menu item saying "&Open task file..." with shortcut "Ctrl+O" to fileMenu:
    pickedFile = the file to open
    if pickedFile != "":
        say "Would open " + pickedFile
add a menu item saying "E&xit" with shortcut "Ctrl+Q" to fileMenu:
    close the window mainWindow

run the event loop
```

## Project 5: A Mini Text Editor (GUI, advanced)

`examples/editor.se` is the most complete example in the repository — a
multi-tab code editor with find & replace, a line navigator, recents, and
run buttons. Here are the patterns that make it work, so you can build
your own.

**The document model.** Several lists act as the tab strip's data:

```sepl
tabFiles = [""]
tabSaved = [""]
tabEditors = [""]
tabNames = ["Untitled"]
currentTab = 1
currentEditor = ""
```

**The main window.** Menu bar, toolbar, tabbed editors, statusbar:

```sepl
create a window called editorWindow
set its title to "SEPL Editor"
set its size to 900 by 600

create a vertical layout called mainCol on editorWindow

create a tab layout called fileTabs on mainCol
add a tab called firstTab saying "Untitled" to fileTabs
create a vertical layout called firstTabCol on firstTab
add a code editor called edit1 to firstTabCol
set edit1 theme to "light"
currentEditor = "edit1"
```

**Open, save and the dirty flag.** Saving remembers the text so the
editor can tell when the document has changed:

```sepl
define a task called doSave:
    if item currentTab in tabFiles == "":
        call actionSaveAs()
        return
    write text in currentEditor to the file item currentTab in tabFiles
    set item currentTab in tabSaved to text in currentEditor
    set statusBar text to "Saved"

when edit1 is textchanged:
    if text in currentEditor != item currentTab in tabSaved:
        set statusBar text to "Modified"
```

**Find & replace in its own window.** The find window is a small SEPL
program of its own — created once, shown and hidden afterwards. It
remembers the last search and highlights what it finds:

```sepl
lastSearch = ""

define a task called openFind:
    create a window called findWindow
    set its title to "Find and Replace"
    create a horizontal layout called findRow on findWindow
    add a label called findLabel to findRow
    set findLabel caption to "Find what: "
    add a text box called findBox to findRow
    set findBox text to lastSearch
    create a horizontal layout called frRow on findWindow
    add a button called findNextBtn to frRow
    set findNextBtn caption to "Find next"
    show the findWindow
    when findNextBtn is clicked:
        lastSearch = text in findBox
        call doFind()

define a task called doFind:
    hay = text in currentEditor
    pos = position(lastSearch, hay)
    if pos > 0:
        go to line lineAt(hay, pos - 1) in currentEditor
```

`position` gives the match as a character offset and `lineAt` turns that
into a line number; `go to line N in currentEditor` moves the caret and
highlights the match — read `doFind` in `examples/editor.se` for the
full version (it also searches from the caret and wraps around).

**One handler for a whole submenu.** Recent files all point at the same
handler, which reads `the menu item text` to know which path was clicked:

```sepl
define a task called openRecentClicked:
    p = the menu item text
    call openPath(p)
```

**Run buttons.** The Run tool opens a terminal; Run Silent launches the
program without one:

```sepl
add a tool called toolRun saying "Run" with icon "run" with shortcut "Alt+R" to mainToolbar:
    call runProgram(currentFile)
add a tool called toolRunSilent saying "Run Silent" with icon "run" to mainToolbar:
    call runProgramSilent(currentFile)
```

**Close-time confirmation** (from Chapter 19) protects unsaved work, and
the whole program ends with:

```sepl
run the event loop
```

# Part VI — The Implementations

SEPL is not one program but a family of interpreters, all speaking the
same language. This part teaches what each implementation is, how to run
it, and what it is good at.

## Chapter 24: How SEPL Runs Your Code

Every implementation follows the same three-stage pipeline, and it is
worth understanding because it explains SEPL's error messages:

1. **The lexer** turns your text into tokens — words, strings, numbers,
   operators — and records indentation. Indentation matters: blocks are
   introduced by `:` and an indent, exactly like Python.
2. **The parser** turns tokens into a tree (an *abstract syntax tree*).
   Each English form — `repeat 3 times:`, `add a button called btn7 to
   row1` — has a grammar rule. When no rule matches, you get the
   "SEPL cannot read that line" error with the line number and often a
   suggestion.
3. **The interpreter** walks the tree and executes it. GUI statements
   create real widgets; expressions evaluate to real values.

The repository's `examples/test.se` is the language's contract: 407
checks covering every feature in this book. Every implementation is
expected to run it, and the Python and Nim implementations both pass it —
byte for byte identical output.

## Chapter 25: The Python Implementation

`sepl.py` is the reference implementation — the one this book's examples
target. One file, roughly nine thousand lines, no dependencies except
wxPython for the GUI chapters.

**Run it:**

```
python3 sepl.py program.se
```

**What it includes:**

- The full language: every statement in Appendix A.
- The GUI layer, built on wxPython: windows, all controls, menus
  (checkable and radio items included), toolbars, dialogs, the code
  editor, markdown and web views.
- The database layer over SQLite.
- Python interop (`import os`, `from math import sqrt`).
- One hundred built-in functions (Appendix B).
- The friendly error engine, with suggested corrections.
- Built-in utilities for SEPL programs: `runProgram` (in-process),
  `runProgramSilent` (no window), the new-terminal pair `runProgramNewCli`
  and `runJITNewCli`, and the CLI's `run silent` option — so SEPL programs
  can launch other SEPL programs.

**Testing your installation:**

```
python3 sepl.py examples/test.se      # expect: ALL TESTS PASSED
python3 -m pytest tests -v            # 116 pytest tests
python3 tools/test_harness.py         # environment + full report
python3 sepl.py examples/calculator.se
```

## Chapter 26: The Nim Implementation

`nim/src/sepl/` is a from-scratch re-implementation of the language in
Nim — a compiled, dependency-free runtime. It exists so SEPL programs can
run without Python installed.

**Build it:**

```
cd nim/src
nim c --path:. -o:seplbin sepl.nim
```

**Run it:**

```
./seplbin examples/test.se
```

**The console language** is complete: every statement from Parts I–III of
this book, and it passes `examples/test.se` with output byte-identical to
the Python implementation — all 407 checks, the 100 builtins, databases,
files, classes, modules and error handling.

**The GUI runs in your browser.** A Nim GUI program starts a small local
web server and serves its interface to a browser tab; the interpreter,
files, databases and subprocesses stay on your machine, while the
browser renders the windows. There are two ways in:

```
sepl --web 8765 program.se        # explicit: serve on port 8765
sepl program.se                   # GUI programs start the server anyway
```

The first window fills the whole browser window, and the widgets, menus,
tabs, dialogs, timers and editors all work — the code editor is the
Monaco editor (loaded from a CDN; without internet it falls back to a
plain text editor), so editor themes and languages work too. File and
folder dialogs use the browser's own pickers; the picked file's content
is uploaded to the server, and a file that already exists at the same
path on the server is opened in place.

**What it does not include:** Python interop — `import os` needs Python.
Every other statement in this book runs the same on both implementations.

The rule of thumb: **write and test with Python, ship anything on Nim** —
console tools run compiled; GUI apps run from a single executable and
show their interface in the browser.

## Chapter 27: The Rust Implementation (a history)

Between Python and Nim, SEPL was ported to Rust: first with the fltk-rs
widget toolkit, then rebuilt on a UI engine called RapidR. At its peak the
Rust port ran the full 397-check suite and every GUI example — the
calculator, the showcase, and a working tabbed editor — on par with
Python.

It was removed from the repository to keep one small, readable codebase
per runtime, but it taught the project lessons worth keeping:

- **The interpreter core is portable.** The lexer, parser and value model
  translated almost one-to-one into another language, which is exactly
  what made the Nim port quick.
- **GUI parity is testable.** The Rust port verified GUI rendering with
  screenshot captures at default and resized window dimensions — a
  technique the project keeps for future GUI work.
- **The test suite is the spec.** 407 checks in its final form (the suite
  grew during the port), all green, defined "done" better than any design
  document.

If you browse old commits you will find it under `rust/`, complete with
its `CONCORDANCE.md` mapping Python features to Rust crates.

## Chapter 28: Choosing an Implementation

| | Python (`sepl.py`) | Nim (`nim/src`) |
| --- | --- | --- |
| Install | Python 3 + wxPython | Nim compiler, then build once |
| Console language | Complete | Complete, byte-identical tests |
| GUI | Complete (wx) | In a browser (`sepl --web`) |
| Python interop | `import os`, `from math import ...` | Not available |
| Speed | Fast enough for apps | Compiled, starts instantly |
| Best for | Learning, GUI apps, interop | Shipping tools without Python |

All implementations read the same `.se` files. A program that avoids GUI
statements runs identically on both — that is the contract
`examples/test.se` enforces.

# Appendix A: Statement Reference

**Output and comments**

| Form | Effect |
| --- | --- |
| `say <expr>` | Print a line |
| `say <expr> in <color>` | Print in a named color |
| `say <expr> end with <expr>` | Print without a newline |
| `cls` | Clear the terminal |
| `Note that ...` | A comment statement |
| `# ...` | A comment to end of line |

**Variables and flow**

| Form | Effect |
| --- | --- |
| `x = <expr>` / `set x to <expr>` | Assign |
| `if <cond>:` / `otherwise if <cond>:` / `otherwise:` | Decide |
| `repeat <n> times:` | Counted loop |
| `repeat while <cond>:` | While loop |
| `repeat until <cond>:` | Until loop |
| `for each <var> in <list>:` | Visit every item |
| `stop repeating` | Exit a loop |
| `skip this repetition` | Next turn |

**Collections**

| Form | Effect |
| --- | --- |
| `add <v> to <list>` | Append |
| `remove <v> from <list>` | Remove by value |
| `sort <list>` / `reverse <list>` / `clear <list>` | Reorder |
| `set "<key>" in <dict> to <v>` | Set a key |
| `add key "<k>" with value <v> to <dict>` | Add a key |
| `remove key "<k>" from <dict>` | Remove a key |
| `set item <n> in <list> to <v>` | Replace an item |

**Structure**

| Form | Effect |
| --- | --- |
| `define a task called <name>:` | Define a function |
| `receive <p>` / `receive <p> with default value <v>` | Parameters |
| `return <expr>` | Return a value |
| `call <task>(<args>)` | Call for effect |
| `define a class called <X>:` / `... extends <Y>` | Classes |
| `give it a property called <p>` | Declare a property |
| `constructor:` | Initialization block |
| `create a <Class> called <name>` | Instantiate |
| `use the <name> module` | Load a SEPL module |
| `import <py>` / `from <py> import <name>` | Python interop |
| `try:` / `if an error occurs as <e>:` | Handle errors |
| `raise an error saying <msg>` | Raise |

**Files, folders, databases**

| Form | Effect |
| --- | --- |
| `write <v> to the file <p>` / `append ...` | Write |
| `read the file <p>` | Read (expression) |
| `open the database <p> [as <var>]` | Open a database |
| `close the database <db>` | Close it |
| `create a table called <t> in <db>:` + `add a text/number column called <c>` | Schema |
| `add a new <t> to <db> with <col> = <v>, ...` | Insert |
| `find all <t> in <db>` / `find all records in <t> in <db> where <cond>` | Query |
| `update <t> in <db>:` + `set <c> = <v>` + `where <cond>` | Update |
| `update all records in <t> in <db>:` | Update every row |
| `delete records from <t> in <db> where <cond>` | Delete |
| `query <db> with "<sql>" parameters [...]` | Raw SQL |

**GUI**

| Form | Effect |
| --- | --- |
| `create a window called <w>` / `show the <w>` / `close the window <w>` | Windows |
| `show <w> as a dialog` | App-modal: backdrop + wait until closed |
| `set its title/size/background to ...` | Window props |
| `set <w> position to <x> by <y>` / `autofit the window <w>` | Placement |
| `maximize/minimize/restore the window <w>` | Window state |
| `add a statusbar called <s> on <w> with <n> fields` | Statusbar |
| `set <s> text to <v> [in field <n>]` | Statusbar text |
| `add a menu called <m> saying "<t>" on <w>` | Menu |
| `add a menu item saying "<t>" [with shortcut "<k>"] to <m>:` | Menu item |
| `add a checkable/radio menu item ... to <m>:` | Tickable item |
| `set <item> checked/enabled to <bool>` | Tick / grey out |
| `remove the menu item <name>` / `clear the menu <m>` | Remove items |
| `add a submenu called <s> saying "<t>" to <m>` | Submenu |
| `add a menu separator to <m>` | Separator |
| `add a toolbar called <t> on <w>` + `add a tool ... to <t>:` | Toolbar |
| `create a vertical/horizontal/grid layout called <l> on <parent>` | Layouts |
| `set its layout to <l>` | Use a layout |
| `add a <control> [called <n>] [saying "<t>"] to <parent> [aligned <dir>]` | Controls |
| `set <c> caption/text/value/items to <v>` | Control props |
| `set <c> font to "<name>" size <n> [bold] [italic]` | Fonts |
| `set <c> background/color to "<c>"` | Colors |
| `set <c> width/height to <n>` | Sizes |
| `set <c> editable to <bool>` | Read-only text boxes |
| `set <c> tooltip to "<t>"` / `set <c> enabled to <bool>` | Extras |
| `set <c> checked to <bool>` | Tick a checkbox |
| `hide/show/focus/destroy <control>` | Control lifecycle |
| `set <c> theme/language to "<v>"` | Editor themes |
| `set <box> text to [aligned <dir>]` | Text alignment |
| `set <nb> title to "<t>"` | Rename the selected tab |
| `set <nb> value to <n>` / `value in <nb>` | Switch / read page |
| `remove a tab called <n> from <nb>` | Remove a page |
| `every <n> seconds [called <t>]:` / `after <n> seconds:` | Timers |
| `stop the timer <t>` | Stop a timer |
| `when <c> is <event>:` / `bind <c> to <event>:` | Events |
| `cancel the close` | Veto a window close |
| `run the event loop` | Start the GUI |
| `undo/redo/cut/copy/paste/select all on <editor>` | Editor ops |
| `go to line <n> on <editor>` / `select from <a> to <b> on <editor>` | Caret + highlight |

**Dialogs**

| Form | Returns |
| --- | --- |
| `ask for text saying "<p>"` | Text |
| `ask for a number saying "<p>"` | Number |
| `ask for password saying "<p>"` | Text (masked) |
| `ask for long text saying "<p>"` | Text (multi-line) |
| `ask a question saying "<p>"` | "yes"/"no" |
| `ask ok cancel saying "<p>"` | "ok"/"cancel" |
| `ask yes no cancel saying "<p>"` | "yes"/"no"/"cancel" |
| `ask retry cancel saying "<p>"` | "retry"/"cancel" |
| `ask from choices [...] saying "<p>"` | Chosen item |
| `show an info/warning/error saying "<p>"` | — |
| `the file to open` / `the file to save` | Path |
| `the folder to choose` / `the color to choose` | Path / color |

# Appendix B: Built-in Functions

**Text** — `length`, `uppercase`, `lowercase`, `titleCase`, `trim`,
`substring`, `split`, `join`, `replace`, `contains`, `startsWith`,
`endsWith`, `position`, `indexOf`, `leftOf`, `rightOf`, `countOf`,
`charCode`, `character`, `chars`, `reverseText`, `padLeft`, `padRight`,
`repeated`, `newline`, `lines`, `lineAt`

**Numbers** — `round`, `floor`, `ceiling`, `truncate`, `absolute`,
`squareRoot`, `minimum`, `maximum`, `clamp`, `integer`, `float`,
`tointeger`, `tofloat`, `tostring`, `isNumeric`, `isNumber`, `sum`,
`average`, `minimumOf`, `maximumOf`, `randomInteger`, `randomDecimal`

**Lists** — `first`, `last`, `count`, `sorted`, `reversed`, `randomFrom`

**Types** — `typeOf`, `isText`, `isList`, `isDictionary`, `isBoolean`,
`isNothing`

**Dates** — `today`, `currentTime`, `clock`, `weekday`, `addDays`,
`addMonths`, `addYears`, `daysBetween`, `startOfMonth`, `daysInMonth`

**Files and folders** — `fileExists`, `fileSize`, `deleteFile`,
`makeDirectory`, `removeDirectory`, `listDirectory`, `copyFile`,
`moveFile`, `isFile`, `isDirectory`, `currentDirectory`,
`changeDirectory`, `pathJoin`, `baseName`, `homeDir`, `tempDir`,
`writeFile`, `readFile`

**System** — `osName`, `getEnvironment`, `commandArgs`, `wait`, `exit`,
`openInBrowser`, `runProgram`, `runProgramSilent`, `runJIT`,
`runJITNewCli`, `runProgramNewCli`
