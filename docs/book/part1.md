# Part I — The Basics

## Chapter 1: First Steps

SEPL — the **S**imple **E**nglish **P**rogramming **L**anguage — is a programming
language whose statements read like plain English. Where Python writes
`print("Hello")`, SEPL writes:

```sepl
say "Hello, world!"
```

Save that line in a file called `hello.se` and run it with the Python
implementation:

```
python3 sepl.py hello.se
```

That is a complete SEPL program. No setup, no boilerplate, no imports. The
whole language is designed around one idea: **a person who has never
programmed should be able to read a SEPL program out loud and understand
what it does.**

### Comments

Two kinds of comments exist. The `Note that` statement is a real statement
that the interpreter skips — it reads naturally in the middle of a program:

```sepl
Note that this program greets the user
say "Hello!"
```

Anything after a `#` on a line is also ignored:

```sepl
say "Hi"    # this part is a comment
```

### Clearing the screen

The `cls` statement clears the terminal, useful at the start of interactive
programs:

```sepl
cls
say "Welcome to my program"
```

### Saying things with color and without newlines

`say` prints a line. You can color the output and you can suppress the
trailing newline:

```sepl
say "=== Welcome ===" in brightcyan
say "Loading " end with ""
say "done" in green
```

### When something goes wrong

SEPL error messages are written for humans. This program has a mistake:

```sepl
say 1 + "apple"
```

Instead of a stack trace, you get:

```
SEPL error on line 1: A number cannot be added to that text
  Did you mean: Use tostring(1) + "apple"?
```

Every error tells you the line number and, whenever the interpreter can
guess one, a concrete suggestion. You will meet this friendliness everywhere
in the language — it is one of SEPL's defining features.

## Chapter 2: Values and Variables

SEPL has five kinds of values: **numbers** (integers and decimals), **text**,
**booleans** (`true` and `false`), **nothing** (`nothing`), and collections —
lists and dictionaries, covered in the next two chapters.

A variable is created the first time you assign to it. No declaration, no
type:

```sepl
age = 25
name = "Anika"
pi = 3.14159
happy = true
known = nothing
```

Reassign any time — the value can even change kind:

```sepl
nickname = 7
nickname = "Bee"
```

Text joins with `+`, and numbers convert to text with `tostring`:

```sepl
say "Next year you will be " + tostring(age + 1)
```

Comparisons produce booleans:

```sepl
isAdult = age >= 18
say isAdult
```

Use `typeOf` to ask what kind of value you have:

```sepl
say typeOf(42)        # number
say typeOf("hi")      # text
say typeOf(true)      # boolean
say typeOf(nothing)   # nothing
```

The `is`-family of builtins answers the same question as a boolean:
`isNumber(x)`, `isText(x)`, `isBoolean(x)`, `isList(x)`,
`isDictionary(x)`, `isNothing(x)` and `isNumeric(x)` (true for anything
that looks like a number, including `"42"`).

## Chapter 3: Making Decisions

An `if` statement runs a block of indented instructions when its condition
is true:

```sepl
temperature = 31

if temperature > 30:
    say "It is hot outside"
    say "Drink some water"
```

The block ends where the indentation ends. Add `otherwise if` and
`otherwise` for the other cases:

```sepl
if temperature > 30:
    say "Hot"
otherwise if temperature > 20:
    say "Warm"
otherwise if temperature > 10:
    say "Cool"
otherwise:
    say "Cold"
```

Conditions combine with `and`, `or` and `not`:

```sepl
if temperature > 30 and happy:
    say "A perfect beach day"

if not isAdult:
    say "Ask a grown-up"
```

Comparisons are `==`, `!=`, `<`, `<=`, `>`, `>=`. Text compares
alphabetically, so `"apple" < "banana"` is true.

### A useful idiom: guarding against nothing

When a value might be `nothing`, check it before using it:

```sepl
answer = nothing

if answer == nothing:
    say "No answer yet"
otherwise:
    say "The answer is " + tostring(answer)
```

## Chapter 4: Going in Circles

SEPL has four loops, each reading like a sentence.

**Repeat a fixed number of times:**

```sepl
repeat 3 times:
    say "Knock knock"
```

**Repeat while a condition holds:**

```sepl
count = 1
repeat while count <= 5:
    say "Count is " + tostring(count)
    count = count + 1
```

**Repeat until a condition becomes true:**

```sepl
countdown = 3
repeat until countdown == 0:
    say tostring(countdown) + "..."
    countdown = countdown - 1
say "Lift off!"
```

**For each — visit every item of a list:**

```sepl
friends = ["Anika", "Rahul", "Meera"]

for each friend in friends:
    say "Hello, " + friend
```

### Controlling loops

`stop repeating` exits the loop early. `skip this repetition` jumps to the
next turn:

```sepl
score = 0
repeat 10 times:
    if score >= 3:
        stop repeating
    score = score + 1

for each word in ["ant", "", "bee"]:
    if word == "":
        skip this repetition
    say word
```

# Part II — Working with Data

## Chapter 5: Lists

A list holds values in order. Create one with square brackets:

```sepl
students = ["Anika", "Rahul", "Meera"]
scores = [90, 85, 77]
mixed = [1, "two", true]
```

Read items by position — SEPL counts from **1**:

```sepl
say item 1 in students        # Anika
say first item in students    # Anika
say last item in students     # Meera
```

Grow, shrink and reorder a list:

```sepl
add "Kiran" to students          # append
remove "Rahul" from students     # remove by value
sort students                    # alphabetical or numeric
reverse students
clear students                   # empty the list
```

Ask how many items a list has:

```sepl
say number of items in students
```

Lists nest naturally:

```sepl
grid = [[1, 2], [3, 4]]
inner = item 1 in grid
say item 2 in inner              # 2
```

Handy list builtins: `first(L)`, `last(L)`, `count(L)`, `sum(L)`,
`minimumOf(L)`, `maximumOf(L)`, `sorted(L)`, `reversed(L)`,
`randomFrom(L)`.

Trying to read past the end of a list is an error — wrap risky access in a
`try` block (Chapter 13) if you are not sure.

## Chapter 6: Dictionaries

A dictionary stores values under keys. Create one with braces:

```sepl
patient = {"name": "Rahul", "age": 35, "diagnosis": "Depression"}
```

Read a value with `from` (the key is a literal string):

```sepl
say "name" from patient          # Rahul
```

Check for a key with `contains` or `has key`:

```sepl
if patient contains "age":
    say "We know the age"

if patient has key "phone":
    say "We have a phone number"
otherwise:
    say "No phone on file"
```

Store, update and remove:

```sepl
set "height" in patient to 175            # add a new key
set "age" in patient to 36                # update an existing key
add key "city" with value "Mumbai" to patient
remove key "diagnosis" from patient
```

The keys and values are lists, so every list tool works on them:

```sepl
say number of items in keys of patient
for each k in keys of patient:
    say k

for each v in values of patient:
    say v
```

Dictionaries are SEPL's records. A dictionary per student, a list of those
dictionaries per class — that is a complete data model.

## Chapter 7: Text

Text is everywhere in SEPL, and the builtins cover the daily needs:

```sepl
greeting = "Hello, World"

say length(greeting)                 # 12
say uppercase(greeting)              # HELLO, WORLD
say lowercase(greeting)              # hello, world
say titleCase("hello world")         # Hello World
say substring(greeting, 1, 5)        # Hello  (positions count from 1)
say replace(greeting, "World", "SEPL")
say contains(greeting, "llo")        # true
say startsWith(greeting, "Hell")     # true
say endsWith(greeting, "rld")        # true
say position("World", greeting)      # 8
say trim("   padded   ")             # "padded"
```

Cutting text into pieces and putting it back together:

```sepl
csv = "Anika,10,Blue"
parts = split(csv, ",")
say count(parts)                     # 3
say item 2 in parts                  # 10

sentence = join(["ant", "bee", "cat"], " & ")
say sentence                         # ant & bee & cat
```

Searching from either side:

```sepl
file = "report-2026.pdf"
say leftOf(file, "-")                # report
say rightOf(file, "-")               # 2026.pdf
say indexOf("a", "banana")           # 2
say countOf("banana", "an")          # 2
```

Characters and their codes:

```sepl
say charCode("A")                    # 65
say character(66)                    # B
for each ch in chars("abc"):
    say ch
```

Formatting helpers: `padLeft("7", 3)` gives `"  7"`, `padRight("7", 3)`
gives `"7  "`, `repeated("ab", 3)` gives `"ababab"`, and `newline()` is the
line break as a value.

Inside a string, the escapes `\n` (newline), `\t` (tab), `\r`, `\"` and
`\\` are processed; any other backslash sequence is kept as written, so
Windows paths like `"C:\my folder\file.txt"` survive:

```sepl
say "Line one\nLine two"
say "C:\my folder\file.txt"        # backslashes kept
```

## Chapter 8: Numbers, Math and Randomness

The number builtins:

```sepl
say round(3.7)                 # 4
say floor(3.7)                 # 3
say ceiling(3.2)               # 4
say truncate(-3.7)             # -3
say squareRoot(144)            # 12.0
say absolute(-5)               # 5
say minimum(3, 7)              # 3
say maximum(3, 7)              # 7
say clamp(150, 0, 100)         # 100
```

Converting between kinds of values:

```sepl
say integer("42") + 1          # 43
say float("3.5") * 2           # 7.0
say tointeger(3.9)             # 3
say tofloat(3)                 # 3.0
say tostring(42) + "!"         # 42!
say isNumeric("3.14")          # true
```

Randomness:

```sepl
say randomInteger(1, 6)        # a die roll
say randomDecimal()            # a fraction from 0 to 1
say randomFrom(["red", "green", "blue"])
```

`wait(2)` pauses the program for two seconds — useful for small games and
animations.

## Chapter 9: Dates and Times

`today` and `currentTime` give the current date and time; a family of
builtins works on dates:

```sepl
say today()                          # 2026-07-14 (for example)
say currentTime()                    # 14:05:09

d = today()
say weekday(d)                       # Tuesday
say addDays(d, 10)
say addMonths(d, 1)
say addYears(d, 2)
say daysBetween(d, addDays(d, 30))   # 30
say startOfMonth(d)
say daysInMonth("2026-02")           # 28
```

Dates are text in `YYYY-MM-DD` form, so they sort correctly and print
naturally. `clock()` measures how long your program has been running — the
benchmark example uses it to time a million operations.

# Part III — Programs that Grow

## Chapter 10: Tasks

A **task** is SEPL's function: a named, reusable block of instructions.

```sepl
define a task called greet:
    say "Hello!"
```

Call it:

```sepl
greet()
```

Tasks take inputs with `receive`, and can hand a value back with `return`:

```sepl
define a task called classAverage:
    receive totalMarks
    receive numberOfSubjects
    return totalMarks / numberOfSubjects

say classAverage(250, 5)             # 50
```

Parameters can have defaults:

```sepl
define a task called greetStudent:
    receive studentName
    receive greeting with default value "Hello"
    return greeting + ", " + studentName + "!"

say greetStudent("Anika")                      # Hello, Anika!
say greetStudent("Rahul", "Welcome")           # Welcome, Rahul!
say greetStudent("Meera", greeting = "Hi")     # Hi, Meera!
```

A task ends as soon as it returns. Use an early `return` to bail out of
work that no longer makes sense:

```sepl
define a task called safeDivide:
    receive a
    receive b
    if b == 0:
        return nothing
    return a / b
```

## Chapter 11: Classes and Objects

A class bundles data (properties) and behavior (tasks) together:

```sepl
define a class called Student:
    give it a property called studentName
    give it a property called studentAge

    define a task called introduce:
        say "My name is " + studentName

    define a task called greet:
        receive prefix with default value "Hi"
        return prefix + " " + studentName
```

Create objects and use them:

```sepl
create a Student called s
s.studentName = "Anika"
s.studentAge = 10

call s.introduce()                   # My name is Anika
say s.greet()                        # Hi Anika
say s.greet(prefix = "Welcome")      # Welcome Anika
```

Note the two call forms: `call s.introduce()` when you only want the effect,
and `s.greet()` as an expression when you want the returned value.

### Constructors

A `constructor` block runs when the object is created:

```sepl
define a class called Person:
    give it a property called personName

    constructor:
        receive personName
        say "Person created: " + personName

    define a task called describePerson:
        say "Person: " + personName

create a Person called p("Rahul")
```

### Inheritance

`extends` gives one class everything from another:

```sepl
define a class called Employee extends Person:
    give it a property called employeeId

    define a task called describeEmployee:
        say "Employee: " + personName + " (" + employeeId + ")"

create an Employee called e("Anika")
e.employeeId = "E001"
call e.describeEmployee()      # inherited personName works
call e.describePerson()        # methods from Person work too
```

## Chapter 12: Modules and Programs

As a program grows, split it into files. A module is an ordinary `.se` file
that defines tasks. Save this as `mathematics.se`:

```sepl
define a task called square:
    receive value
    return value * value

define a task called double:
    receive value
    return value + value
```

Then use it from another file in the same folder:

```sepl
use the mathematics module

say mathematics.square(6)      # 36
```

### Program files

A file can declare itself a named program:

```sepl
create a program called TestSuite
```

Programs and modules can also define tasks that other files call with
`call module.task()` style qualified calls.

### Python interop

The Python implementation can import Python's standard library directly:

```sepl
import os
say os.getcwd()

from math import sqrt
say sqrt(144)                  # 12.0

from datetime import datetime
now = datetime.now()
```

Imported functions are ordinary values: `sqrt(144)` works because SEPL
found `__function__` in the imported module. This opens the entire Python
ecosystem to SEPL programs.

## Chapter 13: Errors — try and raise

Wrap risky code in `try`, and handle failure with
`if an error occurs`:

```sepl
try:
    value = item 10 in scores
    say value
if an error occurs:
    say "That item does not exist"
```

Name the error to inspect it:

```sepl
try:
    result = 10 / 0
if an error occurs as err:
    say "Something went wrong: " + tostring(err)
```

Raise your own errors with a friendly message:

```sepl
define a task called withdraw:
    receive balance
    receive amount
    if amount > balance:
        raise an error saying "Not enough money in the account"
    return balance - amount
```

The `correction` text you saw in Chapter 1 is the same idea: errors in SEPL
are meant to tell the user what to do next.

## Chapter 14: Files and Folders

Three statements do most file work:

```sepl
write "Hello SEPL" to the file "greeting.txt"
append " and goodbye" to the file "greeting.txt"
contents = read the file "greeting.txt"
say contents                        # Hello SEPL and goodbye
```

The file builtins:

```sepl
say fileExists("greeting.txt")      # true
say fileSize("greeting.txt")        # 26
deleteFile("greeting.txt")
```

Directories:

```sepl
say currentDirectory()
makeDirectory("data")
write "seed" to the file "data/a.txt"
copyFile("data/a.txt", "data/b.txt")
moveFile("data/b.txt", "data/c.txt")
say isFile("data/c.txt")
say isDirectory("data")
say listDirectory("data")
removeDirectory("data")
say homeDir()
say tempDir()
say pathJoin(homeDir(), "notes.txt")
say baseName("/tmp/report.pdf")     # report.pdf
```

A classic pattern — save state to a file, load it back:

```sepl
define a task called saveTodos:
    write join(todos, "|") to the file "todos.txt"

define a task called loadTodos:
    if fileExists("todos.txt"):
        todos = split(read the file "todos.txt", "|")
```

## Chapter 15: Databases

SEPL ships a small English layer over a real SQL database. Open a database
(it is created if it does not exist):

```sepl
school = open the database "school.db"
```

Define a table:

```sepl
create a table called students in school:
    add a text column called studentName
    add a number column called studentAge
```

Add rows:

```sepl
add a new students to school with studentName = "Anika", studentAge = 10
add a new students to school with studentName = "Rahul", studentAge = 12
add a new students to school with studentName = "Meera", studentAge = 11
```

Find rows. The simple form returns every row:

```sepl
allStudents = find all students in school
say number of items in allStudents          # 3
```

Filter with `where`:

```sepl
older = find all records in students in school where studentAge > 10
```

Each result is a record object: read columns as attributes
(`older.first.studentName`), and use `.first` and `.count` for the
row itself and the number of rows.

Update and delete:

```sepl
update students in school:
    set studentAge = 11
    where studentName == "Meera"

update all records in students in school:
    set studentAge = 12

delete records from students in school where studentName == "Rahul"
```

Raw SQL with parameters — the safe way to build queries from values:

```sepl
query school with "SELECT * FROM students WHERE studentAge > ?" parameters [10]
say number of records in queryResult
```

Close the database when you are done:

```sepl
close the database school
```

# Part IV — Graphical Applications

Everything so far runs in a terminal. The GUI chapters build desktop apps —
windows, buttons, menus, editors — using the same English statements. Run
them with the Python implementation (wxPython installed) or with the Nim
runtime, which shows the GUI in a browser (Chapter 26).

## Chapter 16: Your First Window

```sepl
create a window called mainWin
set its title to "Hello GUI"
set its size to 400 by 300
show the mainWin
run the event loop
```

Four statements: create, title, size, show. `run the event loop` hands
control to the GUI — from then on your program reacts to what the user
does. It is always the last line of a GUI program.

Windows have more settings:

```sepl
set mainWin background to "#f5f5f5"
set mainWin position to 100 by 100
autofit the window mainWin
when mainWin is closed:
    say "Goodbye!"
when mainWin is resized:
    say "New size"
```

The window state is under your control too:

```sepl
maximize the window mainWin
minimize the window mainWin
restore the window mainWin
```

A statusbar shows one-line messages at the bottom of the window:

```sepl
add a statusbar called statusBar on mainWin with 2 fields
set statusBar text to "Ready."
set statusBar text to "Extra info" in field 2
```

## Chapter 17: Controls

Controls are added **into** a parent — a window or a layout:

```sepl
add a label called nameLabel to mainWin
set nameLabel caption to "Your name:"

add a text box called nameBox to mainWin
set nameBox text to "type here"

add a text area called notesBox to mainWin

add a button called okBtn to mainWin
set okBtn caption to "OK"

add a checkbox called agreeBox to mainWin
set agreeBox caption to "I agree"

add a dropdown called fruitChoice to mainWin
set fruitChoice items to ["Apple", "Banana", "Cherry"]

add a list called colorList to mainWin
set colorList items to ["red", "green", "blue"]

add a slider called volumeSlider to mainWin
set volumeSlider value to 40

add a spinner called countSpinner to mainWin
set countSpinner value to 1

add a progress bar called demoBar to mainWin
set demoBar value to 65

add a heading saying "Settings" to mainWin
add a separator to mainWin
add an image saying "logo.png" to mainWin
```

### Reading and changing controls

Every control can be read and changed:

```sepl
say text in nameBox                # what the user typed
say value in agreeBox              # true or false
say value in volumeSlider          # a number
say selection in colorList         # the chosen list item

set okBtn caption to "Go"
set nameBox text to ""
set demoBar value to 100
set okBtn width to 120
set okBtn height to 40
```

### Fonts, colors and alignment

```sepl
set nameLabel font to "Arial" size 14 bold italic
set nameLabel background to "yellow"
set okBtn background to "#A5D6A7"
set displayBox text to aligned right
```

The last line is a text-alignment feature designed for calculator-style
displays: `set <box> text to aligned right` right-aligns everything in a
text box, and `set <box> text to "123" aligned right` sets text and
alignment together. `aligned left` and `aligned center` also work.

### Read-only boxes, tooltips and enabled controls

A text box can be made display-only — the calculator's display uses this
so the user cannot type into it:

```sepl
set displayBox editable to false       # read-only
set displayBox editable to true        # editable again
```

Every control understands a few more settings:

```sepl
set okBtn tooltip to "Saves your work"
set okBtn enabled to false             # greyed out, ignores clicks
set okBtn enabled to true
set agreeBox checked to true           # tick a checkbox from code
```

### More controls

```sepl
add a radio button called smallBtn saying "Small" to mainWin
add a radio button called bigBtn saying "Big" to mainWin
add a three state checkbox called stateBox to mainWin
add a date picker called dueDate to mainWin
add a font picker called textFont to mainWin
add a color picker called themeColor to mainWin
```

All of them read with `value in`: radio buttons and checkboxes give
`true`/`false` (a three state checkbox can also answer `"unknown"`), the
date picker gives `YYYY-MM-DD` text, and the font and color pickers give
the font name and a `#RRGGBB` color.

### Showing, hiding and removing controls

```sepl
hide okBtn
show okBtn
focus nameBox                   # put the cursor in the box
destroy okBtn                   # remove it from the window
```

## Chapter 18: Layouts and Sizing

Real windows need rows and columns. Layouts are invisible containers you
stack controls inside:

```sepl
create a vertical layout called mainCol on mainWin
set its layout to mainCol

create a horizontal layout called row1 on mainCol
add a button called btn1 to row1
add a button called btn2 to row1

create a horizontal layout called row2 on mainCol
add a button called btn3 to row2
add a button called btn4 to row2
```

This is exactly how the calculator example builds its keypad: one vertical
column containing four horizontal rows of buttons. A `grid layout` places
controls in table cells:

```sepl
create a grid layout called formGrid on mainCol
add a label called emailLabel to formGrid
add a text box called emailBox to formGrid
add a label called phoneLabel to formGrid
add a text box called phoneBox to formGrid
```

Controls stretch to fill their row unless you size them:

```sepl
set btn1 width to 70
set btn1 height to 44
```

The `aligned` suffix on `add` positions a control in its row:

```sepl
add a button called cancelBtn to row1 aligned right
```

## Chapter 19: Events

An event connects a control to a block of code that runs when the user
acts. The pattern is always `when <control> is <event>`:

```sepl
when okBtn is clicked:
    say "You clicked OK"

when nameBox is entered:
    say "You pressed Enter in the name box"

when agreeBox is changed:
    say "The checkbox changed"

when volumeSlider is changed:
    say "Volume: " + tostring(value in volumeSlider)

when colorList is changed:
    say "You picked: " + selection in colorList

when mainWin is closed:
    say "Window closing"
```

Code editors fire `textchanged` and `caretmoved`; key presses arrive with
`keypressed`; windows fire `resized` and `closed`. The `bind` form handles
focus-style events:

```sepl
bind nameBox to focused:
    set statusBar text to "Name box has focus"
```

### Keeping the window open

A window can refuse to close — the pattern the examples use to confirm
unsaved changes:

```sepl
when editorWindow is closed:
    if documentChanged:
        answer = ask yes no cancel saying "Save changes first?"
        if answer == "cancel":
            cancel the close
```

### Timers: code that runs on a schedule

`every` runs a block repeatedly on an interval; `after` runs it once,
later. Units can be `milliseconds`, `seconds` or `minutes`, and a timer
can be named so it can be stopped:

```sepl
every 2 seconds called clockTick:
    set statusBar text to currentTime()

after 5 seconds:
    show an info saying "Time is up!"

stop the timer clockTick
```

The block runs between events — the rest of the program keeps reacting
to the user while timers fire.

## Chapter 20: Menus, Toolbars and Statusbars

Menus are declared, then filled with items. Each item gets its own block —
its click handler:

```sepl
add a menu called fileMenu saying "&File" on mainWin

add a menu item saying "&New" with shortcut "Ctrl+N" to fileMenu:
    set nameBox text to ""

add a menu item saying "&Save" with shortcut "Ctrl+S" to fileMenu:
    call saveDocument()

add a menu separator to fileMenu

add a submenu called recentsMenu saying "Open &Recent" to fileMenu

add a menu item saying "E&xit" with shortcut "Ctrl+Q" to fileMenu:
    close the window mainWin
```

The `&` marks the underlined accelerator letter. Inside a menu item's
block, `the menu item text` is the label of the item that was clicked —
this is how a single handler serves a whole submenu (the editor example
uses it for its Recent Files list).

### Checkable menu items

A `checkable` menu item keeps a tick mark; a `radio` menu item is
checkable too, but the items of its menu behave as a group where only one
can be ticked at a time:

```sepl
add a checkable menu item called panelItem saying "&Panel" to viewMenu:
    say "Panel toggled"
add a radio menu item called smallItem saying "&Small" to sizeMenu:
    call applySize("small")
add a radio menu item called bigItem saying "&Big" to sizeMenu:
    call applySize("big")
```

The tick is read and written like any other value:

```sepl
set panelItem checked to true            # tick it from code
say value in panelItem                   # true or false
set panelItem checked to false
```

### Enabling, disabling and removing menu items

Menu items can be greyed out while an action makes no sense, and removed
or cleared when a list changes (the editor rebuilds its Recent Files menu
this way):

```sepl
set saveItem enabled to false            # greyed out
set saveItem enabled to true
remove the menu item panelItem
clear the menu recentsMenu               # remove every item
```

Toolbars hold icon buttons:

```sepl
add a toolbar called mainToolbar on mainWin
add a tool called toolSave saying "Save" with icon "save" with shortcut "Ctrl+S" to mainToolbar:
    call saveDocument()
add a separator to mainToolbar
add a tool called toolRun saying "Run" with icon "run" with shortcut "Alt+R" to mainToolbar:
    call runDocument()
```

## Chapter 21: Tabs, Trees and List Views

A tab layout fills a window with tabbed pages; everything else can be
placed inside a page:

```sepl
create a tab layout called mainTabs on mainCol

add a tab called controlsTab saying "Controls" to mainTabs
create a vertical layout called controlsCol on controlsTab
add a heading saying "Input controls" to controlsCol

add a tab called listsTab saying "Data" to mainTabs
```

Adding a tab also **selects** it, so the code that follows acts on the new
page. The selected page is renamed by setting the tab layout's `title` —
this is how the editor renames a tab to the opened file's name:

```sepl
set mainTabs title to "notes.txt"        # rename the selected tab
say value in mainTabs                    # the selected page number, from 1
set mainTabs value to 1                  # switch to the first page
remove a tab called listsTab from mainTabs
```

A **tree** shows branches and leaves:

```sepl
add a tree called categoryTree to listsCol
add a branch called fruitsBranch saying "Fruits" to categoryTree
add a leaf saying "Apple" to fruitsBranch
add a leaf saying "Banana" to fruitsBranch
add a branch called vegBranch saying "Vegetables" to categoryTree
add a leaf saying "Carrot" to vegBranch

when categoryTree is changed:
    say "Tree selected: " + selection in categoryTree
```

A **list view** is a report table with columns:

```sepl
add a list view called priceList to listsCol
add a column saying "Item" to priceList with width 170
add a column saying "Price" to priceList
add a row with ["Apples", "1.20"] to priceList
add a row with ["Bananas", "0.90"] to priceList
```

## Chapter 22: Dialogs

Dialogs pop questions at the user and return answers. The `ask` family:

```sepl
name = ask for text saying "What is your name?"
age = ask for a number saying "How old are you?"
secret = ask for password saying "Password:"
story = ask for long text saying "Describe the issue:"
sure = ask a question saying "Are you sure?"
ok = ask ok cancel saying "Continue?"
saved = ask yes no cancel saying "Save the changes?"
again = ask retry cancel saying "Retry?"
color = ask from choices ["Red", "Green", "Blue"] saying "Pick one:"
```

Message boxes announce things:

```sepl
show an info saying "Everything worked."
show a warning saying "The file was not saved."
show an error saying "Something went wrong."
```

File, folder and color pickers return a path or a color:

```sepl
pickedFile = the file to open
pickedSave = the file to save
pickedFolder = the folder to choose
pickedColor = the color to choose
```

### Modal windows

A window shown `as a dialog` is **app-modal**: it stays above the other
windows (with a dimmed backdrop), the rest of the program pauses, and the
statement does not return until the dialog window is closed:

```sepl
show the settingsWin as a dialog
say "The dialog is closed"        # runs after the user closes it
```

## Chapter 23: Editor Widgets and Multiple Windows

Three advanced widgets turn SEPL into an app platform.

The **code editor** is a Scintilla control with syntax themes:

```sepl
add a code editor called codeBox to mainCol
set codeBox theme to "monokai"
set codeBox language to "python"
set codeBox font to "Courier New" size 12
set codeBox text to "def greet(name):" + newline() + "    return \"Hi \" + name"
```

The **markdown viewer** renders formatted documents:

```sepl
add a markdown viewer called docView to mainCol
set docView text to "## Notes" + newline() + "- lists" + newline() + "- work"
```

The **web view** embeds a browser:

```sepl
add a web view called helpView to mainCol
set helpView text to "<html><body><h2>Help</h2></body></html>"
set helpView text to "https://example.com"
```

The code editor supports editor commands as statements:

```sepl
undo in codeBox
copy in codeBox
paste in codeBox
select all in codeBox
go to line 42 in codeBox
```

### Multiple windows

A program can open as many windows as it likes — the showcase example
opens a preview window from a menu item:

```sepl
define a task called openPreview:
    create a window called previewWin
    set its title to "Preview"
    set its size to 520 by 460
    set previewWin position to 560 by 200
    show the previewWin
```

### Running other programs

The builtins around running other files come in three flavours.
`runProgram("app.se")` runs another SEPL file **in this process**, like a
subroutine with a fresh interpreter — it returns when the file finishes.
`runProgramNewCli("app.se")` opens a **new terminal window** that stays
open after the program ends (its `runJITNewCli` cousin runs the JIT
version); `runProgramSilent("app.se")` launches it **without any
window**, in the background. The editor example wires all three to its
Run, Run JIT and Run Silent toolbar buttons:

```sepl
call runProgram(currentFile)          # in this process, wait for it
call runProgramNewCli(currentFile)    # new terminal window
call runProgramSilent(currentFile)    # no window at all
```
