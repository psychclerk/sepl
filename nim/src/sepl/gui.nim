## SEPL GUI — everything runs through the web backend: the program executes
## natively in the sepl process and the GUI is rendered in a browser by
## `sepl --web` (or automatically when a program needs the GUI).
import std/[tables, strutils, json]
import sepl/ast
import sepl/webgui

type NodeBody* = seq[Node]

type
  GuiValKind* = enum
    guiValueInt, guiValueBool, guiValueStr

  GuiVal* = object
    kind*: GuiValKind
    i*: int64
    b*: bool
    s*: string

var seplRunBody*: proc(body: NodeBody) {.closure.}

var gHandlers*: Table[string, seq[NodeBody]]   # "widget|event" -> bodies
var gLastMenuText* = ""
var gCancelCloseFlag* = false

proc webActive*(): bool = webgui.webGuiActive()

proc handlerKey*(widget, event: string): string =
  ## canonical (lowercased) key so registration and lookup always match
  widget.toLowerAscii() & "|" & event.toLowerAscii()

proc fireHandlers*(key: string) =
  if gHandlers.hasKey(key):
    let bodies = gHandlers[key]
    for bodyList in bodies:
      if seplRunBody != nil:
        seplRunBody(bodyList)

proc addHandler*(widget, event: string, body: NodeBody) =
  let key = handlerKey(widget.toLowerAscii(), event.toLowerAscii())
  when defined(SEPLDBG):
    echo "addHandler key=", key, " bodyLen=", body.len
  if not gHandlers.hasKey(key):
    gHandlers[key] = @[]
  gHandlers[key].add(body)
  webgui.webWire(widget, event)

proc bindWebBridge*() =
  ## give the web backend the callbacks it needs into the interpreter
  if webgui.webRunNodeBody != nil: return
  webgui.webRunNodeBody = proc(body: NodeBody) =
    if seplRunBody != nil: seplRunBody(body)
  webgui.webFireWidgetEvent = proc(widget, event: string) =
    fireHandlers(handlerKey(widget.toLowerAscii(), event.toLowerAscii()))

# ---- name lookups -----------------------------------------------------------
proc nameKnown*(name: string): bool = webgui.webNameExists(name)

proc isToolbarName*(name: string): bool = webgui.webIsToolbar(name)

proc gCurrentWindowName*(): string = webgui.webCurrentWindowName()

# ---- windows ----------------------------------------------------------------
proc createWindow*(name: string) =
  bindWebBridge()
  webgui.createWindow(name)

proc showWindowSafe*(name: string): bool = webgui.showWindowSafe(name)

proc showWindowModal*(name: string): bool =
  bindWebBridge()
  webgui.showWindowModal(name)

proc closeWindow*(name: string): bool = webgui.webCloseWindow(name)

proc setWindowProp*(name, prop: string, s: string, a, b: int): bool =
  webgui.setWindowProp(name, prop, s, a, b)

proc centerWindow*(name: string) = webgui.centerWindow(name)

proc autofitWindow*(name: string) = webgui.autofitWindow(name)

proc setWindowLayoutRoot*(winName, layoutName: string): bool =
  webgui.setWindowLayoutRoot(winName, layoutName)

proc applyWindowState*(name, state: string): bool =
  webgui.windowState(name, state)

proc hideControl*(name: string): bool = webgui.hideOrShow(name, false)

proc focusControl*(name: string): bool = webgui.focusControl(name)

proc destroyControl*(name: string): bool = webgui.destroyControl(name)

proc requestCancelClose*() = webgui.requestCancelClose()

# ---- layouts and tabs ---------------------------------------------------------
proc createLayout*(kind, name, parent: string): bool =
  webgui.createLayout(kind, name, parent)

proc setLayoutProp*(name, prop: string, num: int): bool =
  webgui.setLayoutProp(name, prop, num)

proc addTab*(tabLayoutName, pageName, label: string): bool =
  webgui.addTab(tabLayoutName, pageName, label)

proc removeTab*(tabLayoutName, pageName: string): bool =
  webgui.removeTab(tabLayoutName, pageName)

# ---- controls -------------------------------------------------------------------
proc createControl*(kind, name, target, caption: string, fields: int): bool =
  webgui.createControl(kind, name, target, caption, fields)

proc setControlProp*(name, prop, s: string, num: int): bool =
  webgui.setControlProp(name, prop, s, num)

proc addControlItems*(name: string, items: seq[string]): bool =
  webgui.addControlItems(name, items)

proc setWidgetFont*(name, fontName: string, size: int,
                    bold, italic: bool): bool =
  webgui.setWidgetFont(name, fontName, size, bold, italic)

proc setWidgetFlag*(name, prop: string, on: bool): bool =
  webgui.setWidgetFlag(name, prop, on)

proc setStatusbarWidths*(name: string, widths: seq[int]): bool =
  webgui.setStatusbarWidths(name, widths)

proc setImage*(name, path: string): bool = webgui.setImage(name, path)

proc scaleImage*(name: string, w, h: int): bool =
  webgui.scaleImage(name, w, h)

proc scrollSet*(name: string, x, y: int): bool =
  webgui.scrollSet(name, x, y)

proc focusNav*(name: string, forward: bool) = webgui.focusNav(name, forward)

proc busyCursor*(busy: bool) = webgui.busyCursor(busy)

# ---- statusbar ------------------------------------------------------------------
proc addStatusbar*(winName, name: string, fields: int): bool =
  webgui.addStatusbar(winName, name, fields)

proc setStatusText*(name, text: string, field: int): bool =
  webgui.setStatusText(name, text, field)

# ---- lists and trees --------------------------------------------------------------
proc addListColumn*(name, label: string, width: int): bool =
  webgui.addListColumn(name, label, width)

proc setListColumnWidth*(name, label: string, width: int): bool =
  webgui.setListColumnWidth(name, label, width)

proc addListRow*(name: string, values: seq[string]): bool =
  webgui.addListRow(name, values)

proc addTreeBranch*(treeName, branchName, label: string): bool =
  webgui.addTreeBranch(treeName, branchName, label)

proc addTreeLeafAt*(target, label: string): bool =
  webgui.addTreeLeafAt(target, label)

# ---- menus ---------------------------------------------------------------------
proc addMenu*(winName, menuName, label: string): bool =
  webgui.addMenu(winName, menuName, label)

proc addMenuItemEx*(menuName, name, label, shortcut: string,
                    checkable: bool, body: NodeBody): bool =
  webgui.addMenuItemEx(menuName, name, label, shortcut, checkable, body)

proc addMenuSeparator*(menuName: string): bool =
  webgui.addMenuSeparator(menuName)

proc clearMenuItems*(menuName: string): bool =
  webgui.clearMenuItems(menuName)

proc addSubmenu*(menuName, subName, label: string): bool =
  webgui.addSubmenu(menuName, subName, label)

proc isMenuItem*(name: string): bool = webgui.isMenuItem(name)

proc setMenuItemProp*(name, prop: string, on: bool): bool =
  webgui.setMenuItemProp(name, prop, on)

proc menuItemChecked*(name: string): bool = webgui.menuItemChecked(name)

proc removeMenuItem*(name: string): bool = webgui.removeMenuItem(name)

proc popupMenu*(name: string): bool = webgui.popupMenu(name)

proc controlMenuLabelText*(): string = webgui.controlMenuLabelText()

# ---- toolbar ---------------------------------------------------------------------
proc addToolbar*(winName, name: string): bool =
  webgui.addToolbar(winName, name)

proc addTool*(tbName, name, label, shortcut: string, body: NodeBody): bool =
  webgui.addTool(tbName, name, label, shortcut, body)

proc addToolbarSeparator*(tbName: string): bool =
  webgui.addToolbarSeparator(tbName)

# ---- editor ------------------------------------------------------------------------
proc editorOp*(name, op: string): bool = webgui.editorOp(name, op)

proc selectRange*(name: string, a, b: int) =
  webgui.selectRange(name, a, b)

proc gotoLine*(name: string, lineNo: int) = webgui.gotoLine(name, lineNo)

proc readControlText*(name: string): string =
  webgui.readControlText(name)

proc readControlValueAny*(name: string): GuiVal =
  let (k, sv, iv, bv) = webgui.webReadValue(name)
  case k
  of "bool": GuiVal(kind: guiValueBool, b: bv)
  of "int": GuiVal(kind: guiValueInt, i: int64(iv))
  else: GuiVal(kind: guiValueStr, s: sv)

proc readControlSelection*(name: string): string =
  webgui.readControlSelection(name)

proc readControlCaret*(name: string, part: string = "line"): int =
  webgui.readControlCaret(name, part)

proc webReadAny*(what, name: string, part = ""): JsonNode =
  webgui.webRead(what, name, part)

# ---- dialogs -------------------------------------------------------------------
proc msgBox*(text, kind: string): string = webgui.msgBox(text, kind)

proc controlMessageBox*(text, kind: string): string =
  webgui.controlMessageBox(text, kind)

proc controlInputDialog*(prompt, kind: string,
                         choices: seq[string]): tuple[ok: bool, text: string] =
  webgui.controlInputDialog(prompt, kind, choices)

proc controlFileDialog*(save: bool): string = webgui.controlFileDialog(save)

proc controlFolderDialog*(): string = webgui.controlFolderDialog()

proc controlColorDialog*(): string = webgui.controlColorDialog()

# ---- clipboard --------------------------------------------------------------------
proc setClipboard*(text: string) = webgui.setClipboard(text)

proc readClipboard*(): string =
  let v = webgui.webRead("clipboard", "")
  if v.isNil: return ""
  if v.kind == JString: return v.getStr()
  return ""

# ---- timers -----------------------------------------------------------------------
proc timerStart*(ms: int, name: string, repeat: bool, body: NodeBody): bool =
  webgui.timerStart(ms, name, repeat, body)

proc stopTimer*(name: string): bool = webgui.stopTimer(name)

# ---- event loop ----------------------------------------------------------------------
proc runEventLoop*(winName: string) =
  ## run the loop until every window is closed (the web backend pumps
  ## browser events; the program's handlers run on this side)
  webgui.webRunEventLoop(winName)
