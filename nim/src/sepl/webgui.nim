## sepl --web GUI backend: implements the same proc surface as gui.nim
## but streams every GUI operation to a browser over a WebSocket and
## round-trips reads and dialogs. The interpreter, files, databases and
## modules stay native on the server.

import std/[json, tables, strutils, net, syncio, os]
import sepl/ast
import sepl/websock

type NodeBody* = seq[Node]

var gSrv: WsServer = nil
var gConnected = false
var gBuffer: seq[JsonNode] = @[]      # commands sent before the browser is ready
var gPageHtml = ""
var gUploadPaths: Table[int, string]  # dialog id -> uploaded file path
var gOpenWindows: seq[string] = @[]
var gCurrentWin = ""
var gLastMenuLabel = ""
var gCloseVeto = false
var gQuit = false
var gNextReadId = 1
var gReplyValue: JsonNode = nil       # result of the read being waited for

# callbacks set by gui.nim (avoid the module cycle)
var webRunNodeBody*: proc(body: NodeBody) {.closure.}
var webFireWidgetEvent*: proc(widget, event: string) {.closure.}
var webNameKnownHook*: proc(name: string): bool {.closure.}

# ---------- registries ----------
var gWebNames: Table[string, string]  # name -> kind (window/control/layout/
                                      # tabpage/menu/toolbar/branch)
var gWebHandlers: Table[string, NodeBody]   # handler id -> body
var gWebHandlerLabels: Table[string, string]
var gWebHandlerNames: Table[string, string] # SEPL name -> handler id

proc webGuiActive*(): bool = gSrv != nil

proc webGuiPort*: int =
  if gSrv != nil: gSrv.port else: 0

proc webCloseWindow*(name: string): bool

proc guiSend(cmd: JsonNode) =
  if gConnected:
    try:
      sendFrameText(gSrv.client, $cmd)
    except CatchableError:
      gConnected = false
      gBuffer.add(cmd)
  else:
    gBuffer.add(cmd)

# ---------- op helpers (mirror the glue dispatcher's S.gui signature) ----------
proc opGui(kind, a, b, c: string, extras: seq[JsonNode] = @[],
           handlerId = -1) =
  var cmd = %*{"t": "gui", "kind": kind, "a": a, "b": b, "c": c}
  if handlerId >= 0:
    cmd["handler"] = %("h" & $handlerId)
  if extras.len > 0:
    cmd["extras"] = %extras
  guiSend(cmd)

proc opSimple(op: string, a: string, extras: seq[JsonNode] = @[]) =
  ## ops the driver maps to a specific S.* call
  var cmd = %*{"t": op, "a": a}
  if extras.len > 0:
    cmd["extras"] = %extras
  guiSend(cmd)

proc webSendRaw*(cmd: JsonNode) = guiSend(cmd)

# ---------- round-trips ----------
proc dispatchMsg(m: JsonNode, waitId: int, found: var JsonNode) =
  let t = m.getOrDefault("t").getStr("")
  when defined(SEPLDBG):
    stderr.writeLine("webgui dispatch: " & $m)
    flushFile(stderr)
  case t
  of "readr":
    if m.getOrDefault("id").getInt(-1) == waitId:
      found = m.getOrDefault("value")
  of "dialogr", "msgboxr":
    let id = m.getOrDefault("id").getInt(-1)
    if t == "dialogr" and gUploadPaths.hasKey(id):
      # a file picked in the browser: answer with the resolved server path
      m["text"] = %gUploadPaths[id]
      gUploadPaths.del(id)
    if id == waitId:
      found = m
  of "upload":
    # the browser picked a file: keep its content on the server side
    let id = m.getOrDefault("id").getInt(-1)
    let fname = m.getOrDefault("name").getStr("")
    let content = m.getOrDefault("content").getStr("")
    if fname.len > 0:
      var path = ""
      if fileExists(fname):
        path = absolutePath(fname)
      else:
        try:
          createDir("sepl-uploads")
          path = absolutePath("sepl-uploads" / fname)
          writeFile(path, content)
        except CatchableError:
          path = ""
      if path.len > 0:
        gUploadPaths[id] = path
  of "event":
    if webFireWidgetEvent != nil:
      webFireWidgetEvent(m.getOrDefault("widget").getStr(""),
                         m.getOrDefault("event").getStr(""))
  of "handler":
    let hname = m.getOrDefault("id").getStr("")
    if gWebHandlers.hasKey(hname) and webRunNodeBody != nil:
      gLastMenuLabel = gWebHandlerLabels.getOrDefault(hname, "")
      webRunNodeBody(gWebHandlers[hname])
  of "close":
    let name = m.getOrDefault("name").getStr("")
    discard webCloseWindow(name)
  of "ready":
    found = newJString("ready")
  else:
    discard

proc webPumpInto*(found: var JsonNode, waitId: int) =
  ## read one message from the browser and dispatch it; `found` is set when
  ## the awaited reply with `waitId` arrives
  try:
    let raw = wsRecvMsg(gSrv)
    when defined(SEPLDBG):
      stderr.writeLine("webgui raw: " & raw)
      flushFile(stderr)
    let m = parseJson(raw)
    dispatchMsg(m, waitId, found)
  except CatchableError as e:
    when defined(SEPLDBG):
      stderr.writeLine("webgui recv error: " & e.msg)
      flushFile(stderr)
    gQuit = true
    if found == nil:
      found = newJNull()

proc webWaitReply*(id: int): JsonNode =
  var found: JsonNode = nil
  while found == nil and not gQuit:
    webPumpInto(found, id)
  result = found

# ---------- request helpers ----------
proc nextId(): int =
  inc(gNextReadId)
  gNextReadId

var gLastText: Table[string, string]           # control -> last text sent
var gLastVal: Table[string, tuple[k: string, s: string, i: int, b: bool]]

proc connected*(): bool = gSrv != nil and gConnected

proc cacheText(name, text: string) =
  gLastText[name] = text

proc cacheValue(name, k, s: string, i: int, b: bool) =
  gLastVal[name] = (k, s, i, b)

proc webRead*(what, name: string, part = ""): JsonNode =
  if not connected():
    # no browser yet: answer from the cache of what the program last sent
    case what
    of "text": return %*gLastText.getOrDefault(name, "")
    of "value":
      let v = gLastVal.getOrDefault(name, ("str", "", 0, false))
      case v.k
      of "bool": return %v.b
      of "int": return %v.i
      else: return %*v.s
    of "selection": return %*""
    of "caret": return %1
    of "position", "size", "scroll": return %*[0, 0]
    of "maximized", "minimized": return %false
    of "itemcount": return %0
    of "selectedrow": return newJNull()
    of "selectednumber": return %0
    of "statusfield": return %*gLastText.getOrDefault(name, "")
    of "clipboard": return %*""
    of "mouse": return %*[0, 0]
    of "dialogresult": return %*""
    of "droppedfiles": return %*[]
    of "checked": return %false
    of "menulabel": return %*""
    else: return newJNull()
  let id = nextId()
  var cmd = %*{"t": "read", "id": id, "what": what, "name": name}
  if part.len > 0:
    cmd["part"] = %part
  guiSend(cmd)
  webWaitReply(id)

proc webDialog*(kind: string, args: JsonNode): JsonNode =
  if not connected():
    return %*{"ok": false, "text": ""}
  let id = nextId()
  var cmd = %*{"t": "dialog", "id": id, "kind": kind}
  for k, v in args:
    cmd[k] = v
  guiSend(cmd)
  let r = webWaitReply(id)
  if r.isNil:
    return %*{"ok": false, "text": ""}
  r

# ---------- server lifecycle ----------
proc webGuiStart*(port: int, pageHtml: string): int =
  ## open the listener and return; the browser connects when the page is
  ## opened (accepted on the first round-trip or at the event loop).
  ## Commands are buffered until then.
  var p = port
  var srv: WsServer = nil
  while srv == nil and p < port + 10:
    try:
      srv = openWsServer(p)
    except CatchableError:
      inc(p)
  if srv == nil:
    raise newException(CatchableError,
      "could not open a port between " & $port & " and " & $(port + 9))
  gSrv = srv
  gPageHtml = pageHtml
  echo "SEPL web server running at http://localhost:" & $p &
       " — open it in a browser"
  echo "Press Ctrl+C to stop."
  flushFile(stdout)
  result = p

proc webEnsureClient*() =
  ## accept a browser (blocking) when one is needed and none is connected
  if gSrv == nil or gConnected or gQuit: return
  serveUntilUpgrade(gSrv, gPageHtml)
  gConnected = true
  var found: JsonNode = nil
  while found == nil and not gQuit:
    webPumpInto(found, -1)
  for cmd in gBuffer:
    sendFrameText(gSrv.client, $cmd)
  gBuffer = @[]

proc webGuiStop*() =
  if gSrv != nil:
    try:
      if gConnected:
        wsSendClose(gSrv.client)
        gSrv.client.close()
      gSrv.listener.close()
    except CatchableError:
      discard
  gSrv = nil
  gConnected = false

proc webQuitRequested*(): bool = gQuit

# ---------- windows ----------
proc createWindow*(name: string) =
  gWebNames[name] = "window"
  gOpenWindows.add(name)
  gCurrentWin = name
  opGui("window", name, "", "")

proc showWindowSafe*(name: string): bool =
  if not gWebNames.hasKey(name): return false
  gCurrentWin = name
  opSimple("show", name)
  true

proc showWindowModal*(name: string): bool =
  ## show the window as an app-modal dialog and wait until it is closed
  if not gWebNames.hasKey(name): return false
  webEnsureClient()
  gCurrentWin = name
  opSimple("showmodal", name)
  while name in gOpenWindows and not gQuit:
    var found: JsonNode = nil
    webPumpInto(found, -1)
  true

proc setWindowProp*(name, prop: string, s: string, a, b: int): bool =
  if not gWebNames.hasKey(name): return false
  var extras: seq[JsonNode] = @[]
  case prop
  of "title", "background", "icon":
    extras.add(%s)
  of "opacity", "fullscreen", "resizable", "ontop":
    extras.add(%s)
  else:
    extras.add(%a)
    extras.add(%b)
  opGui("winprop", name, prop, s, extras)
  true

proc webCloseWindow*(name: string): bool =
  if not gWebNames.hasKey(name): return false
  gCloseVeto = false
  if webFireWidgetEvent != nil:
    webFireWidgetEvent(name, "closed")
  if gCloseVeto: return true
  opSimple("doclose", name)
  for i, w in gOpenWindows:
    if w == name:
      gOpenWindows.delete(i)
      break
  gWebNames.del(name)
  if gOpenWindows.len == 0:
    gQuit = true
  true

proc centerWindow*(name: string) = opSimple("center", name)
proc autofitWindow*(name: string) = opSimple("autofit", name)

proc setWindowLayoutRoot*(winName, layoutName: string): bool =
  if not gWebNames.hasKey(winName): return false
  opGui("winlayout", winName, layoutName, "")
  true

# ---------- layouts ----------
proc createLayout*(kind, name, parent: string): bool =
  if not gWebNames.hasKey(parent): return false
  gWebNames[name] = "layout"
  opGui("layout", kind, name, parent)
  true

proc setLayoutProp*(name, prop: string, num: int): bool =
  if not gWebNames.hasKey(name): return false
  if prop == "width":
    opGui("ctlprop", name, "width", "", @[%num])
  elif prop == "height":
    opGui("ctlprop", name, "height", "", @[%num])
  true

proc addTab*(tabLayoutName, pageName, label: string): bool =
  if not gWebNames.hasKey(tabLayoutName): return false
  gWebNames[pageName] = "tabpage"
  opGui("tab", pageName, label, tabLayoutName)
  true

proc removeTab*(tabLayoutName, pageName: string): bool =
  if not gWebNames.hasKey(pageName): return false
  gWebNames.del(pageName)
  opGui("removetab", pageName, tabLayoutName, "")
  true

# ---------- controls ----------
proc createControl*(kind, name, target, caption: string, fields: int): bool =
  if not gWebNames.hasKey(target): return false
  let k = if kind == "listbox": "list" else: kind
  gWebNames[name] = k
  var extras: seq[JsonNode] = @[]
  if caption.len > 0:
    extras.add(%caption)
  opGui(k, name, target, "", extras)
  true

proc setControlProp*(name, prop, s: string, num: int): bool =
  if not gWebNames.hasKey(name) and not gWebHandlerNames.hasKey(name):
    return false
  if prop == "alignment" and s notin ["left", "right", "center"]:
    return false
  if prop == "items":
    return false
  let val = if s.len == 0 and num != 0: $num else: s
  case prop
  of "text", "caption", "label", "title":
    cacheText(name, val)
  of "value":
    let kind = gWebNames.getOrDefault(name, "")
    case kind
    of "checkbox":
      cacheValue(name, "bool", "", 0, val.toLowerAscii() == "true")
    of "radiobutton":
      cacheValue(name, "bool", "", 0, val.toLowerAscii() == "true")
    of "slider", "spinner", "progressbar":
      cacheValue(name, "int", "", num, false)
    else:
      cacheValue(name, "str", val, 0, false)
  else:
    discard
  opGui("ctlprop", name, prop, val)
  true

proc addControlItems*(name: string, items: seq[string]): bool =
  if not gWebNames.hasKey(name): return false
  var arr = newJArray()
  for it in items:
    arr.add(%it)
  opGui("ctlprop", name, "items", "", @[arr])
  true

proc setWidgetFont*(name, fontName: string, size: int,
                   bold, italic: bool): bool =
  if not gWebNames.hasKey(name): return false
  opGui("font", name, fontName, "",
        @[%size, %bold, %italic])
  true

proc setImage*(name, path: string): bool =
  if not gWebNames.hasKey(name): return false
  opGui("ctlprop", name, "image", path)
  true

proc addListColumn*(name, label: string, width: int): bool =
  if not gWebNames.hasKey(name): return false
  opGui("column", label, name, "", @[%width])
  true

proc addListRow*(name: string, values: seq[string]): bool =
  if not gWebNames.hasKey(name): return false
  var arr = newJArray()
  for v in values:
    arr.add(%v)
  opGui("listrow", name, "", "", @[arr])
  true

proc setListColumnWidth*(name, label: string, width: int): bool =
  if not gWebNames.hasKey(name): return false
  opGui("colwidth", name, label, "", @[%width])
  true

# ---------- statusbar ----------
proc addStatusbar*(winName, name: string, fields: int): bool =
  if not gWebNames.hasKey(winName): return false
  gWebNames[name] = "statusbar"
  opGui("statusbar", name, winName, "", @[%fields])
  true

proc setStatusText*(name, text: string, field: int): bool =
  if not gWebNames.hasKey(name): return false
  if field <= 1: cacheText(name, text)
  opSimple("statusfield", name, @[%text, %field])
  true

# ---------- menus ----------
proc addMenu*(winName, menuName, label: string): bool =
  gWebNames[menuName] = "menu"
  opGui("menu", menuName, label, winName)
  true

proc addMenuItemEx*(menuName, name, label, shortcut: string,
                   checkable: bool, body: NodeBody): bool =
  if not gWebNames.hasKey(menuName): return false
  var handlerId = -1
  if body.len > 0:
    handlerId = nextId()
    gWebHandlers["h" & $handlerId] = body
    gWebHandlerLabels["h" & $handlerId] = label
  if name.len > 0:
    gWebHandlerNames[name] = "h" & $handlerId
  var extras: seq[JsonNode] = @[%name]
  if checkable:
    extras.add(%"checkable")
  opGui("menuitem", label, menuName, shortcut, extras, handlerId)
  true

proc addMenuSeparator*(menuName: string): bool =
  if not gWebNames.hasKey(menuName): return false
  opGui("menuseparator", menuName, "", "")
  true

proc clearMenuItems*(menuName: string): bool =
  if not gWebNames.hasKey(menuName): return false
  opGui("menuclear", menuName, "", "")
  true

proc addSubmenu*(menuName, subName, label: string): bool =
  if not gWebNames.hasKey(menuName): return false
  gWebNames[subName] = "menu"
  opGui("submenu", subName, label, menuName)
  true

proc isMenuItem*(name: string): bool =
  gWebHandlerNames.hasKey(name)

proc setMenuItemProp*(name, prop: string, on: bool): bool =
  if not gWebHandlerNames.hasKey(name): return false
  opGui("ctlprop", name, prop, "", @[%on])
  true

proc menuItemChecked*(name: string): bool =
  let v = webRead("value", name)
  if v.isNil: return false
  if v.kind == JBool: return v.getBool()
  v.getStr() == "true"

proc removeMenuItem*(name: string): bool =
  if not gWebHandlerNames.hasKey(name): return false
  gWebHandlerNames.del(name)
  opGui("menuitemremove", name, "", "")
  true

proc popupMenu*(name: string): bool =
  if not gWebNames.hasKey(name): return false
  opSimple("popupmenu", name)
  true

proc controlMenuLabelText*(): string = gLastMenuLabel

# ---------- toolbar ----------
proc addToolbar*(winName, name: string): bool =
  if not gWebNames.hasKey(winName): return false
  gWebNames[name] = "toolbar"
  opGui("toolbar", name, winName, "")
  true

proc addTool*(tbName, name, label, shortcut: string, body: NodeBody): bool =
  if not gWebNames.hasKey(tbName): return false
  gWebNames[name] = "tool"
  var handlerId = -1
  if body.len > 0:
    handlerId = nextId()
    gWebHandlers["h" & $handlerId] = body
    gWebHandlerLabels["h" & $handlerId] = label
  opGui("tool", name & "|" & label, tbName, shortcut, @[], handlerId)
  true

proc addToolbarSeparator*(tbName: string): bool =
  if not gWebNames.hasKey(tbName): return false
  opGui("separator", tbName, "", "")
  true

# ---------- tree ----------
proc addTreeBranch*(treeName, branchName, label: string): bool =
  if not gWebNames.hasKey(treeName): return false
  gWebNames[branchName] = "branch"
  opGui("treebranch", branchName, label, treeName)
  true

proc addTreeLeafAt*(target, label: string): bool =
  if not gWebNames.hasKey(target): return false
  opGui("treeleaf", "", target, "", @[%label])
  true

proc addTreeLeaf*(treeName, parentName, label: string): bool =
  if not gWebNames.hasKey(parentName): return false
  opGui("treeleaf", "", parentName, "", @[%label])
  true

# ---------- editor ----------
proc selectRange*(name: string, a, b: int) =
  opSimple("selrange", name, @[%a, %b])

proc gotoLine*(name: string, lineNo: int) =
  opSimple("gotoline", name, @[%lineNo])

proc editorOp*(name, op: string): bool =
  if not gWebNames.hasKey(name): return false
  opSimple("editop", name, @[%op])
  true

# ---------- misc ----------
proc scaleImage*(name: string, w, h: int): bool =
  if not gWebNames.hasKey(name): return false
  opGui("scaleimage", name, "", "", @[%w, %h])
  true

proc scrollSet*(name: string, x, y: int): bool =
  if not gWebNames.hasKey(name): return false
  opGui("scrollset", name, "", "", @[%x, %y])
  true

proc focusNav*(name: string, forward: bool) =
  opGui("focusnav", name, "", "", @[%forward])

proc busyCursor*(busy: bool) =
  opGui("cursor", "", "", "", @[%busy])

proc setClipboard*(text: string) =
  opSimple("clipboard", text)

proc requestCancelClose*() =
  gCloseVeto = true

proc webNameExists*(name: string): bool =
  gWebNames.hasKey(name) or gWebHandlerNames.hasKey(name)

proc webIsToolbar*(name: string): bool =
  gWebNames.getOrDefault(name, "") == "toolbar"

proc webOpenWindowCount*(): int = gOpenWindows.len

proc webCurrentWindowName*(): string = gCurrentWin

# ---------- reads ----------
proc readControlText*(name: string): string =
  let v = webRead("text", name)
  if v.isNil: return ""
  case v.kind
  of JString: return v.getStr()
  of JInt: return $v.getInt()
  of JFloat: return $v.getFloat()
  of JBool: return $(if v.getBool(): "true" else: "false")
  else: return ""

proc webReadValue*(name: string): tuple[kind: string, s: string, i: int,
                                           b: bool] =
  let v = webRead("value", name)
  if v.isNil: return ("str", "", 0, false)
  case v.kind
  of JBool: return ("bool", "", 0, v.getBool())
  of JInt: return ("int", "", int(v.getInt()), false)
  of JFloat: return ("int", "", int(v.getFloat()), false)
  of JString: return ("str", v.getStr(), 0, false)
  else: return ("str", "", 0, false)

proc readControlSelection*(name: string): string =
  let v = webRead("selection", name)
  if v.isNil: return ""
  if v.kind == JString: return v.getStr()
  if v.kind == JArray:
    var parts: seq[string] = @[]
    for it in v:
      parts.add(it.getStr(""))
    return parts.join(", ")
  return ""

proc readControlCaret*(name: string, part: string = "line"): int =
  let v = webRead("caret", name, part)
  if v.isNil: return 1
  if v.kind == JInt: return int(v.getInt())
  try:
    return parseInt(v.getStr("1"))
  except CatchableError:
    return 1

# ---------- dialogs ----------
proc msgBox*(text, kind: string): string =
  let id = nextId()
  guiSend(%*{"t": "msgbox", "id": id, "kind": kind, "text": text})
  discard webWaitReply(id)
  "ok"

proc controlMessageBox*(text, kind: string): string = msgBox(text, kind)

proc controlInputDialog*(prompt, kind: string,
                        choices: seq[string]): tuple[ok: bool, text: string] =
  var arr = newJArray()
  for c in choices:
    arr.add(%c)
  let r = webDialog("input", %*{"prompt": prompt, "itype": kind,
                                "choices": arr})
  if r.isNil or r.kind == JNull:
    return (false, "")
  let okv = r.getOrDefault("ok")
  let ok = if okv.isNil: false else: okv.getBool(false)
  let tv = r.getOrDefault("text")
  let txt = if tv.isNil: "" else: tv.getStr("")
  return (ok, txt)

proc controlFileDialog*(save: bool): string =
  let r = webDialog("file", %*{"save": save})
  if r.isNil: return ""
  r.getOrDefault("text").getStr("")

proc controlFolderDialog*(): string =
  let r = webDialog("folder", %*{})
  if r.isNil: return ""
  r.getOrDefault("text").getStr("")

proc controlColorDialog*(): string =
  let r = webDialog("color", %*{})
  if r.isNil: return ""
  r.getOrDefault("text").getStr("")

# ---------- event loop ----------
proc webRunEventLoop*(winName: string) =
  webEnsureClient()
  if winName.len > 0 and gWebNames.hasKey(winName):
    gCurrentWin = winName
    opSimple("show", winName)
  elif gOpenWindows.len > 0:
    gCurrentWin = gOpenWindows[0]
  gQuit = false
  while not gQuit:
    var found: JsonNode = nil
    webPumpInto(found, -1)

proc webQuitLoop*() =
  gQuit = true

proc setWidgetFlag*(name, prop: string, on: bool): bool =
  if not gWebNames.hasKey(name): return false
  var extras: seq[JsonNode] = @[%on]
  opGui("ctlprop", name, prop, "", extras)
  true

proc setStatusbarWidths*(name: string, widths: seq[int]): bool =
  if not gWebNames.hasKey(name): return false
  var arr = newJArray()
  for w in widths: arr.add(%w)
  opGui("statusbarwidths", name, "", "", @[arr])
  true

proc hideOrShow*(name: string, show: bool): bool =
  if not gWebNames.hasKey(name): return false
  opSimple(if show: "showctl" else: "hide", name)
  true

proc focusControl*(name: string): bool =
  if not gWebNames.hasKey(name): return false
  opSimple("focus", name)
  true

proc destroyControl*(name: string): bool =
  if not gWebNames.hasKey(name): return false
  discard webCloseWindow(name)
  true

proc windowState*(name, state: string): bool =
  if not (gWebNames.hasKey(name) and gWebNames[name] == "window"): return false
  opGui("winstate", name, state, "")
  true

proc timerStart*(ms: int, name: string, repeat: bool, body: NodeBody): bool =
  ## timers run in the browser: the page schedules them and calls the
  ## handler id back, so the body still executes on the server
  var handlerId = nextId()
  gWebHandlers["h" & $handlerId] = body
  gWebHandlerLabels["h" & $handlerId] = if name.len > 0: name else: "timer"
  var extras: seq[JsonNode] = @[%ms, %repeat]
  opGui("timer", name, if repeat: "every" else: "after", "", extras,
        handlerId)
  true

proc stopTimer*(name: string): bool =
  opSimple("stoptimer", name)
  true

proc webWire*(widget, event: string) =
  ## tell the browser to forward this widget/event pair to the server
  opSimple("wire", widget, @[%event])
