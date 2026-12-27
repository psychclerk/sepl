## GUI statement execution for the Nim runtime (Windows, Win32 backend).
## Included from exec.nim when building on Windows; `sepl/gui` is already
## imported by interp.nim.

proc valToInt(v: SeplValue): int =
  case v.kind
  of vkInt: int(v.i)
  of vkFloat: int(v.f)
  of vkStr:
    try: parseInt(v.s.strip())
    except CatchableError:
      try: int(parseFloat(v.s.strip()))
      except CatchableError: 0
  of vkBool: ord(v.b)
  else: 0

var gGuiInterpRef: SeplInterpreter = nil

proc guiRunBody(body: gui.NodeBody) =
  if gGuiInterpRef != nil:
    for n in body:
      try:
        gGuiInterpRef.execute(n, gGuiInterpRef.globals)
      except SeplError:
        when defined(SEPLDBG):
          echo "handler error: ",
              (ref SeplError)(getCurrentException()).msg
        break
      except CatchableError:
        break

proc guiEnsureBound(interp: SeplInterpreter,
                    env: var OrderedTable[string, SeplValue]) =
  gGuiInterpRef = interp
  if gui.seplRunBody == nil:
    gui.seplRunBody = guiRunBody
  gui.bindWebBridge()

proc evalStr(interp: SeplInterpreter, n: Node,
             env: var OrderedTable[string, SeplValue]): string =
  toText(interp.eval(n, env))

proc lookupVarStr(interp: SeplInterpreter,
                  env: var OrderedTable[string, SeplValue],
                  name: string): string =
  ## the value of variable `name` as a string, or "" when not a string var
  if env.hasKey(name):
    let v = env[name]
    if v.kind == vkStr: return v.s
  if interp.globals.hasKey(name):
    let v = interp.globals[name]
    if v.kind == vkStr: return v.s
  return ""

proc nameExists(name: string): bool =
  gui.gWidgets.hasKey(name) or gui.gWindows.hasKey(name) or
  gui.gLayouts.hasKey(name)

proc resolveCtl(interp: SeplInterpreter,
                env: var OrderedTable[string, SeplValue],
                name: string): string =
  ## a control/window reference: the literal name when it exists, else the
  ## variable's value when that names an existing control/window
  if gui.gWidgets.hasKey(name) or gui.gWindows.hasKey(name): return name
  let v = lookupVarStr(interp, env, name)
  if v.len > 0 and (gui.gWidgets.hasKey(v) or gui.gWindows.hasKey(v)):
    return v
  name

proc resolveNewName(interp: SeplInterpreter,
                    env: var OrderedTable[string, SeplValue],
                    name: string): string =
  ## the name for something being created: literal if taken, else the
  ## variable's value when the name is a variable
  if nameExists(name): return name
  let v = lookupVarStr(interp, env, name)
  if v.len > 0: return v
  name

proc resolveTargetName(interp: SeplInterpreter,
                       env: var OrderedTable[string, SeplValue],
                       name: string): string =
  ## a container reference (layout/window/toolbar/control): literal when it
  ## exists, else the variable's value
  if nameExists(name) or gui.toolbars().hasKey(name): return name
  let v = lookupVarStr(interp, env, name)
  if v.len > 0: return v
  name

proc execGuiStmt(interp: SeplInterpreter, node: Node,
                 env: var OrderedTable[string, SeplValue]): bool =
  ## Runs a GUI statement with the Win32 engine; false = not a GUI statement.
  when defined(SEPLDBG):
    echo "guiexec node line=", node.line
  guiEnsureBound(interp, env)

  if node of CreateWindowStmt:
    gui.createWindow(CreateWindowStmt(node).name)
    return true

  if node of ShowWindowStmt:
    if not gui.showWindowSafe(ShowWindowStmt(node).name):
      raise seplError("Window '" & ShowWindowStmt(node).name & "' not found",
                      node.line)
    return true

  if node of CloseWindowStmt:
    if not gui.closeWindow(CloseWindowStmt(node).name):
      raise seplError("Window '" & CloseWindowStmt(node).name & "' not found",
                      node.line)
    return true

  if node of SetWindowPropStmt:
    let s = SetWindowPropStmt(node)
    var winName = s.name
    if winName == "__current__":
      winName = gui.gCurrentWindowName()
      if winName.len == 0: winName = "mainWindow"
    case s.prop
    of "size":
      let a = interp.eval(s.valueA, env)
      let b = interp.eval(s.valueB, env)
      if not gui.setWindowProp(winName, "size", "", valToInt(a), valToInt(b)):
        raise seplError("Window '" & winName & "' not found", node.line)
    of "position":
      let a = interp.eval(s.valueA, env)
      let b = interp.eval(s.valueB, env)
      if not gui.setWindowProp(winName, "position", "", valToInt(a), valToInt(b)):
        raise seplError("Window '" & winName & "' not found", node.line)
    of "title":
      if not gui.setWindowProp(winName, "title", evalStr(interp, s.valueA, env), 0, 0):
        raise seplError("Window '" & winName & "' not found", node.line)
    of "background":
      if not gui.setWindowProp(winName, "background", evalStr(interp, s.valueA, env), 0, 0):
        raise seplError("Window '" & winName & "' not found", node.line)
    else:
      raise seplError("Unknown window property '" & s.prop & "'", node.line)
    return true

  if node of SetWindowLayoutStmt:
    let s = SetWindowLayoutStmt(node)
    if not gui.setWindowLayoutRoot(s.window, s.layout):
      raise seplError("Cannot use layout '" & s.layout & "' on window '" &
                      s.window & "'", node.line)
    return true

  if node of AutofitStmt:
    gui.autofitWindow(AutofitStmt(node).name)
    return true

  if node of CenterWindowStmt:
    gui.centerWindow(CenterWindowStmt(node).name)
    return true

  if node of CancelCloseStmt:
    gui.requestCancelClose()
    return true

  if node of CopyToClipboardStmt:
    let c = CopyToClipboardStmt(node)
    gui.setClipboard(toText(interp.eval(c.value, env)))
    return true

  if node of RemoveTabStmt:
    let s = RemoveTabStmt(node)
    let nb = resolveCtl(interp, env, s.notebook)
    let tabName = resolveNewName(interp, env, s.tabName)
    if not gui.removeTab(nb, tabName):
      raise seplError("No tab called '" & tabName & "' in '" & nb & "'",
                      node.line)
    return true

  if node of SetStatusFieldStmt:
    let s = SetStatusFieldStmt(node)
    let ctl = resolveCtl(interp, env, s.control)
    if not gui.setStatusText(ctl, evalStr(interp, s.value, env), s.field):
      raise seplError("Control '" & ctl & "' is not a statusbar", node.line)
    return true

  if node of SetWidgetFontStmt:
    let s = SetWidgetFontStmt(node)
    let ctl = resolveCtl(interp, env, s.control)
    let size = if s.size != nil: valToInt(interp.eval(s.size, env)) else: 0
    if not gui.setWidgetFont(ctl, s.fontName, size, s.bold, s.italic):
      raise seplError("Control '" & ctl & "' not found", node.line)
    return true

  if node of SetWidgetColourStmt:
    let s = SetWidgetColourStmt(node)
    let ctl = resolveCtl(interp, env, s.control)
    let col = evalStr(interp, s.value, env)
    if gui.setWindowProp(ctl, s.ckind, col, 0, 0):
      return true
    if not gui.setControlProp(ctl, s.ckind, col, 0):
      raise seplError("Control '" & ctl & "' not found", node.line)
    return true

  if node of SetControlPropStmt:
    let s = SetControlPropStmt(node)
    let ctl = resolveCtl(interp, env, s.control)
    when defined(SEPLDBG):
      echo "guiexec SetControlPropStmt control=", ctl, " prop=", s.prop
    let v = interp.eval(s.value, env)
    case s.prop
    of "checked", "enabled":
      var miName = ctl
      if not gui.isMenuItem(miName):
        try:
          let rv = interp.lookupVar(s.control, env, node.line)
          if rv.kind == vkStr and gui.isMenuItem(rv.s): miName = rv.s
        except CatchableError: discard
      if gui.isMenuItem(miName):
        if not gui.setMenuItemProp(miName, s.prop, truthy(v)):
          raise seplError("Menu item '" & miName & "' not found", node.line)
        return true
      # widget level: checkboxes accept checked, every widget accepts enabled
      if gui.setWidgetFlag(ctl, s.prop, truthy(v)):
        return true
      raise seplError("Control '" & s.control &
                      "' does not support '" & s.prop & "'", node.line)
    of "width", "height":
      if not gui.setControlProp(ctl, s.prop, "", valToInt(v)):
        if not gui.setLayoutProp(ctl, s.prop, valToInt(v)):
          raise seplError("Control '" & ctl & "' not found", node.line)
    of "items":
      if v.kind != vkList:
        raise seplError("'items' needs a list", node.line)
      var parts: seq[string] = @[]
      for item in v.l[]:
        parts.add(toText(item))
      if not gui.addControlItems(ctl, parts):
        raise seplError("Control '" & ctl & "' cannot take items", node.line)
    else:
      if not gui.setControlProp(ctl, s.prop, toText(v), valToInt(v)):
        raise seplError("Control '" & ctl & "' not found", node.line)
      if s.prop in ["text", "caption", "label"] and s.align.len > 0:
        discard gui.setControlProp(ctl, "alignment", s.align, 0)
    return true

  if node of GuiStmt:
    let g = GuiStmt(node)
    case g.kind
    of "layout":
      var parent = g.c
      if parent.len == 0:
        parent = gui.gCurrentWindowName()
        if parent.len == 0: parent = "mainWindow"
      else:
        parent = resolveTargetName(interp, env, parent)
      if not gui.createLayout(g.a, resolveNewName(interp, env, g.b), parent):
        raise seplError("Cannot create the " & g.a & " layout '" & g.b & "' in '" &
                        g.c & "'", node.line)
    of "tab":
      if not gui.addTab(resolveCtl(interp, env, g.c),
                        resolveNewName(interp, env, g.a), g.b):
        raise seplError("Cannot add the tab '" & g.a & "' to '" & g.c & "'",
                        node.line)
    of "menu":
      let winName = if gui.gCurrentWindowName().len > 0: gui.gCurrentWindowName()
                    else: "mainWindow"
      if not gui.addMenu(winName, g.a, g.b):
        raise seplError("No window called '" & winName & "'", node.line)
    of "submenu":
      if not gui.addSubmenu(g.c, g.a, g.b):
        raise seplError("No menu called '" & g.c & "'", node.line)
    of "menuitem":
      # a=label, b=menu, c=shortcut, extra=[name, "checkable"?]
      var miName = ""
      var checkable = false
      if g.extra.len > 0 and g.extra[0] != nil:
        try:
          miName = toText(interp.eval(g.extra[0], env))
        except CatchableError: discard
      if g.extra.len > 1 and g.extra[1] != nil:
        try:
          checkable = toText(interp.eval(g.extra[1], env)) in
                      ["checkable", "radio"]
        except CatchableError: discard
      if not gui.addMenuItemEx(resolveTargetName(interp, env, g.b), miName,
                               g.a, g.c, checkable, g.body):
        raise seplError("No menu called '" & g.b & "'", node.line)
    of "menuseparator":
      if not gui.addMenuSeparator(g.a):
        raise seplError("No menu called '" & g.a & "'", node.line)
    of "menuclear":
      if not gui.clearMenuItems(resolveTargetName(interp, env, g.a)):
        raise seplError("No menu called '" & g.a & "'", node.line)
    of "msgbox":
      let msg = evalStr(interp, g.extra[0], env)
      discard gui.msgBox(msg, g.a)
    of "tool":
      let parts = g.a.split('|')
      let toolName = parts[0]
      let label = if parts.len > 1: parts[1] else: toolName
      if not gui.addTool(resolveTargetName(interp, env, g.b), toolName, label,
                         "", g.body):
        raise seplError("No toolbar called '" & g.b & "'", node.line)
    of "column":
      var width = 0
      if g.extra.len > 0:
        width = valToInt(interp.eval(g.extra[0], env))
      if not gui.addListColumn(resolveCtl(interp, env, g.b), g.a, width):
        raise seplError("Control '" & g.b & "' is not a list view", node.line)
    of "statusbarwidths":
      let v = interp.eval(g.extra[0], env)
      if v.kind != vkList:
        raise seplError("'field widths' needs a list", node.line)
      var widths: seq[int] = @[]
      for item in v.l[]:
        widths.add(valToInt(item))
      if not gui.setStatusbarWidths(resolveCtl(interp, env, g.a), widths):
        raise seplError("Control '" & g.a & "' is not a statusbar", node.line)
    of "colwidth":
      let lbl = g.b
      let lblFixed = if lbl.len >= 2 and lbl[0] == '"' and lbl[^1] == '"':
                       lbl[1 ..< ^1] else: lbl
      if not gui.setListColumnWidth(resolveCtl(interp, env, g.a), lblFixed,
                                    valToInt(interp.eval(g.extra[0], env))):
        raise seplError("No column '" & g.b & "' in '" & g.a & "'", node.line)
    of "listrow":
      let v = interp.eval(g.extra[0], env)
      if v.kind != vkList:
        raise seplError("'add a row with' needs a list", node.line)
      var vals: seq[string] = @[]
      for item in v.l[]:
        vals.add(toText(item))
      if not gui.addListRow(resolveCtl(interp, env, g.a), vals):
        raise seplError("Control '" & g.a & "' is not a list view", node.line)
    of "treebranch":
      if not gui.addTreeBranch(resolveCtl(interp, env, g.c), g.a, g.b):
        raise seplError("Control '" & g.c & "' is not a tree", node.line)
    of "treeleaf":
      let label = evalStr(interp, g.extra[0], env)
      if not gui.addTreeLeafAt(resolveCtl(interp, env, g.b), label):
        raise seplError("Control '" & g.b & "' is not a tree or branch",
                        node.line)
    of "separator":
      if gui.isToolbarName(g.a):
        discard gui.addToolbarSeparator(g.a)
      else:
        if not gui.createControl("separator", "", g.a, "", 0):
          raise seplError("Cannot add a separator to '" & g.a & "'", node.line)
    of "hide":
      if not gui.hideControl(resolveCtl(interp, env, g.a)):
        raise seplError("Nothing called '" & g.a & "' to hide", node.line)
    of "focus":
      if not gui.focusControl(resolveCtl(interp, env, g.a)):
        raise seplError("Nothing called '" & g.a & "' to focus", node.line)
    of "destroy":
      if not gui.destroyControl(resolveCtl(interp, env, g.a)):
        raise seplError("Nothing called '" & g.a & "' to destroy", node.line)
    of "winstate":
      if not gui.applyWindowState(resolveCtl(interp, env, g.a), g.b):
        raise seplError("No window called '" & g.a & "'", node.line)
    of "button", "label", "heading", "textbox", "textarea",
       "checkbox", "dropdown", "listbox", "slider", "spinner", "progressbar",
       "listview", "tree", "codeeditor", "markdownviewer", "webview", "image",
       "radio button", "date picker", "time picker", "font picker",
       "color picker", "three state checkbox",
       "statusbar", "toolbar":
      # control add: a=name, b=target, c=align, extra=[caption, icon...]
      # names and targets may be variables holding the actual name
      var name = resolveNewName(interp, env, g.a)
      var caption = ""
      var icon = ""
      var fields = 0
      var textIdx = 0
      if g.kind == "statusbar" and g.extra.len > 0:
        fields = valToInt(interp.eval(g.extra[0], env))
        textIdx = 1
      if g.extra.len > textIdx:
        caption = toText(interp.eval(g.extra[textIdx], env))
      if g.extra.len > textIdx + 1:
        icon = toText(interp.eval(g.extra[textIdx + 1], env))
      if g.kind == "statusbar" or g.kind == "toolbar":
        let winName = if g.b.len > 0: resolveTargetName(interp, env, g.b)
                      else: "mainWindow"
        if g.kind == "statusbar":
          if not gui.addStatusbar(winName, name, fields):
            raise seplError("No window called '" & winName & "'", node.line)
        else:
          if not gui.addToolbar(winName, name):
            raise seplError("No window called '" & winName & "'", node.line)
        return true
      let target = resolveTargetName(interp, env, g.b)
      if not gui.createControl(g.kind, name, target, caption, fields):
        raise seplError("Cannot add the " & g.kind & " '" & name & "' to '" &
                        target & "'", node.line)
      if g.c.len > 0:
        discard gui.setControlProp(name, "alignment", g.c, 0)
    else:
      raise seplError("Unknown GUI statement '" & g.kind & "'", node.line)
    return true

  if node of WhenStmt:
    let s = WhenStmt(node)
    when defined(SEPLDBG):
      echo "guiexec WhenStmt widget=", s.widget, " event=", s.event,
           " bodyLen=", s.body.len
    gui.addHandler(resolveCtl(interp, env, s.widget), s.event, s.body)
    return true

  if node of BindStmt:
    let s = BindStmt(node)
    gui.addHandler(resolveCtl(interp, env, s.widget), s.event, s.body)
    return true

  if node of TimerStmt:
    let s = TimerStmt(node)
    if s.tkind == "stop":
      if not gui.stopTimer(s.name):
        raise seplError("No timer called '" & s.name & "'", node.line)
      return true
    let scale = case s.unit
      of "millisecond", "milliseconds": 1
      of "minute", "minutes": 60000
      else: 1000
    let ms = int(valToInt(interp.eval(s.duration, env)) * scale)
    if not gui.timerStart(ms, s.name, s.tkind == "every", s.body):
      raise seplError("Timers need a window and the event loop", node.line)
    return true

  if node of RunEventLoopStmt:
    gui.runEventLoop(RunEventLoopStmt(node).name)
    return true

  if node of EditorEditOpStmt:
    let s = EditorEditOpStmt(node)
    if not gui.editorOp(resolveCtl(interp, env, s.widget), s.op):
      raise seplError("Control '" & s.widget & "' does not support '" & s.op & "'",
                      node.line)
    return true

  if node of EditorSelectRangeStmt:
    let s = EditorSelectRangeStmt(node)
    gui.selectRange(resolveCtl(interp, env, s.widget),
                    valToInt(interp.eval(s.start, env)),
                    valToInt(interp.eval(s.endPos, env)))
    return true

  if node of GoToLineStmt:
    let s = GoToLineStmt(node)
    gui.gotoLine(resolveCtl(interp, env, s.widget),
                 valToInt(interp.eval(s.lineNo, env)))
    return true

  false
