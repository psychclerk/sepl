# SEPL — the Simple English Programming Language

SEPL is a small programming language that reads like plain English.
It is made for beginners, hobbyists and anyone who wants to write a
program — including full windowed (GUI) programs — without learning
complex symbols first.

SEPL is one single Python file (`sepl.py`). If you have Python 3.11
or newer, you can run SEPL programs today. There is also a native
Nim implementation in `nim/` — it speaks the same language, including
the database dialect below, and compiles to a single standalone
`sepl.exe` (Windows) with no Python needed:

```
cd nim/src
nim c --path:. -o:sepl.exe sepl.nim
sepl.exe myprogram.se
```

The Nim version's GUI runs in a browser (`sepl --web` or automatically
when a program needs the GUI — see section 16): the code editor is the
Monaco editor (loaded from a CDN, falling back to a plain text editor
when offline), so `theme` and `language` work; windows shown `as a
dialog` are app-modal (with a dim backdrop; the program waits until the
dialog is closed); and everything else — windows, layouts, widgets,
menus, tabs, dialogs — behaves the same.

---

## 1. Installation and quick start

### What you need

1. **Python 3.11 or newer** — get it from [python.org](https://www.python.org/downloads/)
   (on Windows, tick "Add Python to PATH" during setup).
2. **wxPython** — needed **only for GUI programs** (windows, buttons, the
   editor). Install it once with pip:
   ```
   pip install wxPython
   ```
   Everything else SEPL uses (SQLite databases, dates, files, math, ...)
   is already built into Python — there is nothing else to install.

Notes:

- **Windows:** `pip install wxPython` gives you a ready-made wheel.
- **macOS:** the same command works (use the Python from python.org).
- **Linux:** the pip wheel may need to build; many distributions offer an
  equivalent package instead, for example:
  ```
  sudo apt install python3-wxgtk4.0        # Debian/Ubuntu
  sudo dnf install python3-wxpython4       # Fedora
  ```

To check that wxPython installed correctly:

```
python -c "import wx; print(wx.version())"
```

### Get SEPL and run it

Download the SEPL folder — the SEPL programs live in `examples/` — or run
`git clone https://github.com/psychclerk/sepl.git`, then:

```
python sepl.py hello.se
```

A hello world looks like this:

```sepl
say "Hello, world!"
```

That is it. Save the line in a file ending in `.se` (or `.txt`) and run it.

A good first check that everything is installed correctly:

```
python sepl.py examples/test.se          # should end with: ALL TESTS PASSED
python sepl.py examples/editor.se         # opens the built-in code editor (GUI)
```

Want a window with a button?

```sepl
create a window called mainWin
add a button called helloBtn to mainWin
set helloBtn caption to "Say hello"
when helloBtn is clicked:
    say "Hello from the button!"
show the mainWin
run the event loop
```

---

## 2. The rules of the language

These few rules explain almost everything:

- **One instruction per line.** Blocks use **indentation** (4 spaces), like Python.
- **Comments** start with `#`. A line that begins with `Note that ...` is also a comment.
- **Text (strings)** are written in `"double quotes"`. The escapes `\n`
  (newline), `\t` (tab), `\r`, `\"` and `\\` are processed; any other
  backslash sequence is kept as written (so Windows paths like
  `"C:\my folder\file.txt"` survive):
  ```
  say "Line one\nLine two"
  say "C:\my folder\file.txt"
  ```
- **Lists start counting at 1.** `item 1 in myList` is the first item.
- **Variables** are created by assignment: `age = 10`. There is no `set x to y`
  for plain variables — just use `x = y`.
- **Constants** never change once defined:
  ```
  define 3.14159 as piValue
  ```

---

## 3. Showing output and asking input

```sepl
say "Hello"                        # print a line
say "Important!" in red            # print in color (also: green, blue, yellow,
                                   # cyan, magenta, white, black, gray, and
                                   # bright... versions of each)
say "Loading..." end with ""       # no newline: next say continues the line
say " done"                        # prints: Loading... done
say "3" end with " seconds"        # custom line ending instead of a newline
say item 1 in fruitList in red end with ""    # options combine
say txt in clr                     # the color can be any expression: a variable
                                   # holding a color name, or text built at
                                   # run time (unknown names raise an error)
                                   # note: `say text in X` still reads the text
                                   # of control X — name the value anything else
cls                                # clear the console screen
```

In a console program you can ask a question and read the answer. The
prompt is printed without a newline, so the user types on the same line.
The answer lands in the variable `answer` — or assign it straight to your
own variable:

```sepl
ask "What is your name? "
say "Nice to meet you, " + answer    # What is your name? Sam
                                     # Nice to meet you, Sam

name = ask "What is your name?"

ask for a number called age
say age + 1

age = ask for a number saying "How old are you?"
say age * 2
```

`ask "..."` gives you the typed text; `ask for a number ...` converts it
to a number for you (it shows a dialog when a window system is available,
and falls back to the console otherwise).

---

## 4. Making decisions

```sepl
if age >= 18:
    say "You are an adult"
otherwise:
    say "You are a child"
```

You can chain conditions:

```sepl
if score > 90:
    say "Grade A"
otherwise if score > 50:
    say "Grade B"
otherwise:
    say "Try again"
```

Comparisons: `==` (equal), `!=` (not equal), `>`, `<`, `>=`, `<=`.
Logic words: `and`, `or`, `not`.

---

## 5. Repeating things

```sepl
repeat 5 times:
    say "Hello"

count = 1
repeat while count <= 3:
    say count
    count = count + 1

repeat until count == 10:
    count = count + 1
```

Loop through a list or dictionary:

```sepl
for each fruit in fruitList:
    say fruit

for each key in ageByName:
    say key + " is " + ageByName[key] + " years old"
```

Inside any loop:

- `skip this repetition` — jump to the next turn
- `stop repeating` — leave the loop

---

## 6. Tasks (functions)

```sepl
define a task called addNumbers:
    receive firstNumber
    receive secondNumber with default value 0
    return firstNumber + secondNumber

total = addNumbers(3, 4)         # returns 7
total = addNumbers(3, secondNumber = 4)   # named arguments work too
```

Call a task without using its result:

```sepl
call addNumbers(3, 4)
```

---

## 7. Lists and dictionaries

Lists:

```sepl
fruitList = ["apple", "banana", "cherry"]
add "orange" to fruitList
remove "banana" from fruitList
say item 1 in fruitList            # apple
set item 2 in fruitList to "kiwi"  # change one item
say count(fruitList)               # 3
say first(fruitList)               # apple
say last(fruitList)                # cherry (last item)
say indexOf(fruitList, "cherry")   # 2 (0 means "not found")
sort fruitList                     # sort in place (A to Z)
reverse fruitList                  # reverse in place
clear fruitList                    # remove every item
```

Dictionaries (key → value pairs):

```sepl
ageByName = {"Anika": 10, "Rahul": 12}
add key "Meera" with value 11 to ageByName
remove key "Anika" from ageByName
say "Anika" from ageByName         # read a value (gives nothing if missing)
say keys of ageByName              # list of the keys
say values of ageByName            # list of the values
```

---

## 8. Text helpers

```
length("hello")           # 5
uppercase("hi")           # "HI"
lowercase("HI")           # "hi"
trim("  hi  ")            # "hi"
split("a,b,c", ",")       # ["a", "b", "c"]
replace("hi all", "all", "world")   # "hi world"
contains("hello", "ell")  # true
startsWith("hello", "he") # true
endsWith("hello", "lo")   # true
position("hello", "l")    # 3 (first match, 0 if absent)
substring("hello", 2, 3)  # "ell" (start, how many)
lineAt("a" + newline() + "b", 3)   # 2 (which line a character position is on)
join(["a", "b", "c"], "-")          # "a-b-c" (inverse of split)
reverseText("hello")      # "olleh"
repeated("ab", 3)         # "ababab"
leftOf("2026-12-22", "-")   # "2026" (before first match, "" if absent)
rightOf("2026-12-22", "-")  # "12-22" (after first match, "" if absent)
padLeft("7", 3, "0")        # "007"   padRight("7", 3)  # "7  "
countOf("hello", "l")       # 2       occurrences of a substring
chars("abc")                # ["a", "b", "c"]
charCode("A")               # 65      character(65)     # "A"
titleCase("hi there")       # "Hi There"
lines("a" + newline() + "b")    # ["a", "b"]
```

---

## 9. Numbers, dates and time

```
absolute(-5)        # 5
round(3.7)          # 4
integer(3.9)        # 3   (float to whole number, truncates toward zero)
float(7)            # 7.0 (whole number to decimal)
tostring(42)        # "42"  (any value to text; true/false/nothing included)
tointeger("42")     # 42   (text or number to whole number)
tofloat("3.5")      # 3.5  (text or number to decimal)
typeOf(x)           # "number", "text", "boolean", "list", "dictionary", "nothing"
isNumber(x)         # true/false     isText(x)    isDictionary(x)    isNothing(x)
isList(x)           # true only for lists
isBoolean(x)        # true only for true/false
isNumeric(x)        # true for numbers AND numeric text like "42" or "3.5"
minimum(3, 9)       # 3
maximum(3, 9)       # 9
squareRoot(144)     # 12.0
floor(3.7)          # 3    (round down)     ceiling(3.2)   # 4  (round up)
truncate(-3.7)      # -3   (toward zero)    clamp(15, 10, 20)  # 15 (limit to range)
sum([1, 2, 3])      # 6
average([1, 2, 3])  # 2.0
minimumOf([5, 2, 9])    # 2
maximumOf([5, 2, 9])    # 9
sorted([3, 1, 2])   # [1, 2, 3] (new sorted list; `sort l` sorts in place)
reversed([1, 2, 3]) # [3, 2, 1] (new reversed list; `reverse l` reverses in place)
randomInteger(1, 6)     # a whole number from 1 to 6
randomDecimal()         # a decimal between 0 and 1
randomFrom(["a", "b"])  # a random item from a list

today()             # "2026-12-22"
currentTime()       # "2026-12-22T16:20:33.123456"
addDays(today(), 7) # one week later
addMonths("2026-01-31", 1)  # "2026-02-28" (clamped to month length)
addYears("2024-02-29", 1)   # "2025-02-28"
startOfMonth("2026-12-22")  # "2026-12-01"
daysInMonth("2026-02")      # 28   (accepts "2026-02-15" too)
weekday(today())    # "Monday" ... "Sunday"
daysBetween("2026-12-01", "2026-12-22")  # 21

startTime = clock()
... do work ...
say clock() - startTime + " seconds"    # measure time
```

Conversions:

```sepl
n = convert "42" to number      # 42
t = convert 99 to text          # "99"
b = convert "true" to boolean   # true
```

`wait(2)` pauses the program for 2 seconds. `exit` stops the program.

---

## 10. Files and folders

```sepl
write "hello" to the file "note.txt"
append "more" to the file "note.txt"
noteText = read the file "note.txt"
if the file "note.txt" exists:
    say "It is there"

fileExists("note.txt")        # true/false — the same check as a function
copyFile("a.txt", "b.txt")
moveFile("a.txt", "b.txt")
deleteFile("b.txt")
fileSize("a.txt")
isFile("a.txt")
isDirectory("docs")
listDirectory(".")            # list a folder
makeDirectory("docs")
removeDirectory("docs")
currentDirectory()
changeDirectory("docs")
baseName("/home/me/note.txt")   # "note.txt"

osName()                      # "windows" | "linux" | "mac"
homeDir()                     # "C:\Users\me"
tempDir()                     # system temp folder
pathJoin(homeDir(), "note.txt")   # os-specific path separator
getEnvironment("HOME")        # read an environment variable ("" if unset)
commandArgs()                 # list of arguments after the program file
openInBrowser("https://example.com")

```

---

## 11. Databases (SQLite)

Databases follow one consistent pattern: every operation names exactly what
it acts on — the database, the table, or a record — and every operation that
returns records can be assigned with `=`.

```sepl
# Open — either assign the result, or use "as" to name it
schoolDatabase = open the database "school.db"
open the database "school.db" as schoolDatabase

# Create a table with typed columns; mark one as the primary key
create a table called students in schoolDatabase:
    add an integer column called studentId as the primary key
    add a text column called studentName
    add an integer column called studentAge

# Column types: text, integer, decimal, boolean, date (and the older "number")

# Insert records — inline or as an indented block
add a new record to students in schoolDatabase with studentName = "Anika", studentAge = 10
add a new record to students in schoolDatabase:
    studentName = "Rahul"
    studentAge = 12

# Add a column later
add a date column called startDate to students in schoolDatabase

# Find — assign the result; a "where" clause filters the records
queryResult = find all records in students in schoolDatabase where studentAge > 10
say queryResult.count                # number of records returned
say queryResult.first.studentName    # first record
say queryResult.isEmpty              # true when nothing matched

# Update — a "where" condition is required; to change every record say
# "update all records"
update students in schoolDatabase:
    set studentAge = 11 where studentName == "Anika"

update all records in students in schoolDatabase:
    set studentAge = 11

# Delete — a "where" condition is required; "delete all records" removes everything
delete records from students in schoolDatabase where studentName == "Anika"

# Close the database when you are done with it
close the database schoolDatabase
```

Rules the interpreter enforces:

- `update` and `delete` reject a statement with no `where` condition and no
  explicit `all records` — accidental bulk changes are parse errors, not
  surprises.
- Results are lists of records (a record behaves like a dictionary:
  `student.studentName`). Every result supports `.count`, `.first`, `.last`
  and `.isEmpty`; `number of records in queryResult` works too.
- For cases the structured forms do not cover you can still run SQL directly:
  `query schoolDatabase with "SELECT ... WHERE age > ?" parameters [10]` —
  the `?` placeholders and a `parameters [...]` list keep your database safe
  from SQL injection.

---

## 12. Classes and objects

```sepl
define a class called Student:
    give it a property called studentName
    give it a property called studentAge

    define a task called greet:
        receive prefix with default value "Hi"
        return prefix + " " + studentName
```

Use it:

```sepl
create a Student called studentOne
studentOne.studentName = "Anika"
say studentOne.greet()               # Hi Anika
```

Constructors and inheritance:

```sepl
define a class called Person:
    give it a property called personName

    constructor:
        receive personName
        say "Person created: " + personName

define a class called Employee extends Person:
    give it a property called employeeId

create an Employee called employeeOne("Anika")
employeeOne.employeeId = "E001"
```

---

## 13. Modules and importing

Split your program into files, or use Python modules:

SEPL module files (a file called `mathematics.se` in the same folder):

```sepl
define a task called square:
    receive value
    return value * value
```

Use it:

```sepl
use the mathematics module
say mathematics.square(6)      # 36
```

Python modules:

```sepl
import math
say math.sqrt(144)

from datetime import datetime
say datetime.now()

from math import *             # import everything
```

---

## 14. Errors: try, raise, and error codes

```sepl
try:
    result = 10 / 0
if an error occurs:
    say "Something went wrong"

try:
    badValue = convert "notanumber" to number
if an error occurs as errorMessage:
    say "That failed: " + errorMessage

raise an error saying "custom error"
```

When something goes wrong, SEPL prints a clear report and also writes it
to a file called **`errors.log`** next to your program:

```
[E2000] SEPL Error: The name `undefinedVariable` has not been defined.
  Line: 2
  Column: 8
  Expected: Assign a value to the variable before using it
  Source:
    1 | define a task called innerTask:
  > 2 |     x = undefinedVariable + 1
    3 |
       |        ^
  Call stack:
    in task 'innerTask' (line 5)
    in task 'outerTask' (line 7)
```

- The **`[Exxxx]` code** tells you the kind of problem:
  - `E1000` — the program text could not be understood (syntax)
  - `E2000` — a name was not defined; `E2001` — a task was not found
  - `E2010` — divided by zero; `E2020` — wrong type (number expected)
  - `E2100` — other runtime problem (including GUI element problems)
  - `E5000` — the error was raised by the program itself
- The **source block** shows the lines around the problem with `>` and a caret `^`.
- The **call stack** shows which task called which task.
- In a terminal the report is colored like Rust errors: the header in bold red,
  the `>` marker in blue, line numbers dimmed and the caret in red. Colors turn
  off automatically when the output is piped or `NO_COLOR` is set, and
  `errors.log` always stores the plain text.
- In GUI programs the same report appears in a dialog with a **Copy** button,
  and it is printed to the console and saved to `errors.log`.

---

## 15. GUI programs

SEPL ships with a full desktop GUI (wxPython). Run GUI programs the same
way: `python sepl.py myapp.se`. A window opens when you call
`run the event loop`.

### The three golden rules

1. **`create`** is used **only** for windows and layouts.
2. **`add`** is used for **every other GUI element** — controls, tabs,
   menus, toolbars, statusbars.
3. **`when`** is used for **every event binding** — buttons, boxes,
   lists, and windows too.

### Windows

```sepl
create a window called mainWin
set its title to "My App"
set its size to 800 by 600
center the window mainWin
set mainWin position to 100 by 50      # move it (left, top)
autofit the window mainWin             # resize to fit the contents
maximize the window mainWin            # also: minimize the window, restore the window
hide the window mainWin                # show it again with: show the mainWin
hide btnGo                             # widgets too (also: focus, destroy)
set sb field widths to [200, -1]       # statusbar column widths
show the mainWin                            # windows start hidden
run the event loop                      # keeps the app open

set its icon to "app.ico"               # window/taskbar icon
set its opacity to 200                  # 0 (invisible) to 255 (solid)
set its resizable to false              # lock the window size
set its on top to true                  # keep it above other windows
set its fullscreen to true              # full screen (and back with false)
set its min size to 300 by 300          # smallest allowed size
set its max size to 600 by 600          # largest allowed size

say position in mainWin                 # left, top (a list of 2 numbers)
say size in mainWin                     # width, height (a list of 2 numbers)
say maximized in mainWin                # true/false
say minimized in mainWin                # true/false
```

### Dialog windows (subwindows)

```sepl
create a dialog called aboutDlg         # or: create a window called aboutDlg as a dialog
add a label called aboutLbl to aboutDlg
set aboutLbl caption to "My App v1.0"
show the aboutDlg as a dialog               # waits until the dialog is closed
                                        # (works inside a `when` handler too)
close the window aboutDlg               # inside the dialog: closes it and returns
r = the dialog result                   # after it closes: "ok", "cancel",
                                        # "yes" or "no" (from any buttons used)
```

### Layouts (arranging things)

Layouts stack things vertically, lay them out horizontally, use a grid,
scroll, or make notebook tabs:

```sepl
create a vertical layout called mainCol on mainWin
create a horizontal layout called buttonRow on mainCol
create a grid layout called formGrid on mainCol
create a scrollable layout called scrollArea on mainCol
create a tab layout called sections on mainCol
add a tab called tab1 saying "Details" to sections
remove a tab called tab1 from sections     # remove one again
```

Everything added to a vertical layout stacks top to bottom; a horizontal
layout places things side by side. Elements can be aligned:

```sepl
add a button called okBtn to buttonRow aligned right
```

(`aligned left`, `aligned right`, `aligned center`, `aligned top`,
`aligned bottom`.)

### Widgets

```sepl
add a label called greeting to mainCol
set greeting caption to "Welcome!"
add a heading saying "Big title" to mainCol
add a text box called nameBox to mainCol
add a text area called notesBox to mainCol
add a button called okBtn to mainCol
add a checkbox called agreeBox to mainCol
add a dropdown called fruitChoice to mainCol
set fruitChoice items to ["Apple", "Banana", "Cherry"]
add a slider called volumeSlider to mainCol
add a spinner called countSpinner to mainCol
add a progress bar called downloadBar to mainCol
set downloadBar value to 40
add a list called colorList to mainCol
set colorList items to ["Red", "Green", "Blue"]
add a list view called priceList to mainCol
add a column saying "Item" to priceList with width 170
add a column saying "Price" to priceList
add a row with ["Apples", "1.20"] to priceList
set priceList "Price" column width to 100
set priceList grid lines to on
add a tree called categoryTree to mainCol
add a branch called fruitsBranch saying "Fruits" to categoryTree
add a leaf saying "Apple" to fruitsBranch
add an image called logoPic to mainCol
set logoPic image to "logo.png"
add an image saying "banner.png" to mainCol
scale the image logoPic to 64 by 32     # resize the shown picture
add a separator to mainCol
add a radio button called sizeOption saying "Small" to mainCol
                                        # radio buttons in the same window
add a radio button called sizeOption2 saying "Big" to mainCol
                                        # form a group: picking one deselects
                                        # the others; `value in` is true/false
add a three state checkbox called maybeBox to mainCol
                                        # value can also be "unknown"
add a date picker called dueDate to mainCol
                                        # value in: "YYYY-MM-DD"
add a date picker called dueDate with format "DD-MM-YYYY" to mainCol
                                        # any DD/MM/YY(YY) order; values in
                                        # and out use that format
add a font picker called fontPick to mainCol
                                        # value in: the chosen font's name
add a color picker called colorPick to mainCol
                                        # value in: "#RRGGBB"
```

Reading and changing widgets:

```sepl
say text in nameBox                # what the user typed
say value in agreeBox              # true/false for a checkbox
say value in volumeSlider          # number for slider/spinner/progressbar
say value in fruitChoice           # the chosen item
say selection in colorList         # the selected item in a list
say text in sections               # the selected tab's title (tab layout)
say value in sections              # the selected tab's number (from 1)
say text in fileTable              # the selected row's first column
say text in dirTree                # the selected tree item's text
say value in wrapItem              # a checkable menu item's check state
say item count in colorList        # how many items a list/dropdown/list view has
say selected row in fileTable      # the whole selected row as a list of columns
say selected number in fileTable   # the selected row's number (from 1)
say field 2 of statusBar           # a statusbar field's text
say scroll in scrollArea           # a scrollable layout's scroll position
say the clipboard                  # text another program copied
copy "hello" to the clipboard      # put text on the clipboard
say the mouse position             # left, top of the mouse (a list of 2 numbers)
say position in okBtn              # a widget's left, top
say size in okBtn                  # a widget's width, height

set nameBox text to "type here"
set okBtn caption to "Go"
set downloadBar value to 80
set colorList items to ["Cyan", "Magenta"]
set logoPic image to "other.png"   # change the picture an image shows
set greeting font to "Arial" size 14 bold italic
set greeting background to "yellow"
set greeting color to "red"        # the text color
set totalBox text to aligned right # align the text in a text box or area:
                                   # left, right or center (stays for new text)
set totalBox text to "Total:" aligned right   # set it and align in one go
show greeting
hide greeting                      # also works on layouts and windows
set okBtn enabled to false         # grey it out; enable again with `true`
set totalBox editable to false     # read-only: user cannot type in it, but
                                   # `set totalBox text to` still works
set okBtn tooltip to "Saves the file"
                                   # hover text; menu items and toolbar
                                   # tools take tooltips too
set colorList value to 2           # select row 2 of a list view (from 1)
set fileTable row 1 to ["Milk", "2.50"]
                                   # replace a list view row's columns
remove row 2 from colorList        # remove one row/item from a list,
                                   # dropdown or list view
insert "Cyan" into colorList at 1  # insert an item at a position
sort fileTable by column 2         # sort a list view by a column
set the scroll of scrollArea to 0 by 100
                                   # scroll a scrollable layout (x by y)
move to the next control in mainWin
move to the previous control in mainWin
                                   # keyboard focus navigation (like Tab)
show the busy cursor               # hourglass while working
show the normal cursor             # back to normal
focus nameBox                      # give it the keyboard focus
destroy oldPanel                   # remove a widget or layout for good
                                   # (windows use `close the window` instead)
```

### Each widget, one by one

Every widget follows the same shape: **add** it, **set** its properties,
**read** it with `text in` / `value in` / `selection in`, and **react**
with `when ... is ...:`. This section lists each one's own forms.

#### Label and heading

```sepl
add a label called greeting to mainCol
set greeting caption to "Welcome, Anika!"     # or: set greeting text to ...
set greeting font to "Arial" size 14 bold italic   # bold/italic optional
set greeting background to "yellow"           # the label's box
set greeting color to "red"                   # the text color
add a heading saying "Settings" to mainCol    # a bold title line
```

#### Text box and text area

```sepl
add a text box called nameBox to mainCol
set nameBox text to "type here"
set nameBox width to 220                      # pixels
set nameBox text to "Total:" aligned right    # left | right | center
set nameBox editable to false                 # read-only display
say text in nameBox                           # what the user typed
when nameBox is entered:                      # Enter pressed in the box
    say "You typed " + text in nameBox
when nameBox is changed:                      # every keystroke
    set statusBar text to "typing..."

add a text area called notesBox to mainCol    # multi-line
set notesBox text to "line one\nline two"
```

#### Button

```sepl
add a button called okBtn to mainCol
set okBtn caption to "OK"
set okBtn background to "#A5D6A7"
set okBtn enabled to false                    # greyed out, no clicks
set okBtn tooltip to "Saves your work"
when okBtn is clicked:
    say "clicked"
```

#### Checkbox and three state checkbox

```sepl
add a checkbox called agreeBox to mainCol
set agreeBox caption to "I agree"
set agreeBox checked to true                  # tick it from code
say value in agreeBox                         # true / false
when agreeBox is changed:
    say value in agreeBox

add a three state checkbox called maybeBox to mainCol
say value in maybeBox                         # true / false / "unknown"
```

#### Radio button

```sepl
add a radio button called sizeSmall saying "Small" to mainCol
add a radio button called sizeBig saying "Big" to mainCol
                                              # radios in the same window
                                              # form a group: picking one
                                              # deselects the others
set sizeSmall checked to true
say value in sizeSmall                        # true for the picked one
when sizeBig is changed:
    say "Big picked"
```

#### Dropdown

```sepl
add a dropdown called fruitChoice to mainCol
set fruitChoice items to ["Apple", "Banana", "Cherry"]
set fruitChoice value to "Banana"             # pick by text (or by number)
say value in fruitChoice                      # the chosen item's text
when fruitChoice is changed:
    say "Picked: " + value in fruitChoice
```

#### List

```sepl
add a list called colorList to mainCol
set colorList items to ["Red", "Green", "Blue"]
say selection in colorList                    # the selected item
say item count in colorList                   # 3
set colorList value to 2                      # select row 2 (from 1)
insert "Cyan" into colorList at 1             # insert at a position
remove row 2 from colorList                   # remove one item
when colorList is changed:
    say "Chosen: " + selection in colorList
```

#### Slider, spinner and progress bar

```sepl
add a slider called volumeSlider to mainCol
set volumeSlider value to 40                  # 0..100
say value in volumeSlider                     # a number

add a spinner called countSpinner to mainCol
set countSpinner value to 1                   # arrow buttons + typing

add a progress bar called downloadBar to mainCol
set downloadBar value to 65                   # 0..100
when volumeSlider is changed:
    set downloadBar value to value in volumeSlider
```

#### List view

```sepl
add a list view called priceList to mainCol
add a column saying "Item" to priceList with width 170
add a column saying "Price" to priceList
add a row with ["Apples", "1.20"] to priceList
add a row with ["Bananas", "0.90"] to priceList
set priceList "Price" column width to 100     # one column's pixel width
                                              # (-1 auto-fits the content)
set priceList grid lines to on                # row/column lines
set priceList row 2 to ["Pears", "1.40"]      # replace a row's columns
set priceList value to 1                      # select row 1
sort priceList by column 2                    # sort by a column
say selected row in priceList                 # ["Apples", "1.20"]
say selected number in priceList              # the row's number (from 1)
say text in priceList                         # the selected row's 1st column
when priceList is changed:
    say "Row picked"
when priceList is rightclicked:
    show the menu viewMenu at the mouse       # context menu on a row
```

#### Tree

```sepl
add a tree called categoryTree to mainCol
add a branch called fruitsBranch saying "Fruits" to categoryTree
add a leaf saying "Apple" to fruitsBranch
add a leaf saying "Banana" to fruitsBranch
add a branch called vegBranch saying "Vegetables" to categoryTree
add a leaf saying "Carrot" to vegBranch
say text in categoryTree                      # the selected item's text
when categoryTree is changed:
    say "Tree: " + text in categoryTree
when categoryTree is expanded:                # also: collapsed
    say "branch unfolded"
```

#### Image

```sepl
add an image called logoPic to mainCol
set logoPic image to "logo.png"               # swap the picture any time
scale the image logoPic to 64 by 32           # resize the shown picture
say text in logoPic                           # the file path it shows
```

#### Date, font and color pickers

```sepl
add a date picker called dueDate to mainCol
say value in dueDate                          # "YYYY-MM-DD"
add a font picker called fontPick to mainCol
say value in fontPick                         # the chosen font's name
add a color picker called colorPick to mainCol
say value in colorPick                        # "#RRGGBB"
```

#### Code editor

```sepl
add a code editor called codeBox to mainCol
set codeBox text to "def greet():"            # the whole content
set codeBox theme to "monokai"                # light | dark | monokai | qbasic
set codeBox language to "python"              # sepl | python | plaintext |
                                              # markdown
set codeBox font to "Courier New" size 12
set codeBox editable to false                 # read-only viewer
say text in codeBox                           # the full text
say caret line in codeBox                     # the cursor's line (from 1)
say caret column in codeBox                   # and column (from 1)
go to line 10 in codeBox                      # move the caret there
select from 1 to 10 in codeBox                # highlight a character range
undo in codeBox
redo in codeBox
cut in codeBox
copy in codeBox
paste in codeBox
select all in codeBox
when codeBox is textchanged:                  # fires after typing pauses
    set statusBar text to "Modified"
when codeBox is caretmoved:
    call updateCaret()
```

#### Markdown viewer and web view

```sepl
add a markdown viewer called docView to mainCol
set docView text to "## Notes\n- renders\n- markdown"

add a web view called helpView to mainCol
set helpView text to "<h2>Help</h2>"          # HTML content
set helpView text to "https://example.com"    # or a URL
```

#### Separator

```sepl
add a separator to mainCol                    # a thin dividing line
```

### Menus, toolbar, statusbar

```sepl
add a menu called fileMenu saying "&File" on mainWin
add a menu item saying "&Open..." with shortcut "Ctrl+O" to fileMenu:
    say "Open clicked!"
add a menu item called saveItem saying "&Save" to fileMenu:
    call doSave()
add a submenu called recentsMenu saying "&Recent files" to fileMenu
add a menu separator to fileMenu
clear the menu recentsMenu          # remove the items (e.g. before rebuilding)

add a toolbar called mainToolbar on mainWin
add a tool called saveTool saying "Save" with icon "save" with shortcut "Ctrl+S" to mainToolbar:
    call doSave()
add a separator to mainToolbar

add a statusbar called statusBar on mainWin with 2 fields
set statusBar text to "Ready"
set statusBar text to "Saved!" in field 2
say field 2 of statusBar             # read one field back
set statusBar field widths to [-1, 120]
                                     # pixel widths; -1 fills the rest
```

Naming a menu item (`called saveItem`) lets you change it later. Menu
items can be **checkable** and can be **enabled/disabled**:

```sepl
add a checkable menu item called wrapItem saying "Wrap text" to viewMenu:
    if value in wrapItem:
        set statusBar text to "Wrapping on"
    otherwise:
        set statusBar text to "Wrapping off"

set wrapItem checked to true         # put a check mark on it
set wrapItem checked to false        # remove it
say value in wrapItem                # true/false — the check state

set saveItem enabled to false        # grey it out (clicks do nothing)
set saveItem enabled to true         # back to normal
```

Menu items can also be **radio items** — checking one unchecks the others
in the same menu — and can be removed or renamed while the program runs:

```sepl
add a radio menu item called smallItem saying "&Small" to viewMenu:
    call setZoom(1)
add a radio menu item called bigItem saying "&Big" to viewMenu:
    call setZoom(2)

set smallItem value to true          # select it (the others deselect)
say value in smallItem               # true/false
set smallItem text to "S&mall icons" # rename it
set smallItem tooltip to "Use small icons"
remove the menu item smallItem       # take it out of the menu
```

A menu can be shown **as a popup** wherever the mouse is (a context
menu, typically from a right-click):

```sepl
when priceList is rightclicked:
    show the menu viewMenu at the mouse
```

A checkable item's check mark is toggled **before** its handler runs, so
inside the handler `value in wrapItem` is already the new state.

The `&` marks the Alt-shortcut letter (`&File` shows as "File" with Alt+F).
Toolbar icons are built in: `"file"`, `"open"`, `"save"`, `"save-as"`,
`"quit"`, `"run"`, `"delete"` and more.

Menu items built in a loop (a Recent-files list, for example) can read
which item was clicked with `the menu item text`:

```sepl
for each r in recents:
    add a menu item saying r to recentsMenu:
        openTheFile(the menu item text)
```

### Events — `when`

Use `when ... is ...:` with any event word:

```sepl
when okBtn is clicked:
    say "Clicked!"

when nameBox is entered:            # user pressed Enter in the box
    say "You typed: " + text in nameBox

when agreeBox is changed:
    say value in agreeBox

when nameBox is focused:
    pass
when nameBox is unfocused:
    pass
when okBtn is doubleclicked:
    pass
when nameBox is keypressed:
    pass
when okBtn is hovered:              # the mouse enters the control
    pass
when okBtn is unhovered:            # the mouse leaves it
    pass
when mainWin is resized:
    pass
when mainWin is closed:             # runs before the window closes
    pass
when mainWin is rightclicked:       # right button; widgets too
    pass
when mainWin is activated:          # window became the active one
    pass
when mainWin is deactivated:        # window lost the active state
    pass
when mainWin is minimized:          # window was minimized
    pass
when mainWin is restored:           # window came back
    pass
when categoryTree is expanded:      # a tree branch was opened
    pass
when categoryTree is collapsed:     # a tree branch was closed
    pass
when the app is idle:               # runs whenever nothing else happens
    pass
when files are dropped on mainWin:  # user dragged files onto the window
    for each f in the dropped files:
        say f
```

`bind X to event:` is a shorthand for `when X is event:` — both do the
same thing:

```sepl
bind okBtn to clicked:
    say "Clicked via bind!"
```

For code editors there are also `textchanged` (fires after the user stops
typing) and `caretmoved` (fires when the cursor moves):

```sepl
when myEditor is caretmoved:
    say caret line in myEditor
    say caret column in myEditor
```

The **Tab key** moves the keyboard focus between the controls of a window,
like in any professional application.

`run the event loop` can name the window to show:
`run the event loop for mainWin`.

### Timers

```sepl
after 500 milliseconds:               # run once, half a second from now
    say "time is up"                  # (also: seconds, minutes)

every 2 seconds called ticker:        # run again and again until stopped
    say "tick"

stop the timer ticker                 # stop it (name is required for `every`)
```

### Dialogs and message boxes

```sepl
name = ask a question saying "What is your name?"
answer = ask ok cancel saying "Continue?"
answer = ask yes no cancel saying "Save changes?"
answer = ask retry cancel saying "Retry?"
answer = ask for text saying "Enter a value"
answer = ask for a number saying "How many?"
answer = ask for password saying "Password:"
answer = ask for long text saying "Describe the issue:"
answer = ask from choices ["Red", "Green", "Blue"] saying "Pick one:"
ask for text called userLabel            # these ask and put the answer
ask for a number called userAge          # straight into the named variable
ask for a boolean called userAgrees      # (yes/no -> true/false)
pickedFile = the file to open
saveFile = the file to save

show an info saying "All done!"
show a warning saying "Careful!"
show an error saying "That went wrong"
```

The `ask yes no cancel` dialogs return `"yes"`, `"no"` or `"cancel"`.

### The code editor widget

A full programming editor (Scintilla) with line numbers, code folding,
and syntax highlighting:

```sepl
add a code editor called codeBox to mainCol
set codeBox theme to "monokai"        # light, dark, monokai, qbasic
set codeBox language to "python"      # sepl, python, plaintext, markdown
set codeBox font to "Courier New" size 12
say caret line in codeBox
say caret column in codeBox
go to line 10 in codeBox
select from 1 to 10 in codeBox      # highlight a character range
undo in codeBox
redo in codeBox
cut in codeBox
copy in codeBox
paste in codeBox
select all in codeBox
```

### The markdown viewer and web view

```sepl
add a markdown viewer called docView to mainCol
set docView text to "# Hello — this **renders**."
add a web view called webView to mainCol
set webView text to "<html><body><h1>Embedded HTML</h1></body></html>"
set webView text to "https://mistral.ai"      # loads a web page
```

---

## 16. Running programs and the JIT compiler

```
python sepl.py program.se          # run normally
python sepl.py --jit program.se    # compile to Python first, then run
python sepl.py --debug program.se  # show full Python tracebacks on errors
python sepl.py --version           # print the version (or: python sepl.py -V)
```

The Nim build takes the same scripts:

```
sepl program.se                    # run normally (GUI in a browser)
sepl --version                     # print the version
sepl --web [port] program.se       # force the web server, see below
```

`--jit` translates the SEPL program into a real Python file
(`program_jit.py`) and runs it — typically 8 to 9 times faster for heavy
loops. Statements the compiler does not know simply fall back to the
interpreter, so everything works the same.

You can also run other programs from your code:

```sepl
call runProgram("tools/helper.se")    # run another SEPL file
call runJIT("examples/bench.se")      # run another file with the JIT
call runProgramNewCli("tools/helper.se")   # run in a new terminal window (Windows)
call runJITNewCli("examples/bench.se")     # JIT in a new terminal window (Windows)
call runProgramSilent("tools/helper.se")   # run hidden: no window, no output
```

A program's working folder is the folder the program file lives in, so
files and databases are created beside it.

### Compiling SEPL for distribution

You can turn SEPL into a single standalone program (no Python needed on
the target machine) with [Nuitka](https://nuitka.net):

```
pip install nuitka
```

Then compile (Windows command prompt):

```
python -m nuitka ^
    --mode=onefile ^
    --output-dir=build ^
    sepl.py
```

On macOS and Linux, use `\` instead of `^` at the end of each line:

```
python -m nuitka \
    --mode=onefile \
    --output-dir=build \
    sepl.py
```

The finished program appears as `build\sepl.exe` (Windows) or
`build/sepl.bin` (macOS/Linux). Copy that one file to any computer —
no Python installation, no pip packages — and run SEPL programs with it:

```
sepl.exe myprogram.se
```

Notes:

- wxPython is bundled automatically, so GUI programs (including
  `examples/editor.se`) work in the compiled version.
- The first start of a `--onefile` program is a little slower, because it
  unpacks itself; later starts are faster.

### Running with the GUI in a browser (`sepl --web`)

The Nim runtime has no desktop GUI. When a program uses the GUI — any
window, control, menu, timer — sepl starts a small web server and streams
only the GUI to a thin client in your browser, while the program itself
keeps running natively in the sepl process: real files on disk, file-backed
databases, subprocesses, the full stdlib.

```
sepl examples/calculator.se               # starts the server automatically
sepl --web examples/calculator.se         # force it (default port 8765)
sepl --web 9000 examples/calculator.se    # choose the port
```

This prints `SEPL web server running at http://localhost:8765`. Open that
address in a browser and the window appears; buttons, menus, edits
and dialogs all work, but every handler runs on the server. The main
window (the first one the program shows) fills the whole browser window —
any size the program sets is ignored; extra windows float and keep their
size.

What this means:

- The GUI statements are translated into commands sent over a WebSocket;
  the browser page renders them on top of the DOM, and reports clicks, edits and other events back.
- `text in X`, `value in X` and friends round-trip to the browser, so
  handlers can read exactly what the user sees.
- File and folder dialogs use the browser's own pickers: **Open** shows the
  file picker — if a file of that name exists next to the program it opens
  that, otherwise the picked file is uploaded and kept under
  `sepl-uploads/`; **Save** (Chromium) uses the browser's save picker and
  the program writes the picked name next to the program. `ask`/message
  boxes use the browser's `prompt`/`confirm` and dialogs; the color picker
  uses the browser's color input.
- Files, databases and `runProgram` operate on the machine running sepl,
  not the browser — the browser never touches the disk.
- The server binds to `127.0.0.1` only and serves a single client; it is
  meant for running your own programs locally, not for serving apps to
  other machines.
- If the port is busy, sepl tries the next nine ports automatically.

---

### The console runtime in Rust (`rust/`)

`rust/` holds a standalone SEPL interpreter written in Rust. It needs no
Python, no wx and no browser: it is one native binary for scripts,
automation, systems work and serving websites (see the next section).

Build it (any machine with [Rust](https://rustup.rs)):

```
cd rust
cargo build --release
```

The binary lands at `rust/target/release/sepl` (or
`rust\target\release\sepl.exe` on Windows). Run programs:

```
sepl examples/test.se
sepl --version
sepl --http 8080 pages          # serve a folder of SEPL pages
sepl --fcgi 9000 pages          # FastCGI for nginx/Apache
```

What it runs — the whole console language, verified by the full test
suite (`sepl examples/test.se` prints ALL TESTS PASSED):

- say (with colors and `end with`), cls, ask dialogs on the terminal
- variables, numbers (whole and decimal, exact big integers), text,
  lists, dictionaries, nothing, booleans
- if / otherwise if / otherwise, repeat times/while/until, for each,
  skip this repetition, stop repeating
- define a task (receive, defaults, return, call, keyword arguments)
- classes: properties, constructor, extends (inherited tasks)
- errors: try, if an error occurs [as name], raise an error
- files and directories: read/write/append the file, fileExists,
  makeDirectory, copyFile, moveFile, deleteFile, fileSize, listDirectory
- databases: the same statements as sepl.py, stored in the database
  file; `query db with "SELECT ... WHERE col ?" parameters [...]`
  supports the SELECT subset the tests use
- modules: `use the x module` (SEPL files) and Python-style imports of
  math, string, os and datetime (emulated natively)
- the full stdlib function table: text, math, date, list, file and
  system helpers

What it does not do: GUI statements raise a friendly, catchable SEPL
error ("needs a screen"), so GUI programs fail cleanly and mixed
programs skip their GUI parts — exactly like sepl.py on a headless
machine. Databases use a simple file store rather than SQLite, so the
files are not byte-compatible with sepl.py's .db files.

It is also fast: the test suite runs in ~30 ms, about ten times faster
than sepl.py.

### Websites with SEPL pages (`rust/` FastCGI)

The Rust runtime can serve whole websites from `.se` pages — you write
only SEPL, never HTML, CSS or JavaScript. Each `.se` file in the pages
folder is one page; the runtime renders the complete HTML for every
statement you put on the page.

**Themes.** By default every page is styled with
[Bootstrap](https://getbootstrap.com/) (loaded from a CDN) plus a small
built-in compatibility layer that dresses the app shell and components
to match. Two other themes ship with the runtime — one line switches:

```sepl
set the theme to "bootstrap"   # the default
set the theme to "7"           # a Windows 7 window, styled by 7.css
set the theme to "plain"       # the built-in minimal stylesheet
```

The plain theme is deliberately minimal — flat colours, hairline
borders, no gradients or shadows — typography does the work, it follows
the reader's light or dark mode automatically, and every component
collapses cleanly on a phone. All themes are responsive.

**Writing it the way you think.** The dialect accepts plain sentences
wherever there is no ambiguity:

```sepl
set total to 5                       # or: total = 5
if name is empty:
    ...
if name is not empty:
    ...
if total is bigger than 3:           # or is smaller than, is at least, is at most
    ...
greeting = "Hi" joined with " there"
say convert total + 5 to text        # no parentheses needed
```

`contains` reads the same everywhere — a substring in text, a member in
a list, a key in a dictionary — and statements may start with a capital
(`Say "Hello"`). Words like `error`, `current`, `value`, `text` and
`list` work as variable names. Removing follows one rule set:
`remove row 2 from scores` (by position), `remove "Rahul" from scores`
(by value), `remove key "a" from d` (a dictionary key).

Try it without any web server:

```
sepl --http 8080 rust/pages     # then open http://localhost:8080/
```

For real hosting, run it as a FastCGI responder and point nginx, Apache
or Caddy at it — the PHP-style deployment:

```
sepl --fcgi 9000 /var/www/mysite
```

nginx, for example:

```
location ~ \.se$ {
    fastcgi_pass 127.0.0.1:9000;
    include fastcgi_params;
}
location / {
    rewrite ^ /index.se last;
}
```

Apache 2.4+ (mod_proxy_fcgi — enable `proxy` and `proxy_fcgi`):

```
ProxyPassMatch ^/(.*\.se)$ fcgi://127.0.0.1:9000/var/www/mysite/$1
```

Routing: `/` serves `index.se`, `/about.se` serves `about.se`, a
request for a folder uses its `index.se`, and requests cannot escape
the pages folder. Pages that fail render a plain error page (HTTP 500)
showing the line number.

The page language — the same SEPL you already know, plus these
statements and reads:

```sepl
# what the page shows
set the page title to "My site"
put a heading saying "Hello" with level 1        # level 1 to 6
put a paragraph saying "Plain text on the page."
put "Any expression here: " + 40 + 2              # a paragraph
put a notice saying "Saved."                      # a green callout box
put a warning saying "Wrong password."            # an amber one
put an error saying "That failed."                # a red one
put a link to "/other.se" saying "Go there"
put an image with source "/logo.png" saying "The logo"
put a list with ["one", "two", "three"]
put a table with [["Name", "Age"], ["Anika", 10]]  # first row = headings

# forms — the form posts back to the same page by default
start a form
put a text box called "name" saying "Your name"
put a password box called "pass" saying "Password"
put a text area called "msg" saying "Message"
put a dropdown called "colour" with ["red", "green", "blue"]
put a date picker called "due" saying "Due date"      # a real date widget
put a checkbox called "agree" saying "I agree"
put a submit button saying "Send"
end the form

# reading the request
who = the posted value "name"        # from a form POST
what = the query value "q"           # from ?q=... in the address
where = the request path             # e.g. "/guestbook.se"
how = the request method             # "GET" or "POST"
which = the cookie value "theme"     # a cookie the browser sent

# sessions — remember each visitor; the cookie is handled for you
set the session "user" to who
user = the session "user"
me = the session id                  # the visitor's session id

# flash messages — shown once on the NEXT page, then gone
set the flash "notice" to "Saved."   # then redirect; the next page reads it
note = the flash "notice"            # reading it clears it

# professional session care
renew the session id                 # fresh id, same data (call it on login,
                                     # to stop session fixation)
destroy the session                  # log out: all data gone (also: clear
                                     # the session / end the session)

# go to another page instead of showing this one (a redirect)
go to "/thanks.se"

# controlling the answer itself — APIs, downloads, anything
set the response type to "application/json"   # the page becomes raw JSON
set the response code to 404                  # any status you need
set the header "X-Powered-By" to "SEPL"       # any response header
put raw convert data to json                  # write without escaping
put raw "<hr>"                                # escape hatch for markup
send the file "reports/q1.pdf"                # a file download

# more reads from the request
agent = the header value "User-Agent"         # any request header
ip = the visitor address                      # e.g. "203.0.113.7"
raw = the raw body                            # the un-parsed request body

# passwords — salted PBKDF2 hashing, PHP's password_hash style
safe = passwordHash("secret")                 # store this, never the password
if passwordOk(pass, safe):                    # check a login
    ...
```

`say` inside a page simply puts a paragraph on it, and `go to` stops the
page and sends the browser to the other address. Sessions keep working
across page loads; the first `set the session` hands the browser a
cookie automatically.

**Modular pages.** Bigger sites share pieces — a header, a footer, a
menu. Any page can run another page's statements inline, with the same
variables, PHP-include style:

```sepl
put the page "header.se"
... the page's own content ...
put the page "footer.se"
```

The included file is read from the pages folder (it cannot escape it),
and includes can nest — this is how you build a site from shared parts
instead of repeating yourself on every page.

**Pretty URLs and one page for many.** `/user/42` needs no separate
file: the runtime walks up the address until it finds a page —
`user/42.se`, then `user.se`, then `index.se` — and hands the rest to
the page as path pieces:

```sepl
pieces = the path pieces            # for /user/42 this is a list: ["42"]
say pieces.first                    # "42"
```

Two small page helpers: `put an empty line` makes a visual gap, and
`end the page` (or `stop the page`) stops rendering right there:

```sepl
put a paragraph saying "one"
put an empty line                    # a visual gap
end the page                         # stop rendering here
```

**Uploads.** `put a file box called "photo" saying "Choose a picture"`
puts a file picker in the form. When the form arrives, files are saved
into an `uploads/` folder next to the pages:

```sepl
where = the uploaded file "photo"    # "uploads/photo.png" — saved for you
name = the uploaded name "photo"     # what the visitor's file was called
put an image with source "/" + where saying "Your upload"
```

**Files on the site.** Non-page files in the pages folder (images,
stylesheets, PDFs...) are served directly with the right type — so
`put an image with source "/logo.png"` just works. Pages (.se) and
databases (.db) are never served raw, and dot-folders (where the
sessions live) are hidden.

**Sessions live on disk.** Sessions are stored in a `.sessions` folder
next to the pages, so they survive a restart and work across several
FastCGI processes. They expire after a day of inactivity by default;
one line changes that, and the expiry slides with each visit:

```sepl
keep the session for 7 days          # days, weeks, hours, minutes, seconds
```

**Your own error page.** Add `error.se` to the pages folder and every
failed page shows it (with the right status) instead of plain text:

```sepl
put a paragraph saying the error message
put a paragraph saying "line " + the error line
```

**Layouts — one frame for the whole site.** Instead of including a
header and footer on every page, write the frame once and let each page
render inside it. Wherever `put the page content` stands in the layout,
the page's own content appears (inserted as it is — never escaped):

```sepl
# layout.se — the site's frame
put the page "header.se"
put the page content
put the page "footer.se"
```

```sepl
# any page — one line opts in
set the layout to "layout.se"
```

**Settings from the environment.** Configuration (ports, paths, keys)
stays out of the pages:

```sepl
dbPassword = the setting "APP_DB_PASSWORD"
```

**Safety defaults, no configuration needed.** Every page gets
`X-Content-Type-Options`, `X-Frame-Options` and `Referrer-Policy`
headers; every form automatically carries the session's security token
and a POST without it is refused (403) — cross-site form forgeries just
fail. Behind an HTTPS reverse proxy (nginx/Apache/Caddy), the session
cookie gains its `Secure` flag automatically. Uploads are capped at
32 MB (413 beyond that), databases are saved atomically (a crash mid-
write cannot corrupt one), and the server binds to `127.0.0.1` unless
you say otherwise.

**Running it like a service.** The server binds `127.0.0.1` by default;
put nginx (with HTTPS) in front and point it at the FastCGI port. Each
request writes one access-log line (address, request, status, time) —
`--quiet` turns them off, `--host 0.0.0.0` serves other machines:

```
sepl --fcgi 9000 /var/www/myapp/pages
sepl --http 8080 pages --host 0.0.0.0 --quiet
```

**Starting a new app.** One command scaffolds a well-formed folder:

```
sepl new myapp
cd myapp
sepl --http 8080 pages
```

That creates `pages/index.se`, `pages/layout.se`, `pages/error.se`, the
shared `header.se`/`footer.se` and a README. While you work, check a
page for mistakes without running it:

```
sepl --check pages/index.se
```

**Apps that look like apps.** Beyond framed pages, the pages language
can build a full admin-style application shell — top bar, sidebar,
dashboard cards — in plain SEPL. `rust/admin-demo/` is a working
example (run it with `sepl --http 8080 rust/admin-demo/pages`):

```sepl
# layout.se — the app frame every page renders inside
put an app bar saying "MediBED"              # the blue top bar with the name
put the user chip saying the session "user"  # who is signed in, top right

start the sidebar
put a text box called "search" saying ""
put a link to "/index.se" saying "Dashboard"
put a link to "/doctors.se" saying "Doctors"
end the sidebar

put the page content
```

```sepl
# any app page — heading, subtitle, breadcrumb, stat cards
put a heading saying "Dashboard" with level 1
put a subtitle saying "Welcome to the admin dashboard"
put a breadcrumb with ["MediBED", "Dashboard"]

put a stat card saying doctors.count with label "Registered Doctors"
put a stat card saying nurses.count with label "Registered Nurses"
put a stat card saying patients.count with label "Registered Patients"
put a stat card saying receptionists.count with label "Registered Receptionists"
```

The sidebar highlights the page you are on automatically, the cards
cycle through four colours (blue, green, orange, red), the numbers are
live database counts, and everything collapses to one column on a
phone. The demo seeds a small clinic database and has a doctors page
with add/remove — a real, working admin app in five short files.

**A complete multipage app.** `rust/todo-app/` is a full sign-in
protected todo app (run it with `sepl --http 8080 rust/todo-app/pages`,
password `sepl`). It shows the pattern a real app needs: `data.se`
opens the database and gates every page behind the session, `signin.se`
signs in with `passwordOk` and signs out with `destroy the session`,
`index.se` is a dashboard with stat cards and due-today/overdue lists,
`tasks.se` adds tasks, `task.se` edits one task in detail, `done.se`
is the archive with undo. Sign-in failures and completions go through
flash messages, every save redirects (Post/Redirect/Get), and edit
forms prefill with `with value`:

```sepl
put a text box called "title" saying "Title" with value theTask.title
put a text area called "notes" saying "Notes" with value theTask.notes
```

**A component library for professional pages.** On top of the app shell,
the framework renders a set of ready-made components — every one a
single English line, no HTML or CSS. `rust/pages/showcase.se` shows
them all together (run it with `sepl --http 8080 rust/pages` and open
`/showcase.se`):

```sepl
# cards group related content, with or without a title
start a card saying "Project health"
put a badge saying "Healthy" with color "green"   # green/red/amber/blue
put a paragraph saying "Builds pass, tests green."
put a progress bar showing 72 with label "Sprint progress"
end the card

# a bar chart straight from a list of records
put a bar chart with [{"label": "Mon", "value": 12}, {"label": "Tue", "value": 19}]

# people, empty states, and detail facts
put an avatar saying "Ahmed Karim"
put an empty state saying "No notifications right now."
put a key/value list with theRecord

# buttons and paging
put a submit button saying "Search"
put a secondary submit saying "Reset"
put a danger submit saying "Delete everything"
put a link button to "/index.se" saying "Back home"
put a pager showing 3 of 12 with url "/tasks.se?page="
```

And one line guards a page behind the sign-in — unsigned visitors are
redirected (with a flash message) and signed-in ones pass through:

```sepl
require a signed-in visitor                     # redirects to /signin.se
require a signed-in visitor going to "/login.se"  # or your own page
```

**Fast.** Pages are parsed once and kept in memory — a repeat request
skips the parsing entirely, like PHP with its OPcache.

**A professional app shape.** `rust/pages/login.se` shows the whole
pattern in one small file: a sign-in form that posts back to the page,
`passwordHash`/`passwordOk` for the password, `renew the session id` on
successful login (to stop session fixation), a flash message that
survives the redirect ("Welcome back, Anika!"), and `destroy the
session` on the logout link. `guestbook.se` uses the Post/Redirect/Get
pattern — save, flash, redirect — so refreshing never double-posts.
`api.se` serves raw JSON; `upload.se` receives a file; `user.se`
handles pretty URLs with path pieces.

`rust/pages/` holds working examples: `index.se` (a menu page),
`header.se` and `footer.se` (shared pieces included by the others),
`form.se` (a form that reads back what you posted), `counter.se`
(a session counter with a redirect), `guestbook.se` (entries saved
in a database file next to the page), `todo.se` (a complete todo app —
add, mark done, undo, delete, with counts, flash messages and a
database), `login.se` (sessions, password hashing, flash messages and
logout), `api.se` (a JSON API), `upload.se` (file uploads), `showcase.se` (every
framework component on one page) and `error.se` (the site's own error
page).

## 17. The programs in this repository

| File | What it is |
|---|---|
| `sepl.py` | The whole language: interpreter, compiler, GUI — one file |
| `sepl_ide.py` | The visual IDE (see section 20) |
| `nim/` | The Nim implementation: same language, compiles to a standalone `sepl.exe`; the program runs natively (files, databases, subprocesses) and the GUI is rendered in a browser over a WebSocket (see section 16) |
| `examples/test.se` | The regression suite (400+ checks); run it after any change |
| `test_sepl_gui.py` | GUI-layer test suite: windows, controls, layouts, events, dialogs, error paths — runs headless |
| `examples/showcase.se` | A tabbed tour of every GUI widget and dialog |
| `examples/editor.se` | **SEPL Editor Pro** — a multi-tab code editor written in SEPL itself |
| `examples/editor1.se` | SEPL Editor Pro plus **GUI tree** and **Variables** toolbar tools that analyze the edited file |
| `examples/calculator.se` | A desktop calculator built with SEPL |
| `examples/images.se` | Demonstrates the image widget: loading, swapping, aligning |
| `examples/example.se` | A complete feature demo — every language and GUI feature in one program |
| `examples/bench.se` | A speed benchmark; prints the total time |

### Running the tests

```
pip install pytest
python -m pytest tests -v          # the pytest suite (language, stdlib,
                                   # GUI, events, widgets, calculator,
                                   # examples, README blocks, CLI and JIT)
python tools/test_harness.py       # everything above plus a per-example
                                   # parse check, in one copy-pasteable
                                   # report between BEGIN/END REPORT marks
```

The GUI tests need a display (wxPython); on a headless Linux box run
`xvfb-run python -m pytest tests`. They skip themselves when no display
is available.

Try the editor — it is a real application built with SEPL:

```
python sepl.py examples/editor.se
```

![SEPL Editor Pro — written in SEPL itself](docs/editor-screenshot.png)

It has multiple tabs, themes, syntax highlighting, a function navigator,
find & replace, recents, and can run your programs (with or without the
JIT) from its toolbar — each run opens its own new CLI window so the
editor's terminal stays clean (Windows).

---

## 18. Good to know (small print)

- Reserved words that cannot be variable names include `items`, `text`
  and `query`.
- Some keywords do double duty and stay usable as variable names:
  `number`, `text`, `first`, `last`, `keys` and `values` mean their
  special form only when the signature words follow (`number of items
  in listX`, `first item in listX`, `text in aWidget`) — otherwise
  they are read as ordinary variables.
- List and dictionary counting starts at **1**, and `indexOf` gives `0`
  when something is not found.
- Strings process the escapes `\n`, `\t`, `\r`, `\"` and `\\`; other
  backslashes are kept as written (Windows paths survive).
- After running a GUI program you can close the app normally (window X
  or an Exit menu item); SEPL cleans up all its windows.
- Errors are never silent: they appear on screen, on the console, and in
  `errors.log`.

---

## 19. Fill-in-the-blanks templates

Copy a template, replace every `___` with your own words, and it runs.
Each line below is one instruction.

### The basics

```
say ___
say ___ in ___                          # color: red, green, blue, yellow, cyan, magenta, gray ...
cls
___ = ___                               # put a value into a variable
define ___ as ___                       # a constant that never changes
ask "___"                               # console: the answer goes into `answer`
ask for a number called ___
ask for text called ___
___ = convert ___ to number | text | boolean  # pick one of the three
```

### Decisions and loops

```
if ___:
      ___
otherwise:
      ___
if ___:
      ___
otherwise if ___:
      ___

repeat ___ times:
      ___
repeat while ___:
      ___
repeat until ___:
      ___
for each ___ in ___:
      ___

skip this repetition                    # next turn of the loop
stop repeating                          # leave the loop
```

### Tasks

```
define a task called ___:
      ___
define a task called ___:
      receive ___
      ___
define a task called ___:
      receive ___ with default value ___
      ___
return ___
___ = ___( ___ )                        # call and use the result
call ___( ___ )                         # call and ignore the result
```

### Lists and dictionaries

```
___ = [ ___, ___ ]                      # a list
add ___ to ___                          # add a value to a list
remove ___ from ___                     # remove a value from a list
item ___ in ___                         # read item number ___ (starts at 1)
set item ___ in ___ to ___              # change item number ___
sort ___                                # sort a list in place
reverse ___                             # reverse a list in place
clear ___                               # remove every item from a list

___ = { "___": ___ }                    # a dictionary
add key ___ with value ___ to ___
remove key ___ from ___
"___" from ___                          # read a value by key
keys of ___                             # list of the keys
values of ___                           # list of the values
```

### Files, folders and the clock

```
write ___ to the file ___
append ___ to the file ___
___ = read the file ___
if the file ___ exists:
      ___
copyFile( ___, ___ )
moveFile( ___, ___ )
deleteFile( ___ )
fileExists( ___ )
makeDirectory( ___ )
removeDirectory( ___ )
listDirectory( ___ )
getEnvironment( "___" )                 # read an environment variable
___ = clock()                           # time in seconds; subtract two for elapsed time
```

### Databases

```
___ = open the database "___"
open the database "___" as ___
create a table called ___ in ___:
      add an integer column called ___ as the primary key
      add a text column called ___
      add an integer column called ___
      add a decimal column called ___
      add a boolean column called ___
      add a date column called ___
add a ___ column called ___ to ___ in ___     # add a column later
add a new record to ___ in ___ with ___ = ___, ___ = ___
___ = find all records in ___ in ___ where ___  # result supports .count, .first, .isEmpty
update ___ in ___:                        # a "where" condition is required
      set ___ = ___ where ___
update all records in ___ in ___:         # changes every record
      set ___ = ___
delete records from ___ in ___ where ___  # a "where" condition is required
delete all records from ___ in ___
close the database ___
query ___ with "___" parameters [___]     # rows land in `queryResult`
```

### Classes and objects

```
define a class called ___:
      give it a property called ___
      ___
define a class called ___ extends ___:    # inherit from another class
      ___
constructor:
      receive ___
      ___
create a ___ called ___
create a ___ called ___( ___ )          # with constructor arguments
___ . ___ = ___                         # set a property
___ . ___( ___ )                        # call a method
```

### Modules and imports

```
use the ___ module                      # a SEPL file named ___.se
import ___                              # a Python module
import ___ as ___
from ___ import ___
from ___ import *
```

### Errors

```
try:
      ___
if an error occurs:
      ___
try:
      ___
if an error occurs as ___:
      ___
raise an error saying "___"
```

### Windows and layouts

```
create a window called ___
set its title to "___"
set its size to ___ by ___
set ___ position to ___ by ___          # left, top
center the window ___
autofit the window ___
maximize the window ___                 # also: minimize the window ___
restore the window ___
hide the window ___                     # show it again with: show ___
show ___                                # windows start hidden
close the window ___
run the event loop                      # keep the app open
run the event loop for ___              # or name the window to run
set its icon to "___"                   # window/taskbar icon
set its opacity to ___                  # 0 (invisible) to 255 (solid)
set its resizable to ___                # lock the window size with false
set its on top to ___                   # keep it above other windows
set its fullscreen to ___               # full screen and back
set its min size to ___ by ___
set its max size to ___ by ___
position in ___                         # left, top (a list of 2 numbers)
size in ___                             # width, height (a list of 2 numbers)
maximized in ___                        # true/false
minimized in ___                        # true/false

create a dialog called ___              # a subwindow shown modally
set its title to "___"
show ___ as a dialog                    # waits until it is closed
the dialog result                       # "ok", "cancel", "yes" or "no"

create a vertical layout called ___ on ___
create a horizontal layout called ___ on ___
create a grid layout called ___ on ___
create a scrollable layout called ___ on ___
create a tab layout called ___ on ___
set ___ layout to ___                   # make a window use a layout
add a tab called ___ saying "___" to ___
remove a tab called ___ from ___
set the scroll of ___ to ___ by ___     # scroll a scrollable layout
scroll in ___                           # its scroll position (x, y)
```

### Widgets

```
add a label called ___ to ___
add a heading saying "___" to ___
add a text box called ___ to ___
add a text area called ___ to ___
add a button called ___ to ___
add a checkbox called ___ to ___
add a dropdown called ___ to ___
add a slider called ___ to ___
add a spinner called ___ to ___
add a progress bar called ___ to ___
add a list called ___ to ___
add a list view called ___ to ___
add a column saying "___" to ___        # add: with width ___ for pixel width
add a row with [ ___, ___ ] to ___
add a tree called ___ to ___
add a branch called ___ saying "___" to ___
add a leaf saying "___" to ___
add a code editor called ___ to ___
add a markdown viewer called ___ to ___
add a web view called ___ to ___
add a separator to ___
add a radio button called ___ saying "___" to ___   # same-window radios
                                                    # form a group
add a three state checkbox called ___ to ___   # value can be "unknown"
add a date picker called ___ to ___     # value in: "YYYY-MM-DD"
add a date picker called ___ with format "DD-MM-YYYY" to ___
                                        # dates read and written in that format
add a time picker called ___ to ___     # value in: "HH:MM" — a wx-native
                                        # date picker; a real calendar is
                                        # used when the build lacks one
add a calendar called ___ to ___        # a full month grid (wx CalendarCtrl);
                                        # value in: "YYYY-MM-DD"
add a font picker called ___ to ___     # value in: the font's name
add a color picker called ___ to ___    # value in: "#RRGGBB"
add ___ to ___ aligned left | right | center | top | bottom  # pick one

hide ___                                # widgets and layouts; windows too
show ___                                # make it visible again
focus ___                               # keyboard focus
set ___ tooltip to "___"                # hover text
move to the next control in ___         # keyboard focus navigation
move to the previous control in ___
show the busy cursor                    # hourglass; back with:
show the normal cursor
scale the image ___ to ___ by ___       # resize a picture widget
copy "___" to the clipboard             # and read it back with `the clipboard`
the mouse position                      # left, top of the mouse
destroy ___                             # remove a widget or layout for good
```

### Reading and changing widgets

```
text in ___                             # what a box holds — also: the caption of
                                        # a label/button/heading, the statusbar's
                                        # first field, a tab layout's selected tab
                                        # title, a list view/tree's selected row,
                                        # a code editor's full text
value in ___                            # checkbox true/false, slider/spinner/
                                        # progressbar number, dropdown text,
                                        # tab layout's page number (from 1),
                                        # list/list view/tree's chosen item,
                                        # a checkable or radio menu item's state,
                                        # radio button true/false, three state
                                        # checkbox true/false/"unknown",
                                        # date picker "YYYY-MM-DD", font picker
                                        # font name, color picker "#RRGGBB"
selection in ___                        # same as `value in` — the chosen item
item count in ___                       # list/dropdown/list view item count
selected row in ___                     # list view's whole row as a list
selected number in ___                  # the selected row's number (from 1)
field ___ of ___                        # a statusbar field's text
position in ___                         # a widget's left, top
size in ___                             # a widget's width, height
the clipboard                           # text on the clipboard
caret line in ___
caret column in ___
set ___ text to ___
set ___ text to aligned left | right | center   # align a text box's/area's text
                                                # (centered/centred/centre too)
set ___ text to ___ aligned right               # set it and align in one go
set ___ caption to "___"
set ___ value to ___
set ___ items to [ ___, ___ ]
set ___ image to "___"                  # change the picture an image shows
set ___ value to ___                    # on a list view: selects that row
set ___ row ___ to [ ___, ___ ]         # replace a list view row's columns
remove row ___ from ___                 # remove one row/item
insert "___" into ___ at ___            # insert an item at a position
sort ___ by column ___                  # sort a list view by a column
set ___ "___" column width to ___       # a list view's column width in pixels
                                        # -1 auto-fits the content
set ___ grid lines to on | off          # list view row/column lines
set ___ title to "___"                  # the current tab's caption
set ___ font to "___" size ___ bold italic   # bold and italic are optional
set ___ background to "___"
set ___ color to "___"                  # the text color
set ___ width to ___                    # widget size in pixels
set ___ height to ___
set ___ enabled to ___                  # grey out / re-enable any widget
set ___ editable to ___                 # read-only text box/area (false = no typing)
set ___ tooltip to "___"
set ___ theme to "light" | "dark" | "monokai" | "qbasic"
set ___ language to "sepl" | "python" | "plaintext" | "markdown"
set the scroll of ___ to ___ by ___
go to line ___ in ___
select from ___ to ___ in ___           # highlight a character range
undo in ___ | redo in ___ | cut in ___ | copy in ___ | paste in ___ | select all in ___
```

### Events (use `when` for all widgets and windows)

```
when ___ is clicked:
      ___
when ___ is changed:
      ___
when ___ is entered:
      ___
when ___ is focused: | when ___ is unfocused:
when ___ is doubleclicked:
when ___ is keypressed:
when ___ is hovered:                    | when ___ is unhovered:
when ___ is resized:
when ___ is rightclicked:               # right button; windows and widgets
when ___ is activated:                  | when ___ is deactivated:
when ___ is minimized:                  | when ___ is restored:
when ___ is expanded:                   | when ___ is collapsed:   # trees
when the app is idle:
when files are dropped on ___:          # drag & drop; read `the dropped files`
      for each f in the dropped files:
            ___
when ___ is closed:                     # windows; use `cancel the close` to stay open
when ___ is textchanged:                # code editors, after typing pauses
when ___ is caretmoved:                 # code editors, when the cursor moves
bind ___ to clicked:                    # shorthand for `when ___ is clicked:`
      ___
cancel the close

after ___ milliseconds:                 # also: seconds, minutes; runs once
      ___
every ___ seconds called ___:           # also: milliseconds, minutes; repeats
      ___
stop the timer ___                      # stop a named `every` timer
```

### Menus, toolbar and statusbar

```
add a menu called ___ saying "___" on ___  # "&File" makes Alt+F the shortcut
add a menu item saying "___" to ___:      # what to do goes on the next line
      ___
add a menu item saying "___" with shortcut "___" to ___:
      ___
add a menu item called ___ saying "___" to ___:   # named: change it later
      ___
add a checkable menu item called ___ saying "___" to ___:
      ___                               # the check mark is already toggled
add a radio menu item called ___ saying "___" to ___:
      ___                               # checking one unchecks the others
add a submenu called ___ saying "___" to ___
add a menu separator to ___
clear the menu ___
remove the menu item ___                # take one item out
show the menu ___ at the mouse          # popup (context) menu
the menu item text                      # inside a menu handler: what was clicked
set ___ checked to ___                  # check/uncheck a named checkable item
set ___ value to ___                    # same as `checked` for menu items
set ___ enabled to ___                  # enable/disable a named menu item
set ___ text to "___"                   # rename a named menu item
set ___ tooltip to "___"                # hover text for a menu item
value in ___                            # the check state of a checkable item

add a toolbar called ___ on ___
add a tool called ___ saying "___" with icon "___" to ___:
      ___
add a tool called ___ saying "___" with icon "___" with shortcut "___" to ___:
      ___
add a separator to ___
set ___ tooltip to "___"                # hover text for a toolbar tool

add a statusbar called ___ on ___ with ___ fields
set ___ text to "___"
set ___ text to "___" in field ___
field ___ of ___                       # read one field back
set ___ field widths to [ ___, ___ ]   # pixel widths; -1 fills the rest
```

### Dialogs and message boxes

```
ask a question saying "___"             # returns the typed text
ask ok cancel saying "___"
ask yes no cancel saying "___"          # returns "yes", "no" or "cancel"
ask retry cancel saying "___"
ask for text saying "___"
ask for a number saying "___"
ask for password saying "___"
ask for long text saying "___"
ask from choices [ ___, ___ ] saying "___"
ask for text called ___                 # these put the answer straight
ask for a number called ___             # into the named variable
ask for a boolean called ___
the file to open                        # returns the picked path
the file to save
the folder to choose                    # returns the picked folder
the color to choose                     # returns "#RRGGBB"
show an info saying "___"
show a warning saying "___"
show an error saying "___"

show ___ as a dialog                    # your own dialog window, made with
                                        # `create a dialog called ___`
the dialog result                       # after it closes: "ok", "cancel",
                                        # "yes" or "no"
```

Happy coding!

---

## 20. The visual IDE (PWCT-style)

SEPL ships with a visual, PWCT-like IDE where you build programs from
steps instead of typing code:

```
python sepl.py --ide
```

(or `python sepl_ide.py [file.se]`).

- The **Components Browser** on the left lists every statement as a
  component, grouped by category (Program, Output, Input, Files,
  Variables, Logic, Tasks, Controls, Layouts, Menus, Events, Timers,
  Reads, Database). The panes are separated by draggable splitter
  sashes.
- Double-click a component (or use **Insert before** / **Insert after**
  on the toolbar) to add a step. The program appears in the middle as
  a **steps tree** — one row per statement, nested to
  show the indentation of blocks (`if`, loops, `when` events, tasks).
  Each block is a collapsible branch: open or close it with the
  **+ / -** expander; branches start closed.
- **Indent** moves the selected step under the block above it (making
  it part of that block's body); **Outdent** moves it back out one
  level. Blocks are left empty — nothing is added for you.
- Double-click a step row to edit it; click to select (or move the
  selection with the **arrow keys**: Up/Down walk the steps, Right
  enters a block, Left goes to the enclosing block, Enter edits).
- **Edit step** opens one dialog with an edit box for every argument
  the statement takes. Boxes marked *(expression)* take full
  expressions — a literal like `"Hello"`, a number, or another
  widget's value like `text in edtName` or `value in agreeBox`.
- The right column has two navigators. **Functions:** lists every task
  in the program — click one to jump to it. **GUI elements:** shows
  the program's windows as top-level items with their sub-elements as
  children.
- **Code view** (toolbar button, or **Program > View generated SEPL**)
  shows the SEPL code the steps produce; the status bar shows the file
  name, step count, current selection, and its line number in the
  generated code.
- **Program > Run** runs the generated program with the SEPL
  interpreter.
- **File > Open** loads an existing `.se` file and shows it as steps.
  Statements the IDE knows become editable components; anything else
  is kept as a raw gray step and preserved verbatim.
- **File > Save** writes the generated SEPL code back to a `.se` file
  that runs with the normal interpreter (and the JIT).

The palette covers the whole GUI API: every widget (radio buttons with
labels, three state check boxes, date/font/color pickers), window
properties (icon, opacity, resizable, on top, fullscreen, min/max
size), list operations (insert at, remove row, set row, sort by
column), tooltips and the read-only state, scrollable layouts and
their scroll position, timers (`after`, `every`, `stop the timer`),
clipboard, mouse position, focus navigation, pop-up menus, radio menu
items, and the database statements (open, create table, add records,
find, parameterized queries, update, delete, close). Reading a window
or widget (position, size, maximized, item count, selected row, field
N, the clipboard, the dialog result) is under **Reads**. Opening an
existing program keeps statements it doesn't know as raw steps, so
importing and saving never loses code — every example program in
`examples/` round-trips through the IDE and parses again.

---

## 21. The form designer (Freeform-style visual layout)

Lay out a window by drawing it, then let SEPL write the code:

```
python sepl.py --designer
python sepl.py --designer myform.seform
```

(or `python sepl_form_designer.py`).

- A **palette** on the left adds controls to the canvas: labels, headings,
  text boxes, text areas, buttons, checkboxes, radio buttons, dropdowns,
  lists, sliders, spinners, progress bars, date pickers and separators.
- **Drag** controls where you want them (snapped to a 5-pixel grid), grab
  the corner handle to **resize**, and **double-click** a control to edit
  its name, caption, position, size and (for dropdowns and lists) its
  items. Arrow keys nudge, `Del` removes, `Esc` deselects.
- **Form > Form properties** sets the window title, size and whether it
  centers on screen.
- **File > Produce SEPL code** (Ctrl+G) converts the drawing into
  idiomatic SEPL source: the window with title and size, a vertical
  layout, one horizontal row layout per visual line of controls, every
  control's `add`/`set` statements, and a `when <name> is clicked` or
  `is changed` outline for every interactive control. The code opens in
  a window with **Copy** and **Save as .se** buttons — paste it into
  your program and fill in the handlers.
- **File > Save / Open** store the drawing as a `.seform` file so you
  can keep designing later.

The generated code is ordinary SEPL: run it with
`python sepl.py myform.se`, and it works with the JIT and the IDE too.

The designer is also dogfooded: `examples/form-designer.se` is a form
designer written in SEPL itself — palette buttons, a control table backed
by a small database, a row editor, and its own SEPL code generator.
Run it with `python sepl.py examples/form-designer.se`.

`examples/canvas-designer.se` goes further: a Freeform-style designer written
entirely in SEPL, using the canvas widget — draw on a canvas, click to
select, drag to move, resize by the corner handle, right-click to edit,
then generate the SEPL program (rows bucketed from free canvas positions).
The form is kept in memory; File > Save writes it to a `.seform` file.
