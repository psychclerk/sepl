## SEPL GUI engine: a Win32 backend mirroring the Python (wx) semantics.
import winapi
import sepl/ast
import sepl/webgui
import std/[tables, strutils, os, unicode, sequtils]

type NodeBody* = seq[Node]

var SEPL_PADDING*: int = 4
var gTooltip: HWND = HWND(0)

proc fireTimer(wp: WPARAM)
const BG_DEFAULT = rgb(240, 240, 240)

# ------------------------------------------------------------------ DPI
var gDpi: int32 = 0            # 0 = not initialised yet
var gScale: float = 1.0
var gDpiInitDone = false

proc S*(v: int): int =
  ## scale a 96-dpi pixel value to the current DPI
  int(v.float * gScale + 0.5)

proc ensureDpi*() =
  ## make the process DPI aware and read the system DPI (once)
  if gDpiInitDone: return
  gDpiInitDone = true
  let user32 = GetModuleHandleW(newWideCString("user32.dll"))
  let setCtx = cast[proc(ctx: pointer): WINBOOL {.stdcall.}](
    GetProcAddress(user32, "SetProcessDpiAwarenessContext"))
  var ok = false
  if setCtx != nil:
    # DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (HANDLE)-4
    ok = setCtx(cast[pointer](cast[int](pointer(nil)) - 4)) != 0
  if not ok:
    discard SetProcessDPIAware()
  let dc = GetDC(HWND(0))
  gDpi = GetDeviceCaps(dc, LOGPIXELSX)
  discard ReleaseDC(HWND(0), dc)
  if gDpi <= 0: gDpi = 96
  gScale = gDpi.float / 96.0
  SEPL_PADDING = S(4)

type
  ChildKind* = enum ckControl, ckLayout

  Layout* = ref object
    kind*: string          # vertical / horizontal / grid / tab
    panel*: HWND           # container panel hwnd (tab: page panel)
    tabCtrl*: HWND         # tab kind: the tab control hwnd
    name*: string
    parent*: Layout
    kids*: seq[Child]
    fixedW*, fixedH*: int  # set width/height of layout to N (-1 = unset)

  Child* = ref object
    case kind*: ChildKind
    of ckControl:
      hwnd*: HWND
      ctlKind*: string
      name*: string
    of ckLayout:
      lay*: Layout
    prop*: int             # 0 = fixed, 1 = expands
    border*: int

  Widget* = ref object
    hwnd*: HWND
    kind*: string
    name*: string
    parent*: HWND
    fg*: COLORREF          # -1 = default
    bg*: COLORREF
    font*: HFONT
    fontName*: string
    fontSize*: int
    fontBold*: bool
    fontItalic*: bool
    setW*, setH*: int      # -1 = unset
    align*: string
    updown*: HWND          # spinner
    bitmap*: HANDLE        # image
    toolbarStrings*: seq[WideCString]
    expand*: bool          # takes remaining space in its row/col
    lastNotified*: int     # last slider value reported to handlers
    pages*: seq[HWND]      # notebook: page panel hwnds
    pageNames*: seq[string]
    items*: seq[string]
    treeItems*: Table[string, HANDLE]
    columns*: seq[string]
    columnWidths*: seq[int]
    colCount*: int
    rowCount*: int
    text*: string          # colorpicker: the last picked colour

  WinInfo* = ref object
    hwnd*: HWND
    panel*: HWND
    name*: string
    root*: Layout
    rootSet*: bool
    statusBar*: HWND
    sbFields*: int
    toolbar*: HWND
    menuBar*: HMENU
    onCloseHasHandler*: bool

var
  gWidgets*: Table[string, Widget]      # by SEPL name
  gByHwnd*: Table[int, Widget]          # by hwnd
  gWindows*: Table[string, WinInfo]
  gWinByHwnd*: Table[int, WinInfo]
  gLayouts*: Table[string, Layout]
  gPanelLayout*: Table[int, Layout]     # panel hwnd -> layout
  gHandlers*: Table[string, seq[NodeBody]]      # "widget|event" -> bodies
  gIdToName*: Table[int, string]
  gMenuIdToText*: Table[int, string]
  gIdCounter* = 2000
  gMenuHandlers: Table[int, NodeBody]
  gToolHandlers: Table[int, NodeBody]
  gToolbars: Table[string, HWND]
  gBrushes*: Table[int, HBRUSH]         # colorref -> brush
  gFonts*: seq[HFONT]
  gDefaultFont*: HFONT
  gClassesDone = false
  gCancelCloseFlag* = false
  gLastMenuText* = ""
  gCurrentWindow* = ""
  gEvLoopWindow* = ""
  gEvLoopHWND* = HWND(0)
  gInEventLoop = false
  gDialogAnswer* = ""

proc colorPickerClick*(w: Widget)

var seplRunBody*: proc(body: NodeBody) {.closure.}

proc nextId(): int =
  inc gIdCounter
  gIdCounter

proc getBrush(c: COLORREF): HBRUSH =
  let key = int(c)
  if gBrushes.hasKey(key):
    return gBrushes[key]
  let b = CreateSolidBrush(c)
  gBrushes[key] = b
  b

proc dpiY(): int32 =
  ## vertical DPI for font metrics
  if gDpi > 0: gDpi
  else: 96

proc makeFont*(name: string, sizePt: int, bold, italic: bool): HFONT
proc ensureFont*(): HFONT =
  if gDefaultFont != 0:
    return gDefaultFont
  ensureDpi()
  gDefaultFont = makeFont("Segoe UI", 9, false, false)
  gDefaultFont

proc makeFont*(name: string, sizePt: int, bold, italic: bool): HFONT =
  ensureDpi()
  let pts = if sizePt > 0: sizePt else: 9
  let hh = -MulDiv(int32(pts), dpiY(), 72)
  let weight = if bold: int32(700) else: int32(400)
  CreateFontW(hh, int32(0), int32(0), int32(0), weight, DWORD(ord(italic)),
              DWORD(0), DWORD(0), DWORD(1), DWORD(0), DWORD(0), DWORD(0),
              DWORD(0), newWideCString(name))

proc parseHexColor*(s: string): COLORREF =
  ## "#RRGGBB" or a small set of names
  var t = s.strip().toLowerAscii()
  if t.startsWith("#"):
    t = t[1..^1]
    if t.len == 6:
      try:
        let v = parseHexInt(t)
        return COLORREF(((v and 0xFF) shl 16) or (v and 0xFF00) or
                        ((v shr 16) and 0xFF))
      except CatchableError:
        discard
  case t
  of "red": rgb(255, 0, 0)
  of "green": rgb(0, 128, 0)
  of "lime": rgb(0, 255, 0)
  of "blue": rgb(0, 0, 255)
  of "navy": rgb(0, 0, 128)
  of "yellow": rgb(255, 255, 0)
  of "orange": rgb(255, 165, 0)
  of "pink": rgb(255, 192, 203)
  of "purple": rgb(128, 0, 128)
  of "gray", "grey": rgb(128, 128, 128)
  of "white": rgb(255, 255, 255)
  of "black": rgb(0, 0, 0)
  of "brown": rgb(139, 69, 19)
  of "cyan": rgb(0, 255, 255)
  of "magenta": rgb(255, 0, 255)
  of "lightgray", "lightgrey": rgb(211, 211, 211)
  of "darkgray", "darkgrey": rgb(64, 64, 64)
  else: rgb(0, 0, 0)

# ---------------------------------------------------------------- panel painting
proc paintPanel(h: HWND) =
  var ps: PAINTSTRUCT
  let dc = BeginPaint(h, addr ps)
  var r: RECT
  discard GetClientRect(h, addr r)
  let w = gByHwnd.getOrDefault(int(h))
  var color = BG_DEFAULT
  if w != nil and w.bg != 0:
    color = w.bg
  discard FillRect(dc, addr r, getBrush(color))
  discard EndPaint(h, addr ps)

# ---------------------------------------------------------------- forward decls
proc reflowLayout*(lay: Layout, x, y, cw, ch: int32)
proc panelProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.}
proc frameProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.}

# ---------------------------------------------------------------- text helpers

proc wcPtr*(s: string): int =
  ## persistent UTF-16 buffer for messages that copy or read the string
  let runes = s.toRunes()
  let n = runes.len + 1
  let mem = cast[ptr UncheckedArray[uint16]](alloc(n * 2))
  for i, r in runes:
    mem[i] = uint16(ord(r))
  mem[runes.len] = 0
  cast[int](mem)

proc hwndText*(h: HWND): string =
  let n = GetWindowTextLengthW(h)
  var buf = newWideCString("", n + 1)
  discard GetWindowTextW(h, buf, n + 1)
  $buf

proc setHwndText*(h: HWND, s: string) =
  discard SetWindowTextW(h, newWideCString(s))

proc fireHandlers*(key: string) =
  when defined(SEPLDBG):
    echo "fireHandlers key=", key, " registered=", gHandlers.hasKey(key),
         " runBody=", seplRunBody != nil
  if gHandlers.hasKey(key):
    let bodies = gHandlers[key]
    for bodyList in bodies:
      if seplRunBody != nil:
        seplRunBody(bodyList)

proc handlerKey*(widget, event: string): string =
  ## canonical (lowercased) key so registration and lookup always match
  widget.toLowerAscii() & "|" & event.toLowerAscii()

proc wkindIsLabel*(k: string): bool = k == "label" or k == "heading"

# ---------------------------------------------------------------- layout engine
proc textExtentW(w: Widget, t: string): int32 =
  ## measured text width in device pixels using the widget's font
  if t.len == 0: return 0
  let dc = GetDC(w.hwnd)
  var old: HGDIOBJ
  if w.font != 0: old = SelectObject(dc, HGDIOBJ(w.font))
  var sz: POINT
  discard GetTextExtentPoint32W(dc, newWideCString(t),
                                int32(t.toRunes().len), addr sz)
  if w.font != 0: discard SelectObject(dc, old)
  discard ReleaseDC(w.hwnd, dc)
  sz.x

proc bestSize(w: Widget): (int32, int32) =
  ## (width, height) preferred size for a control kind, at the current DPI
  case w.kind
  of "label":
    (textExtentW(w, hwndText(w.hwnd)) + int32(S(4)), int32(S(20)))
  of "heading":
    (textExtentW(w, hwndText(w.hwnd)) + int32(S(8)), int32(S(26)))
  of "button":
    (textExtentW(w, hwndText(w.hwnd)) + int32(S(40)), int32(S(28)))
  of "checkbox":
    (textExtentW(w, hwndText(w.hwnd)) + int32(S(34)), int32(S(22)))
  of "textbox":
    (int32(S(120)), int32(S(26)))
  of "passwordbox":
    (int32(S(120)), int32(S(26)))
  of "textarea", "codeeditor", "markdownviewer", "webview":
    (int32(S(120)), int32(S(120)))
  of "dropdown":
    (int32(S(160)), int32(S(26)))
  of "listbox":
    (int32(S(220)), int32(S(110)))
  of "slider":
    (int32(S(120)), int32(S(34)))
  of "spinner":
    (int32(S(100)), int32(S(26)))
  of "progressbar":
    (int32(S(120)), int32(S(22)))
  of "listview":
    (int32(S(200)), int32(S(120)))
  of "tree":
    (int32(S(180)), int32(S(120)))
  of "image":
    if w.bitmap != 0:
      var bm: BITMAP
      if GetObjectW(w.bitmap, int32(sizeof(BITMAP)), addr bm) != 0 and
          bm.bmWidth > 0:
        (int32(bm.bmWidth), int32(bm.bmHeight))
      else:
        (int32(S(100)), int32(S(80)))
    else:
      (int32(S(100)), int32(S(80)))
  of "separator":
    (int32(S(2)), int32(S(2)))
  of "radiobutton", "tristate", "datepicker", "timepicker":
    (int32(S(120)), int32(S(24)))
  of "fontpicker":
    (int32(S(140)), int32(S(24)))
  of "colorpicker":
    (int32(S(100)), int32(S(26)))
  else:
    (int32(S(100)), int32(S(26)))

proc layoutPanelRect(lay: Layout, pr: RECT) =
  ## position lay.panel inside parent rect then reflow inside
  when defined(SEPLDBG):
    echo "panelRect ", lay.name, " (", pr.left, ",", pr.top, " ",
         pr.right - pr.left, "x", pr.bottom - pr.top, ")"
  discard MoveWindow(lay.panel, pr.left, pr.top,
                     pr.right - pr.left, pr.bottom - pr.top, 1)
  var cr: RECT
  discard GetClientRect(lay.panel, addr cr)
  reflowLayout(lay, 0, 0, cr.right - cr.left, cr.bottom - cr.top)

proc placeControl(w: Widget, x, y, cw, ch: int32) =
  when defined(SEPLDBG):
    echo "place ", w.name, " (", x, ",", y, " ", cw, "x", ch, ")"
  discard MoveWindow(w.hwnd, x, y, cw, ch, 1)
  if w.kind == "spinner" and w.updown != 0:
    discard SendMessageW(w.updown, UDM_SETBUDDY, WPARAM(int(w.hwnd)), 0)

proc effW(w: Widget): int32 =
  if w.setW > 0: int32(S(w.setW)) else: bestSize(w)[0]

proc effH(w: Widget): int32 =
  if w.setH > 0: int32(S(w.setH)) else: bestSize(w)[1]

proc layExpandsVertically(lay: Layout): bool =
  ## true when the layout wants to grow vertically (holds an expanding
  ## control, a tab layout, or a nested layout that itself expands)
  if lay == nil: return false
  for k in lay.kids:
    if k.kind == ckControl:
      let w = gByHwnd.getOrDefault(int(k.hwnd))
      if w != nil and w.expand and w.kind in
          ["textarea", "listbox", "listview", "tree", "codeeditor",
           "markdownviewer", "webview"]:
        return true
    else:
      if k.lay.kind == "tab": return true
      if layExpandsVertically(k.lay): return true
  false

proc reflowLayout*(lay: Layout, x, y, cw, ch: int32) =
  ## lay out children of `lay` inside the given rect (client coords of panel)
  if lay == nil:
    return
  let pad = int32(SEPL_PADDING)
  case lay.kind
  of "vertical":
    var cy = y + pad
    let innerW = cw - 2 * pad
    # first measure fixed children
    var fixedTotal = 0
    var expandCount = 0
    for k in lay.kids:
      let h = (if k.kind == ckControl: effH(gByHwnd[int(k.hwnd)]) else: int32(S(80)))
      if k.kind == ckControl and gByHwnd[int(k.hwnd)].expand and
          k.hwnd != 0 and gByHwnd[int(k.hwnd)].kind in
          ["textarea", "listbox", "listview", "tree", "codeeditor",
           "markdownviewer", "webview"]:
        inc expandCount
      elif k.kind == ckLayout and k.lay.fixedH > 0:
        fixedTotal += int(k.lay.fixedH) + 2 * k.border
      elif k.kind == ckLayout and (k.lay.kind != "horizontal" or
                                   layExpandsVertically(k.lay)):
        inc expandCount
      else:
        fixedTotal += int(h) + 2 * k.border
    let avail = int(ch) - 2 * int(pad) - fixedTotal
    let expandH = if expandCount > 0: max(int32(S(20)),
                   int32(avail div max(1, expandCount))) else: 0'i32
    for k in lay.kids:
      cy += int32(k.border)
      if k.kind == ckControl:
        let w = gByHwnd[int(k.hwnd)]
        let h = if w.expand and w.kind in ["textarea", "listbox", "listview",
                    "tree", "codeeditor", "markdownviewer", "webview"]:
                  int32(expandH)
                else: effH(w)
        placeControl(w, int32(x) + int32(k.border), cy,
                     int32(innerW) - int32(2 * k.border), h)
        cy += h + int32(k.border)
      else:
        let kl = k.lay
        if kl.kind == "horizontal" and not (kl.fixedH == 0 and
                                            layExpandsVertically(kl)):
          var need = S(30)
          for kk in kl.kids:
            if kk.kind == ckControl:
              need = max(need, int(effH(gByHwnd[int(kk.hwnd)])))
            else:
              need = max(need, S(40))
          if kl.fixedH > 0:
            need = kl.fixedH
          let hh = int32(need)
          layoutPanelRect(kl, RECT(left: int32(x) + int32(k.border),
                                   top: cy, right: int32(x + innerW) - int32(k.border),
                                   bottom: cy + int32(hh)))
          cy += int32(hh)
        else:
          # expanding layout (vertical, tab, or a horizontal row holding
          # expanding content): take the remaining height
          let hh = if kl.fixedH > 0: int32(S(kl.fixedH))
                   else: max(expandH, int32(S(40)))
          layoutPanelRect(kl, RECT(left: int32(x) + int32(k.border), top: cy,
                                   right: int32(x + innerW) - int32(k.border),
                                   bottom: cy + hh))
          cy += hh
      cy += int32(k.border)
  of "horizontal":
    var cx = x + pad
    let innerH = ch - 2 * pad
    # measure widths
    var fixedTotal = 0
    var expandCount = 0
    for k in lay.kids:
      if k.kind == ckControl:
        let w = gByHwnd[int(k.hwnd)]
        if w.expand and w.kind == "textbox":
          inc expandCount
        else:
          fixedTotal += int(effW(w)) + 2 * k.border
      elif k.lay.kind == "tab":
        inc expandCount
      else:
        fixedTotal += (if k.lay.fixedW > 0: S(k.lay.fixedW) else: S(80)) + 2 * k.border
    let avail = int(cw) - 2 * int(pad) - fixedTotal
    let expandW = if expandCount > 0: max(int32(S(60)), avail) else: 0
    for k in lay.kids:
      cx += int32(k.border)
      if k.kind == ckControl:
        let w = gByHwnd[int(k.hwnd)]
        let ww = if w.expand and w.kind == "textbox": int32(expandW) else: effW(w)
        placeControl(w, cx, y + int32(k.border), ww,
                     int32(innerH) - int32(2 * k.border))
        cx += ww + int32(k.border)
      else:
        if k.lay.kind == "tab":
          layoutPanelRect(k.lay, RECT(left: cx, top: y + int32(k.border),
                                      right: cx + int32(expandW) - int32(k.border),
                                      bottom: y + int32(innerH)))
          cx += int32(expandW)
        else:
          let ww = if k.lay.fixedW > 0: int32(S(k.lay.fixedW)) else: int32(S(80))
          layoutPanelRect(k.lay, RECT(left: cx, top: y + int32(k.border),
                                      right: cx + ww, bottom: y + int32(innerH)))
          cx += ww
      cx += int32(k.border)
  of "tab":
    # size the tab pages to the control's display area
    let nb = gWidgets.getOrDefault(lay.name)
    if nb != nil and nb.pages.len > 0:
      var cr: RECT
      discard GetClientRect(lay.panel, addr cr)
      # display area: below the tab strip, small inset (works on Wine and Win32)
      var tr: RECT
      discard SendMessageW(lay.panel, TCM_GETITEMRECT, WPARAM(0),
                           LPARAM(cast[int](addr tr)))
      let tabH = if tr.bottom > 0: tr.bottom + int32(S(4)) else: int32(S(28))
      let dr = RECT(left: int32(4), top: int32(tabH),
                    right: cr.right - 4, bottom: cr.bottom - 4)
      let pw = dr.right - dr.left
      let ph = dr.bottom - dr.top
      for p in nb.pages:
        discard MoveWindow(p, dr.left, dr.top, pw, ph, 1)
        let pl = gPanelLayout.getOrDefault(int(p))
        if pl != nil:
          reflowLayout(pl, 0, 0, pw, ph)
  of "grid":
    # two columns: label col + control col (FlexGridSizer 0,2 growable col 1)
    var col1 = 0
    for i, k in lay.kids:
      if k.kind == ckControl and wkindIsLabel(gByHwnd[int(k.hwnd)].kind):
        col1 = max(col1, int(effW(gByHwnd[int(k.hwnd)])))
    if col1 == 0:
      col1 = S(100)
    col1 = min(col1, int(cw) div 2)
    let col2 = int(cw) - 2 * int(pad) - col1
    var cy = y + pad
    var i = 0
    while i < lay.kids.len:
      let kA = lay.kids[i]
      var rowH = 0
      if kA.kind == ckControl:
        rowH = int(effH(gByHwnd[int(kA.hwnd)]))
        placeControl(gByHwnd[int(kA.hwnd)], int32(x) + pad,
                     int32(cy), int32(col1), int32(rowH))
      else:
        rowH = S(30)
        layoutPanelRect(kA.lay, RECT(left: int32(x) + pad, top: int32(cy),
                                     right: int32(x) + pad + int32(col1),
                                     bottom: int32(cy + rowH)))
      if i + 1 < lay.kids.len:
        let kB = lay.kids[i + 1]
        if kB.kind == ckControl:
          let hB = int(effH(gByHwnd[int(kB.hwnd)]))
          placeControl(gByHwnd[int(kB.hwnd)], int32(x) + pad + int32(col1 + 4),
                       int32(cy), int32(col2), int32(hB))
          rowH = max(rowH, hB)
        else:
          layoutPanelRect(kB.lay, RECT(left: int32(x) + pad + int32(col1 + 4),
                                       top: int32(cy),
                                       right: int32(x) + pad + int32(col1 + 4 + col2),
                                       bottom: int32(cy + S(30))))
          rowH = max(rowH, 30)
        i += 1
      cy += int32(rowH + 4)
      i += 1
  else:
    discard

# ---------------------------------------------------------------- registration
proc registerWidget*(w: Widget) =
  gWidgets[w.name] = w
  gByHwnd[int(w.hwnd)] = w

proc findWidget*(name: string): Widget =
  if gWidgets.hasKey(name): gWidgets[name] else: nil

proc findWindowInfo*(name: string): WinInfo =
  if gWindows.hasKey(name): gWindows[name] else: nil

proc currentOrMainWin*(): WinInfo =
  if gCurrentWindow.len > 0 and gWindows.hasKey(gCurrentWindow):
    return gWindows[gCurrentWindow]
  if gWindows.hasKey("mainWindow"):
    return gWindows["mainWindow"]
  for v in gWindows.values:
    return v
  nil

proc gCurrentWindowName*(): string =
  if webgui.webGuiActive(): return webgui.webCurrentWindowName()
  gCurrentWindow

proc addHandler*(widget, event: string, body: NodeBody) =
  let key = handlerKey(widget.toLowerAscii(), event.toLowerAscii())
  when defined(SEPLDBG):
    echo "addHandler key=", key, " bodyLen=", body.len
  if not gHandlers.hasKey(key):
    gHandlers[key] = @[]
  gHandlers[key].add(body)
  if webgui.webGuiActive():
    webgui.webWire(widget, event)

# ---------------------------------------------------------------- screenshot hook
proc saveBmp(hwnd: HWND, path: string) =
  var cr: RECT
  discard GetClientRect(hwnd, addr cr)
  let w = cr.right
  let h = cr.bottom
  if w <= 0 or h <= 0:
    return
  let wdc = GetDC(hwnd)
  let mdc = CreateCompatibleDC(wdc)
  let bmp = CreateCompatibleBitmap(wdc, w, h)
  discard SelectObject(mdc, HGDIOBJ(bmp))
  discard BitBlt(mdc, 0, 0, w, h, wdc, 0, 0, SRCCOPY)
  var bmi: array[7, int32]
  bmi[0] = 40
  bmi[1] = w
  bmi[2] = h
  bmi[3] = int32(1) or (24 shl 16)
  let rowBytes = ((w * 3 + 3) div 4) * 4
  let dataSize = rowBytes * h
  let mem = alloc(int(dataSize))
  discard GetDIBits(mdc, bmp, 0, UINT(h), mem, addr bmi[0], DIB_RGB_COLORS)
  var f: File
  if f.open(path, fmWrite):
    var hdr: array[14, byte]
    hdr[0] = byte('B'); hdr[1] = byte('M')
    let fileSize = 14 + 40 + dataSize
    hdr[2] = byte(fileSize and 0xFF); hdr[3] = byte((fileSize shr 8) and 0xFF)
    hdr[4] = byte((fileSize shr 16) and 0xFF); hdr[5] = byte((fileSize shr 24) and 0xFF)
    hdr[10] = 54
    discard f.writeBytes(hdr, 0, 14)
    var ihdr: array[40, byte]
    ihdr[0] = 40
    ihdr[4] = byte(w and 0xFF); ihdr[5] = byte((w shr 8) and 0xFF)
    ihdr[8] = byte(h and 0xFF); ihdr[9] = byte((h shr 8) and 0xFF)
    ihdr[12] = 1; ihdr[14] = 24
    discard f.writeBytes(ihdr, 0, 40)
    var px = cast[ptr UncheckedArray[byte]](mem)
    var rowStart = 0
    for row in 0 ..< int(h):
      var lineData = newSeq[byte](rowBytes)
      for cx in 0 ..< int(w):
        let si = rowStart + cx * 3
        lineData[cx * 3] = px[si]
        lineData[cx * 3 + 1] = px[si + 1]
        lineData[cx * 3 + 2] = px[si + 2]
      discard f.writeBytes(lineData, 0, rowBytes)
      rowStart += int(rowBytes)
    f.close()
  dealloc(mem)
  discard DeleteObject(HGDIOBJ(bmp))
  discard DeleteDC(mdc)
  discard ReleaseDC(hwnd, wdc)

var gShotPath = ""
var gShotArmed = false

proc shotTimer(win: WinInfo) =
  if gShotArmed and gShotPath.len > 0:
    gShotArmed = false
    saveBmp(win.hwnd, gShotPath)
    PostQuitMessage(0)

proc dumpRects(win: WinInfo) =
  ## test hook: SEPL_DUMP_RECTS=<path> writes every widget's screen rect
  let path = getEnv("SEPL_DUMP_RECTS")
  if path.len == 0: return
  var f: File
  if not f.open(path, fmWrite): return
  for w in gWidgets.values:
    if w.hwnd == 0: continue
    var r: RECT
    discard GetWindowRect2(w.hwnd, addr r)
    var vis = IsWindowVisible(w.hwnd) != 0
    if w.kind == "notebook":
      for i in 0 ..< w.pages.len:
        var tr: RECT
        discard SendMessageW(w.hwnd, TCM_GETITEMRECT, WPARAM(i),
                             LPARAM(cast[int](addr tr)))
        var wr: RECT
        discard GetWindowRect2(w.hwnd, addr wr)
        f.writeLine(w.name & "#tab" & $i & " " &
                    $(int(wr.left) + int(tr.left)) & " " &
                    $(int(wr.top) + int(tr.top)) & " " &
                    $(int(tr.right) - int(tr.left)) & " " &
                    $(int(tr.bottom) - int(tr.top)) &
                    " vis=" & $(IsWindowVisible(w.pages[i]) != 0))
    f.writeLine(w.name & " " & $(int(r.left)) & " " & $(int(r.top)) & " " &
                $(int(r.right) - int(r.left)) & " " &
                $(int(r.bottom) - int(r.top)) & " vis=" & $vis)
  f.close()

proc armScreenshot*(win: WinInfo) =
  ## SEPL_SHOT=<path> [SEPL_SHOT_MS=n] [SEPL_SHOT_RESIZE=w,h] then quit
  let shot = getEnv("SEPL_SHOT")
  if shot.len == 0:
    return
  gShotPath = shot
  var ms: UINT = 1200
  if getEnv("SEPL_SHOT_MS").len > 0:
    try: ms = UINT(parseInt(getEnv("SEPL_SHOT_MS")))
    except CatchableError: discard
  let rz = getEnv("SEPL_SHOT_RESIZE")
  if rz.len > 0:
    let parts = rz.split(",")
    if parts.len == 2:
      try:
        let rw = parseInt(parts[0]); let rh = parseInt(parts[1])
        discard SetWindowPos(win.hwnd, HWND(0), 0, 0, int32(rw), int32(rh),
                             SWP_NOMOVE or SWP_NOZORDER)
      except CatchableError: discard
  discard SetTimer(win.hwnd, 7777, ms, nil)
  gShotArmed = true

# ---------------------------------------------------------------- reflow window
proc statusbarHeight(win: WinInfo): int32 =
  if win.statusBar == 0: return 0
  var r: RECT
  discard GetWindowRect(win.statusBar, addr r)
  return int32(r.bottom - r.top)

proc toolbarHeight(win: WinInfo): int32 =
  if win.toolbar == 0: return 0
  let sz = SendMessageW(win.toolbar, TB_GETBUTTONSIZE, 0, 0)
  return int32(HIWORD(sz))

proc reflowWindow*(win: WinInfo) =
  if win == nil or win.panel == 0: return
  var cr: RECT
  discard GetClientRect(win.hwnd, addr cr)
  if win.statusBar != 0:
    # keep the statusbar pinned to the bottom of the client (Wine does not
    # reposition it when the menu bar shrinks the client area)
    let sbH = statusbarHeight(win)
    discard MoveWindow(win.statusBar, 0, cr.bottom - sbH, cr.right, sbH, 1)
  let topOff = toolbarHeight(win)
  let botOff = statusbarHeight(win)
  if win.toolbar != 0 and topOff > 0:
    # the toolbar is created 0-width; stretch it across the client
    discard MoveWindow(win.toolbar, 0, 0, cr.right, topOff, 1)
    discard SendMessageW(win.toolbar, TB_AUTOSIZE, 0, 0)
  discard MoveWindow(win.panel, 0, int32(topOff), cr.right,
                     cr.bottom - topOff - botOff, 1)
  if win.statusBar != 0 and win.sbFields > 1:
    var parts: array[8, int32]
    let fw = int32(cr.right div win.sbFields)
    for i in 0 ..< win.sbFields - 1:
      parts[i] = fw * int32(i + 1)
    parts[win.sbFields - 1] = cr.right
    discard SendMessageW(win.statusBar, SB_SETPARTS, WPARAM(win.sbFields),
                         LPARAM(cast[int](addr parts[0])))
  var pr: RECT
  discard GetClientRect(win.panel, addr pr)
  if win.root != nil:
    if win.root.panel != win.panel:
      layoutPanelRect(win.root, pr)
    else:
      reflowLayout(win.root, 0, 0, pr.right, pr.bottom)

proc reflowAll*() =
  for v in gWindows.values:
    reflowWindow(v)

# ---------------------------------------------------------------- window class
var gOrigEditProc: LPARAM = 0

proc editSubProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.} =
  if msg == WM_KEYDOWN and int(wp) == 0x0D:
    let w = gByHwnd.getOrDefault(int(h))
    if w != nil:
      fireHandlers(handlerKey(w.name, "entered"))
  elif msg == WM_KEYDOWN:
    let w = gByHwnd.getOrDefault(int(h))
    if w != nil:
      fireHandlers(handlerKey(w.name, "keypressed"))
  return CallWindowProcW(gOrigEditProc, h, msg, wp, lp)

proc subclassEdit(h: HWND) =
  if gOrigEditProc == 0:
    gOrigEditProc = GetWindowLongPtrW(h, GWLP_WNDPROC)
  discard SetWindowLongPtrW(h, GWLP_WNDPROC, cast[LPARAM](editSubProc))

proc notifyChanged(name: string) =
  fireHandlers(handlerKey(name, "changed"))

proc sliderNotifyChanged(name: string) =
  ## only report real value changes (Wine fires an init-sync notification)
  let w = findWidget(name)
  if w == nil: return
  let pos = int(SendMessageW(w.hwnd, TBM_GETPOS, 0, 0))
  if pos == w.lastNotified: return
  w.lastNotified = pos
  notifyChanged(name)

proc dispatchCommand*(id: int): bool
proc dispatchMenuCommand*(id: int): bool
proc selectTabPage*(w: Widget, idx: int)
proc setImage*(name, path: string): bool
proc refreshFontsForDpi*()

proc selectTabPage*(w: Widget, idx: int) =
  when defined(SEPLDBG):
    echo "selectTabPage nb=", w.name, " idx=", idx, " pages=", w.pages.len
  if w.pages.len > 0:
    for i, p in w.pages:
      discard ShowWindow(p, if i == idx: SW_SHOW else: SW_HIDE)

proc frameProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.} =
  let win = gWinByHwnd.getOrDefault(int(h))
  case msg
  of WM_TIMER:
    if int(wp) == 7777:
      if win != nil: shotTimer(win)
      return 0
    fireTimer(wp)
    return 0
  of WM_DPICHANGED:
    let newDpi = int32(LOWORD(wp))
    if newDpi > 0 and newDpi != gDpi:
      gDpi = newDpi
      gScale = gDpi.float / 96.0
      SEPL_PADDING = S(4)
      refreshFontsForDpi()
      reflowAll()
      let pr = cast[ptr RECT](lp)
      if pr != nil:
        discard SetWindowPos(h, HWND(0), pr.left, pr.top,
                             pr.right - pr.left, pr.bottom - pr.top,
                             SWP_NOZORDER or SWP_NOACTIVATE)
        reflowAll()
    return 0
  of WM_SIZE:
    if win != nil:
      reflowWindow(win)
      fireHandlers(handlerKey(win.name, "resized"))
    return 0
  of WM_CLOSE:
    if win != nil:
      gCancelCloseFlag = false
      fireHandlers(handlerKey(win.name, "closed"))
      if gCancelCloseFlag:
        return 0
      discard DestroyWindow(h)
      return 0
  of WM_DESTROY:
    if win != nil and int(h) == int(gEvLoopHWND):
      PostQuitMessage(0)
    return 0
  of WM_COMMAND:
    let id = int(LOWORD(wp))
    let code = int(HIWORD(wp))
    when defined(SEPLDBG):
      echo "WM_COMMAND id=", id, " code=", code, " known=", gIdToName.hasKey(id)
    if dispatchCommand(id):
      return 0
    if gIdToName.hasKey(id):
      let name = gIdToName[id]
      let w = gWidgets.getOrDefault(name)
      if w != nil:
        if code == BN_CLICKED:
          if w.kind == "checkbox" or w.kind == "tristate":
            notifyChanged(name)
          elif w.kind == "colorpicker":
            colorPickerClick(w)
            return 0
          fireHandlers(handlerKey(name, "clicked"))
        elif code == EN_CHANGE:
          fireHandlers(handlerKey(name, "textchanged"))
        elif code == CBN_SELCHANGE or code == LBN_SELCHANGE:
          notifyChanged(name)
        elif code == EN_SETFOCUS:
          fireHandlers(handlerKey(name, "focused"))
    return 0
  of WM_NOTIFY:
    let nm = cast[ptr NMHDR](lp)
    let nmCode = int32(nm.code)
    when defined(SEPLDBG):
      echo "WM_NOTIFY from=", int(nm.hwndFrom), " id=", int(nm.idFrom),
           " code=", nmCode
    if gIdToName.hasKey(int(nm.idFrom)):
      let name = gIdToName[int(nm.idFrom)]
      let w = gWidgets.getOrDefault(name)
      if w != nil:
        case w.kind
        of "slider":
          if nmCode in [TB_THUMBTRACK, TB_ENDTRACK, TB_LINEUP, TB_LINEDOWN]:
            sliderNotifyChanged(name)
        of "spinner":
          if nmCode == UDN_DELTAPOS:
            notifyChanged(name)
        of "notebook":
          if nmCode == TCN_SELCHANGE:
            when defined(SEPLDBG):
              echo "TCN_SELCHANGE nb=", name, " pages=", w.pages.len
            discard SendMessageW(w.hwnd, TCM_SETCURSEL,
                                 WPARAM(SendMessageW(w.hwnd, TCM_GETCURSEL, 0, 0)), 0)
            selectTabPage(w, int(SendMessageW(w.hwnd, TCM_GETCURSEL, 0, 0)))
            notifyChanged(name)
        of "tree":
          if nmCode == TVN_SELCHANGEDW:
            notifyChanged(name)
          elif nmCode == TVN_ITEMEXPANDEDW:
            let act = cast[ptr UINT](cast[int](lp) + sizeof(NMHDR))[]
            if int(act) == TVN_EXPANDED:
              fireHandlers(handlerKey(name, "expanded"))
            elif int(act) == TVN_COLLAPSED:
              fireHandlers(handlerKey(name, "collapsed"))
        of "listview":
          if nmCode == LVN_ITEMCHANGED:
            notifyChanged(name)
    return 0
  of WM_HSCROLL:
    if lp != 0:
      let wh = HWND(lp)
      if gByHwnd.hasKey(int(wh)):
        let hw = gByHwnd[int(wh)]
        when defined(SEPLDBG):
          echo "WM_HSCROLL from ", hw.name, " code=", int(LOWORD(wp))
        if hw.kind == "slider":
          sliderNotifyChanged(hw.name)
        else:
          notifyChanged(hw.name)
    return 0
  of WM_CTLCOLORSTATIC, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORBTN:
    let cw = gByHwnd.getOrDefault(int(HWND(lp)))
    if cw != nil and (cw.fg != -1 or cw.bg != -1):
      let dc = HDC(wp)
      if cw.fg != -1:
        discard SetTextColor(dc, cw.fg)
      if cw.bg != -1:
        discard SetBkColor(dc, cw.bg)
        return LRESULT(int(getBrush(cw.bg)))
      discard SetBkMode(dc, TRANSPARENT)
      return LRESULT(int(getBrush(BG_DEFAULT)))
    return DefWindowProcW(h, msg, wp, lp)
  of WM_DRAWITEM:
    let dis = cast[ptr DRAWITEMSTRUCT](lp)
    when defined(SEPLDBG):
      echo "DRAWITEM ctlType=", int(dis.ctlType), " hwndItem=", int(dis.hwndItem),
           " known=", gByHwnd.hasKey(int(dis.hwndItem))
    if gByHwnd.hasKey(int(dis.hwndItem)):
      let w = gByHwnd[int(dis.hwndItem)]
      if w.kind == "button" and w.bg != -1:
        discard FillRect(dis.hdc, addr dis.rcItem, getBrush(w.bg))
        let t = hwndText(w.hwnd)
        discard SetBkMode(dis.hdc, TRANSPARENT)
        discard SetTextColor(dis.hdc, if w.fg != -1: w.fg else: rgb(0, 0, 0))
        var old: HGDIOBJ
        if w.font != 0: old = SelectObject(dis.hdc, HGDIOBJ(w.font))
        discard DrawTextW(dis.hdc, newWideCString(t),
                          int32(t.toRunes().len),
                          addr dis.rcItem,
                          UINT(DT_CENTER or DT_VCENTER or DT_SINGLELINE))
        if w.font != 0: discard SelectObject(dis.hdc, old)
        return 1
    return DefWindowProcW(h, msg, wp, lp)
  else:
    return DefWindowProcW(h, msg, wp, lp)

proc panelProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.} =
  case msg
  of WM_SIZE:
    let lay = gPanelLayout.getOrDefault(int(h))
    if lay != nil:
      var cr: RECT
      discard GetClientRect(h, addr cr)
      reflowLayout(lay, 0, 0, cr.right - cr.left, cr.bottom - cr.top)
    return 0
  of WM_PAINT:
    paintPanel(h)
    return 0
  of WM_COMMAND, WM_NOTIFY, WM_HSCROLL, WM_CTLCOLORSTATIC, WM_CTLCOLOREDIT,
     WM_CTLCOLORLISTBOX, WM_CTLCOLORBTN, WM_DRAWITEM:
    return frameProc(h, msg, wp, lp)
  else:
    return DefWindowProcW(h, msg, wp, lp)

proc ensureClasses() =
  if gClassesDone: return
  ensureDpi()
  var icc = ICCSEX(dwSize: DWORD(sizeof(ICCSEX)),
                                 dwICC: DWORD(ICC_STANDARD_CLASSES or
                                              ICC_BAR_CLASSES or
                                              ICC_UPDOWN_CLASS or
                                              ICC_TAB_CLASSES or
                                              ICC_LISTVIEW_CLASSES or
                                              ICC_TREEVIEW_CLASSES or
                                              ICC_DATE_CLASSES))
  discard InitCommonControlsEx(addr icc)
  var wc: WNDCLASSW
  wc.hInstance = GetModuleHandleW(nil)
  wc.hCursor = LoadCursorW(HINSTANCE(0), 100)
  wc.lpfnWndProc = frameProc
  wc.lpszClassName = newWideCString("SEPLFRAME")
  let a1 = RegisterClassW(wc)
  wc.lpfnWndProc = panelProc
  wc.hbrBackground = HBRUSH(0)
  wc.lpszClassName = newWideCString("SEPLPANEL")
  let a2 = RegisterClassW(wc)
  when defined(SEPLDBG):
    echo "register atoms: ", a1, " ", a2
  else:
    discard a1
    discard a2
  gClassesDone = true

# ---------------------------------------------------------------- window creation
proc createWindow*(name: string) =
  if webgui.webGuiActive():
    webgui.createWindow(name)
    return
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  let h = CreateWindowExW(DWORD(0), newWideCString("SEPLFRAME"),
                          newWideCString("SEPL"),
                          DWORD(WS_OVERLAPPEDWINDOW), 60, 40,
                          int32(S(800)), int32(S(600)),
                          HWND(0), HMENU(0), inst, nil)
  when defined(SEPLDBG):
    echo "frame hwnd=", int(h), " gle=", int(GetLastError())
  let win = WinInfo(hwnd: h, name: name)
  let panel = CreateWindowExW(0, newWideCString("SEPLPANEL"), newWideCString(""),
                              DWORD(WS_CHILD or WS_VISIBLE or WS_CLIPCHILDREN or
                                    WS_EX_CONTROLPARENT),
                              0, 0, int32(S(780)), int32(S(550)), h, HMENU(0), inst, nil)
  win.panel = panel
  gWindows[name] = win
  gWinByHwnd[int(h)] = win
  gByHwnd[int(panel)] = Widget(hwnd: panel, kind: "panel", name: name & ".__panel__",
                               fg: -1, bg: BG_DEFAULT)
  gCurrentWindow = name
  # content panel gets a default vertical layout model (its own kids list)
  let root = Layout(kind: "vertical", panel: panel, name: name & ".__root__")
  gPanelLayout[int(panel)] = root
  win.root = root

proc showWindowSafe*(name: string): bool =
  if webgui.webGuiActive(): return webgui.showWindowSafe(name)
  let win = findWindowInfo(name)
  if win == nil: return false
  discard ShowWindow(win.hwnd, SW_SHOW)
  discard UpdateWindow(win.hwnd)
  reflowWindow(win)
  true

proc setWindowProp*(name, prop: string, s: string, a, b: int): bool =
  if webgui.webGuiActive(): return webgui.setWindowProp(name, prop, s, a, b)
  let win = findWindowInfo(name)
  if win == nil: return false
  case prop
  of "title":
    setHwndText(win.hwnd, s)
  of "size":
    # a, b are the desired CLIENT size in 96-dpi pixels (SetClientSize
    # semantics), scaled to the current DPI
    var r: RECT = RECT(left: 0, top: 0, right: int32(S(a)), bottom: int32(S(b)))
    var wr: RECT = r
    discard AdjustWindowRectEx(addr wr,
                               DWORD(GetWindowLongPtrW(win.hwnd, GWL_STYLE)),
                               0, 0)
    let ow = wr.right - wr.left
    let oh = wr.bottom - wr.top
    discard SetWindowPos(win.hwnd, HWND(0), 0, 0, int32(ow), int32(oh),
                         SWP_NOMOVE or SWP_NOZORDER)
    reflowWindow(win)
  of "position":
    discard SetWindowPos(win.hwnd, HWND(0), int32(S(a)), int32(S(b)), 0, 0,
                         SWP_NOSIZE or SWP_NOZORDER)
  of "background":
    let w = gByHwnd[int(win.panel)]
    w.bg = parseHexColor(s)
    discard InvalidateRect(win.panel, nil, 1)
  else:
    return false
  true

proc setLayoutProp*(name, prop: string, num: int): bool =
  if webgui.webGuiActive(): return webgui.setLayoutProp(name, prop, num)
  if not gLayouts.hasKey(name): return false
  let lay = gLayouts[name]
  if lay.kind == "tab": return false
  case prop
  of "width":
    lay.fixedW = num
  of "height":
    lay.fixedH = num
  else:
    return false
  reflowAll()
  true

proc centerWindow*(name: string) =
  if webgui.webGuiActive():
    webgui.centerWindow(name)
    return
  let win = findWindowInfo(name)
  if win == nil: return
  var r: RECT
  discard GetWindowRect2(win.hwnd, addr r)
  let ww = r.right - r.left
  let wh = r.bottom - r.top
  let sw = GetSystemMetrics(SM_CXSCREEN)
  let sh = GetSystemMetrics(SM_CYSCREEN)
  discard SetWindowPos(win.hwnd, HWND(0), int32((sw - ww) div 2),
                       int32((sh - wh) div 2), 0, 0,
                       SWP_NOSIZE or SWP_NOZORDER)

proc autofitWindow*(name: string) =
  if webgui.webGuiActive():
    webgui.autofitWindow(name)
    return
  ## resize the window to fit its content (approximate min layout size)
  let win = findWindowInfo(name)
  if win == nil or win.root == nil: return
  proc minSize(lay: Layout): (int, int) =
    case lay.kind
    of "vertical":
      var wmax, hsum = 0
      for k in lay.kids:
        if k.kind == ckControl:
          let w = gByHwnd[int(k.hwnd)]
          wmax = max(wmax, int(effW(w)))
          hsum += int(effH(w)) + 2 * k.border
        else:
          let (mw, mh) = minSize(k.lay)
          wmax = max(wmax, mw)
          hsum += mh + 2 * k.border
      (wmax + 2 * SEPL_PADDING, hsum + 2 * SEPL_PADDING)
    of "horizontal":
      var hmax, wsum = 0
      for k in lay.kids:
        if k.kind == ckControl:
          let w = gByHwnd[int(k.hwnd)]
          hmax = max(hmax, int(effH(w)))
          wsum += int(effW(w)) + 2 * k.border
        else:
          let (mw, mh) = minSize(k.lay)
          hmax = max(hmax, mh)
          wsum += mw + 2 * k.border
      (wsum + 2 * SEPL_PADDING, hmax + 2 * SEPL_PADDING)
    of "grid":
      var wmax, hsum = 0
      var i = 0
      while i < lay.kids.len:
        var rowH = 0
        if lay.kids[i].kind == ckControl:
          let w = gByHwnd[int(lay.kids[i].hwnd)]
          wmax = max(wmax, int(effW(w)))
          rowH = int(effH(w))
        if i + 1 < lay.kids.len:
          if lay.kids[i + 1].kind == ckControl:
            let w2 = gByHwnd[int(lay.kids[i + 1].hwnd)]
            rowH = max(rowH, int(effH(w2)))
          i += 1
        hsum += rowH + 4
        i += 1
      (wmax * 2 + 2 * SEPL_PADDING + 4, hsum + 2 * SEPL_PADDING)
    else:
      (400, 300)
  let (mw, mh) = minSize(win.root)
  var r: RECT
  r.left = 0; r.top = 0; r.right = int32(max(mw, 160)); r.bottom = int32(max(mh, 80))
  discard AdjustWindowRectEx(addr r, DWORD(WS_OVERLAPPEDWINDOW), 0, 0)
  discard SetWindowPos(win.hwnd, HWND(0), 0, 0, r.right - r.left,
                       r.bottom - r.top, SWP_NOMOVE or SWP_NOZORDER)
  reflowWindow(win)

proc closeWindow*(name: string): bool =
  if webgui.webGuiActive(): return webgui.webCloseWindow(name)
  let win = findWindowInfo(name)
  if win == nil: return false
  discard PostMessageW(win.hwnd, WM_CLOSE, 0, 0)
  true

proc setWindowLayoutRoot*(winName, layoutName: string): bool =
  if webgui.webGuiActive(): return webgui.setWindowLayoutRoot(winName, layoutName)
  let win = findWindowInfo(winName)
  if win == nil or not gLayouts.hasKey(layoutName): return false
  win.root = gLayouts[layoutName]
  win.rootSet = true
  reflowWindow(win)
  true

# ---------------------------------------------------------------- layout creation
proc findTargetLayout*(target: string): Layout =
  ## the layout a new child should join: explicit name, or the window root
  if gLayouts.hasKey(target):
    return gLayouts[target]
  if gWindows.hasKey(target):
    return gWindows[target].root
  nil

proc createLayout*(kind, name, parent: string): bool =
  if webgui.webGuiActive(): return webgui.createLayout(kind, name, parent)
  ## kind: vertical/horizontal/grid/scrollable/tab ; parent: layout or window
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  if kind == "tab":
    var targetPanel = HWND(0)
    if gLayouts.hasKey(parent):
      targetPanel = gLayouts[parent].panel
    elif gWindows.hasKey(parent):
      targetPanel = gWindows[parent].panel
    else:
      return false
    let tabId = nextId()
    let tc = CreateWindowExW(0, newWideCString(WC_TABCONTROL), newWideCString(""),
                             DWORD(WS_CHILD or WS_VISIBLE or WS_CLIPSIBLINGS),
                             0, 0, 100, 100, targetPanel, HMENU(tabId),
                             inst, nil)
    gIdToName[tabId] = name
    let lay = Layout(kind: "tab", panel: tc, tabCtrl: tc, name: name)
    gLayouts[name] = lay
    gPanelLayout[int(tc)] = lay
    let w = Widget(hwnd: tc, kind: "notebook", name: name, fg: -1, bg: -1)
    registerWidget(w)
    # join the parent layout: tabs always expand (matches wx proportion 1)
    if gLayouts.hasKey(parent):
      var ch = Child(kind: ckLayout, lay: lay)
      ch.prop = 1
      ch.border = SEPL_PADDING
      gLayouts[parent].kids.add(ch)
    reflowAll()
    return true
  # plain container panel
  var parentPanel = HWND(0)
  var parentLay: Layout = nil
  if gLayouts.hasKey(parent):
    parentLay = gLayouts[parent]
    parentPanel = parentLay.panel
  elif gWindows.hasKey(parent):
    parentPanel = gWindows[parent].panel
  else:
    return false
  let panel = CreateWindowExW(0, newWideCString("SEPLPANEL"), newWideCString(""),
                              DWORD(WS_CHILD or WS_VISIBLE or WS_CLIPCHILDREN or
                                    WS_EX_CONTROLPARENT),
                              0, 0, 100, 60, parentPanel, HMENU(0), inst, nil)
  let lay = Layout(kind: kind, panel: panel, name: name, parent: parentLay)
  gLayouts[name] = lay
  gPanelLayout[int(panel)] = lay
  # content background
  let winfo = gByHwnd.getOrDefault(int(panel))
  if winfo != nil: winfo.bg = BG_DEFAULT
  # join the parent layout's kids: vertical parents expand, horizontal fixed
  if parentLay != nil:
    var ch = Child(kind: ckLayout, lay: lay)
    ch.prop = if parentLay.kind == "horizontal": 0 else: 1
    ch.border = SEPL_PADDING
    parentLay.kids.add(ch)
  # if created directly in a window, join the window's root layout so
  # sibling layouts stack; the root is only replaced when there is none
  if parentLay == nil and gWindows.hasKey(parent):
    let win = gWindows[parent]
    if win.root == nil:
      win.root = lay
    elif lay != win.root:
      var ch = Child(kind: ckLayout, lay: lay)
      ch.prop = if win.root.kind == "horizontal": 0 else: 1
      ch.border = SEPL_PADDING
      win.root.kids.add(ch)
  reflowAll()
  true


# ---------------------------------------------------------------- control creation
proc addTabControlChild(lay: Layout, w: Widget, expand: bool) =
  var ch = Child(kind: ckControl, hwnd: w.hwnd, ctlKind: w.kind,
                     name: w.name)
  ch.prop = if expand: 1 else: 0
  ch.border = SEPL_PADDING
  lay.kids.add(ch)

proc targetParentPanel*(target: string): HWND =
  when defined(SEPLDBG):
    echo "targetParentPanel target=", target, " winHas=", gWindows.hasKey(target),
         " layHas=", gLayouts.hasKey(target), " nWindows=", gWindows.len
  ## the parent hwnd for a new control: layout panel / window panel / tab page
  if gLayouts.hasKey(target):
    return gLayouts[target].panel
  if gWindows.hasKey(target):
    return gWindows[target].panel
  if gWidgets.hasKey(target):
    let tw = gWidgets[target]
    if tw.kind == "notebook":
      # default: current page panel or the tab control itself
      if tw.pages.len > 0:
        return tw.pages[int(SendMessageW(tw.hwnd, TCM_GETCURSEL, 0, 0))]
      return tw.hwnd
    return tw.hwnd
  HWND(0)

proc joinTarget*(target: string, w: Widget, expand: bool): bool =
  ## register the control in the target layout's kids
  var lay: Layout = nil
  if gLayouts.hasKey(target):
    lay = gLayouts[target]
  elif gWindows.hasKey(target):
    lay = gWindows[target].root
  elif gWidgets.hasKey(target) and gWidgets[target].kind == "notebook":
    return true  # controls added to a tab page are parented to the page panel
  else:
    return false
  addTabControlChild(lay, w, expand)
  true

proc createControl*(kind, name, target, caption: string, fields: int): bool =
  if webgui.webGuiActive(): return webgui.createControl(kind, name, target, caption, fields)
  ## kind: button/label/textbox/textarea/checkbox/dropdown/listbox/slider/
  ##       spinner/progressbar/listview/tree/codeeditor/markdownviewer/
  ##       webview/image/separator/heading
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  let parent = targetParentPanel(target)
  when defined(SEPLDBG):
    echo "createControl kind=", kind, " name=", name, " target=", target,
         " caption=", caption, " parent=", int(parent)
  if parent == 0: return false
  var h = HWND(0)
  var w: Widget = nil
  var id = nextId()
  let cap = if caption.len > 0: caption else: name
  template stdStyle: untyped = DWORD(WS_CHILD or WS_VISIBLE or WS_CLIPSIBLINGS)
  case kind
  of "button":
    h = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString(cap),
                        stdStyle or DWORD(BS_PUSHBUTTON or WS_TABSTOP),
                        0, 0, 80, 26, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "button", name: name, fg: -1, bg: -1)
  of "label":
    h = CreateWindowExW(0, newWideCString("STATIC"), newWideCString(""),
                        stdStyle or DWORD(SS_LEFT), 0, 0, 80, 20,
                        parent, HMENU(0), inst, nil)
    w = Widget(hwnd: h, kind: "label", name: name, fg: -1, bg: -1)
    setHwndText(h, caption)
  of "heading":
    h = CreateWindowExW(0, newWideCString("STATIC"), newWideCString(""),
                        stdStyle or DWORD(SS_LEFT), 0, 0, 120, 24,
                        parent, HMENU(0), inst, nil)
    w = Widget(hwnd: h, kind: "heading", name: name, fg: -1, bg: -1)
    setHwndText(h, caption)
    w.fontName = "Segoe UI"
    w.fontSize = 11
    w.fontBold = true
    w.font = makeFont("Segoe UI", 11, true, false)
    discard SendMessageW(h, WM_SETFONT, WPARAM(int(w.font)), 1)
  of "textbox":
    h = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("EDIT"),
                        newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or ES_LEFT or
                                          ES_AUTOHSCROLL),
                        0, 0, 120, 24, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "textbox", name: name, fg: -1, bg: -1)
    w.expand = true
    setHwndText(h, caption)
    subclassEdit(h)
  of "textarea", "codeeditor", "markdownviewer", "webview":
    h = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("EDIT"),
                        newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or WS_VSCROLL or
                                          ES_LEFT or ES_MULTILINE or
                                          ES_AUTOVSCROLL or ES_WANTRETURN or
                                          ES_NOHIDESEL),
                        0, 0, 200, 120, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: kind, name: name, fg: -1, bg: -1)
    w.expand = true
    setHwndText(h, caption)
    w.font = makeFont("Consolas", 10, false, false)
    discard SendMessageW(h, WM_SETFONT, WPARAM(int(w.font)), 1)
    if kind in ["markdownviewer", "webview"]:
      discard SendMessageW(h, EM_SETREADONLY, 1, 0)
    subclassEdit(h)
  of "checkbox":
    h = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString(cap),
                        stdStyle or DWORD(BS_AUTOCHECKBOX or WS_TABSTOP),
                        0, 0, 120, 22, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "checkbox", name: name, fg: -1, bg: -1)
  of "dropdown":
    h = CreateWindowExW(0, newWideCString("COMBOBOX"), newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or CBS_DROPDOWNLIST or
                                          CBS_HASSTRINGS),
                        0, 0, 160, 240, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "dropdown", name: name, fg: -1, bg: -1)
  of "listbox":
    h = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("LISTBOX"),
                        newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or WS_VSCROLL or
                                          LBS_NOTIFY or LBS_SORT),
                        0, 0, 220, 110, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "listbox", name: name, fg: -1, bg: -1)
    w.expand = true
  of "slider":
    h = CreateWindowExW(0, newWideCString(WC_TRACKBAR), newWideCString(""),
                        stdStyle or DWORD(TBS_HORZ), 0, 0, 120, 34,
                        parent, HMENU(id), inst, nil)
    discard SendMessageW(h, TBM_SETRANGE, 1, LPARAM(0) or LPARAM(100 shl 16))
    w = Widget(hwnd: h, kind: "slider", name: name, fg: -1, bg: -1,
               lastNotified: 0)
  of "spinner":
    let edit = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("EDIT"),
                               newWideCString("0"),
                               stdStyle or DWORD(WS_TABSTOP or ES_LEFT or
                                                 ES_AUTOHSCROLL or ES_NUMBER),
                               0, 0, 60, 24, parent, HMENU(id), inst, nil)
    let ud = CreateWindowExW(0, newWideCString(WC_UPDOWN), newWideCString(""),
                             stdStyle or DWORD(UDS_SETBUDDYINT or
                                               UDS_ALIGNRIGHT or
                                               UDS_ARROWKEYS),
                             0, 0, 20, 24, parent, HMENU(nextId()), inst, nil)
    discard SendMessageW(ud, UDM_SETRANGE32, 0, LPARAM(10))
    discard SendMessageW(ud, UDM_SETPOS32, 0, 0)
    discard SendMessageW(ud, UDM_SETBUDDY, WPARAM(int(edit)), 0)
    w = Widget(hwnd: edit, kind: "spinner", name: name, fg: -1, bg: -1)
    w.updown = ud
    gByHwnd[int(ud)] = w
    h = edit
    subclassEdit(edit)
  of "progressbar":
    h = CreateWindowExW(0, newWideCString(WC_PROGRESS), newWideCString(""),
                        stdStyle or DWORD(PBS_SMOOTH), 0, 0, 120, 22,
                        parent, HMENU(0), inst, nil)
    discard SendMessageW(h, PBM_SETRANGE32, 0, 100)
    w = Widget(hwnd: h, kind: "progressbar", name: name, fg: -1, bg: -1)
  of "listview":
    h = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString(WC_LISTVIEW),
                        newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or LVS_REPORT or
                                          LVS_SHOWSELALWAYS),
                        0, 0, 240, 130, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "listview", name: name, fg: -1, bg: -1)
    w.expand = true
  of "tree":
    h = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString(WC_TREEVIEW),
                        newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or TVS_HASLINES or
                                          TVS_LINESATROOT or TVS_HASBUTTONS or
                                          TVS_SHOWSELALWAYS),
                        0, 0, 200, 130, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "tree", name: name, fg: -1, bg: -1)
    w.expand = true
  of "image":
    h = CreateWindowExW(0, newWideCString("STATIC"), newWideCString(""),
                        stdStyle or DWORD(SS_BITMAP), 0, 0, 100, 80,
                        parent, HMENU(0), inst, nil)
    w = Widget(hwnd: h, kind: "image", name: name, fg: -1, bg: -1)
  of "separator":
    h = CreateWindowExW(0, newWideCString("STATIC"), newWideCString(""),
                        stdStyle or DWORD(SS_ETCHEDHORZ), 0, 0, 120, 2,
                        parent, HMENU(0), inst, nil)
    w = Widget(hwnd: h, kind: "separator", name: name, fg: -1, bg: -1)
    w.expand = true
  of "radio button":
    h = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString(cap),
                        stdStyle or DWORD(BS_AUTORADIOBUTTON or WS_TABSTOP),
                        0, 0, 120, 22, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "radiobutton", name: name, fg: -1, bg: -1)
  of "three state checkbox":
    h = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString(cap),
                        stdStyle or DWORD(BS_AUTO3STATE or WS_TABSTOP),
                        0, 0, 120, 22, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "tristate", name: name, fg: -1, bg: -1)
  of "date picker", "time picker":
    ensureClasses()
    var style: DWORD = DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP)
    if kind == "time picker": style = style or DWORD(DTS_TIMEFORMAT)
    h = CreateWindowExW(0, newWideCString(DATETIMEPICK_CLASSW),
                        newWideCString(""), style,
                        0, 0, 120, 24, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: if kind == "time picker": "timepicker"
                              else: "datepicker", name: name, fg: -1, bg: -1)
  of "font picker":
    h = CreateWindowExW(0, newWideCString("COMBOBOX"), newWideCString(""),
                        stdStyle or DWORD(WS_TABSTOP or CBS_DROPDOWNLIST or
                                          CBS_HASSTRINGS),
                        0, 0, 160, 240, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "fontpicker", name: name, fg: -1, bg: -1)
    for fam in ["Arial", "Consolas", "Courier New", "Georgia", "Segoe UI",
                "Tahoma", "Times New Roman", "Verdana"]:
      discard SendMessageW(h, CB_ADDSTRING, 0, LPARAM(cast[int](wcPtr(fam))))
  of "color picker":
    h = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString("Colour"),
                        stdStyle or DWORD(WS_TABSTOP),
                        0, 0, 100, 26, parent, HMENU(id), inst, nil)
    w = Widget(hwnd: h, kind: "colorpicker", name: name, fg: -1, bg: -1)
  else:
    return false
  if w.font == 0:
    discard SendMessageW(h, WM_SETFONT, WPARAM(int(ensureFont())), 1)
  registerWidget(w)
  if id != 0:
    gIdToName[id] = name
  if kind == "spinner":
    gIdToName[gIdCounter] = name  # updown id also mapped
  discard joinTarget(target, w, w.expand)
  if kind == "image" and caption.len > 0:
    discard setImage(name, caption)
  reflowAll()
  true

# ---------------------------------------------------------------- properties
proc applyFont(w: Widget, fontName: string, size: int, bold, italic: bool) =
  let fn = if fontName.len > 0: fontName else: "Segoe UI"
  w.fontName = fn
  w.fontSize = if size > 0: size else: 9
  w.fontBold = bold
  w.fontItalic = italic
  w.font = makeFont(fn, w.fontSize, bold, italic)
  discard SendMessageW(w.hwnd, WM_SETFONT, WPARAM(int(w.font)), 1)
  reflowAll()

proc recreateEditWithAlign(w: Widget) =
  ## alignment on an edit control needs a recreation
  let oldH = w.hwnd
  var r: RECT
  discard GetWindowRect2(oldH, addr r)
  let parent = GetParent(oldH)
  let p = POINT(x: r.left, y: r.top)
  discard ScreenToClient(parent, addr p)
  let text = hwndText(oldH)
  let id = int(GetWindowLongPtrW(oldH, GWL_ID))
  let es = case w.align
    of "right": ES_RIGHT
    of "center": ES_CENTER
    else: ES_LEFT
  let multi = w.kind in ["textarea", "codeeditor", "markdownviewer", "webview"]
  var style = DWORD(WS_CHILD or WS_VISIBLE or WS_CLIPSIBLINGS or ES_AUTOHSCROLL or
                    ES_NOHIDESEL)
  var ex = DWORD(WS_EX_CLIENTEDGE)
  if multi:
    style = style or DWORD(ES_MULTILINE or ES_AUTOVSCROLL or WS_VSCROLL or
                           ES_WANTRETURN)
  else:
    style = style or DWORD(WS_TABSTOP)
  style = style or DWORD(es)
  let inst = GetModuleHandleW(nil)
  let nh = CreateWindowExW(ex, newWideCString("EDIT"), newWideCString(text),
                           style, p.x, p.y, r.right - r.left,
                           r.bottom - r.top, parent, HMENU(id), inst, nil)
  if nh != 0:
    discard DestroyWindow(oldH)
    w.hwnd = nh
    gByHwnd.del(int(oldH))
    gByHwnd[int(nh)] = w
    discard SendMessageW(nh, WM_SETFONT,
                         WPARAM(int(if w.font != 0: w.font else: ensureFont())), 1)
    subclassEdit(nh)

proc setDateValue(h: HWND, s: string)
proc setTimeValue(h: HWND, s: string)
proc pickerValue*(w: Widget): string
proc setTooltip*(name, tip: string): bool

proc setControlProp*(name, prop, s: string, num: int): bool =
  if webgui.webGuiActive(): return webgui.setControlProp(name, prop, s, num)
  let w = findWidget(name)
  if w == nil: return false
  when defined(SEPLDBG):
    echo "setControlProp name=", name, " prop=", prop, " s=", s
  case prop
  of "text", "caption", "label", "image":
    if w.kind == "image":
      # set image from path
      discard setImage(w.name, s)
    elif w.kind == "colorpicker":
      w.text = s
      setHwndText(w.hwnd, s)
    else:
      setHwndText(w.hwnd, s)
      if w.kind in ["label", "heading", "button", "checkbox"]:
        reflowAll()
      elif w.kind in ["textbox", "passwordbox", "textarea", "codeeditor"]:
        # wx fires EVT_TEXT on SetValue; Win32 does not send EN_CHANGE for
        # WM_SETTEXT, so raise textchanged ourselves for parity
        fireHandlers(handlerKey(w.name, "textchanged"))
  of "value":
    case w.kind
    of "checkbox", "radiobutton":
      discard SendMessageW(w.hwnd, BM_SETCHECK, WPARAM(num), 0)
    of "tristate":
      let state = if s == "unknown": 2 else: num
      discard SendMessageW(w.hwnd, BM_SETCHECK, WPARAM(state), 0)
    of "datepicker":
      setDateValue(w.hwnd, s)
    of "timepicker":
      setTimeValue(w.hwnd, s)
    of "fontpicker":
      discard SendMessageW(w.hwnd, CB_SELECTSTRING, WPARAM(-1),
                           LPARAM(wcPtr(s)))
    of "colorpicker":
      w.text = s
      setHwndText(w.hwnd, s)
    of "slider":
      when defined(SEPLDBG):
        echo "slider setpos num=", num, " hwnd=", int(w.hwnd)
      w.lastNotified = num
      discard SendMessageW(w.hwnd, TBM_SETPOS, WPARAM(1), LPARAM(num))
    of "spinner":
      discard SendMessageW(w.hwnd, UDM_SETPOS32, 0, LPARAM(num))
      setHwndText(w.hwnd, $num)
    of "progressbar":
      discard SendMessageW(w.hwnd, PBM_SETPOS, WPARAM(num), 0)
    of "dropdown":
      for i, item in w.items:
        if item == s:
          discard SendMessageW(w.hwnd, CB_SETCURSEL, WPARAM(i), 0)
    of "listbox":
      for i, item in w.items:
        if item == s:
          discard SendMessageW(w.hwnd, LB_SETCURSEL, WPARAM(i), 0)
    of "notebook":
      # select page N (1-based), like wx SetSelection
      let idx0 = max(0, num - 1)
      discard SendMessageW(w.hwnd, TCM_SETCURSEL, WPARAM(idx0), 0)
      selectTabPage(w, idx0)
    else:
      setHwndText(w.hwnd, s)
  of "title":
    # notebook: set the selected page's tab caption (wx SetPageText)
    if w.kind == "notebook" and w.pages.len > 0:
      let idx0 = max(0, int(SendMessageW(w.hwnd, TCM_GETCURSEL, 0, 0)))
      var item: TCITEMW
      item.mask = UINT(TCIF_TEXT)
      item.pszText = newWideCString(s)
      item.cchTextMax = int32(s.len + 1)
      discard SendMessageW(w.hwnd, TCM_SETITEMW, WPARAM(idx0),
                           LPARAM(cast[int](addr item)))
    else:
      setHwndText(w.hwnd, s)
  of "items":
    if w.kind == "dropdown":
      discard SendMessageW(w.hwnd, CB_RESETCONTENT, 0, 0)
      for item in s.split('\x01'):
        discard SendMessageW(w.hwnd, CB_ADDSTRING, 0,
                           LPARAM(wcPtr(item)))
      w.items = s.split('\x01')
    elif w.kind == "listbox":
      discard SendMessageW(w.hwnd, LB_RESETCONTENT, 0, 0)
      w.items = s.split('\x01')
      for item in w.items:
        discard SendMessageW(w.hwnd, LB_ADDSTRING, 0,
                             LPARAM(wcPtr(item)))
  of "width":
    w.setW = num
    reflowAll()
  of "height":
    w.setH = num
    reflowAll()
  of "font":
    return false  # handled by dedicated stmt
  of "background", "color":
    if w.kind == "button":
      w.bg = parseHexColor(s)
      # owner-draw needed for a solid background on buttons
      var style = int(GetWindowLongPtrW(w.hwnd, GWL_STYLE))
      style = (style and not 0xF) or BS_OWNERDRAW
      discard SetWindowLongPtrW(w.hwnd, GWL_STYLE, LPARAM(style))
      reflowAll()
    else:
      w.bg = parseHexColor(s)
      discard InvalidateRect(w.hwnd, nil, 1)
  of "theme":
    # editor colour themes (bg/fg), matching the Python EDITOR_THEMES
    case s.toLowerAscii()
    of "dark":
      w.bg = parseHexColor("#2e2e2e"); w.fg = parseHexColor("#f0f0f0")
    of "monokai":
      w.bg = parseHexColor("#272822"); w.fg = parseHexColor("#f8f8f2")
    of "qbasic":
      w.bg = parseHexColor("#0000a8"); w.fg = parseHexColor("#ffff55")
    else:
      w.bg = parseHexColor("#ffffff"); w.fg = parseHexColor("#000000")
    discard InvalidateRect(w.hwnd, nil, 1)
  of "language":
    discard  # no-op (plain editor, no Scintilla syntax highlighting)
  of "gridlines":
    discard
  of "editable":
    if w.kind in ["textbox", "textarea", "codeeditor"]:
      discard SendMessageW(w.hwnd, EM_SETREADONLY,
                           WPARAM(if s.toLowerAscii() in ["true", "1", "yes"]:
                                    0 else: 1), 0)
    else:
      return false
  of "tooltip":
    discard setTooltip(name, s)
  of "alignment", "textalign":
    w.align = s
    if w.kind in ["textbox", "textarea", "codeeditor"]:
      recreateEditWithAlign(w)
  else:
    return false
  true

proc addControlItems*(name: string, items: seq[string]): bool =
  if webgui.webGuiActive(): return webgui.addControlItems(name, items)
  let w = findWidget(name)
  if w == nil: return false
  case w.kind
  of "dropdown":
    discard SendMessageW(w.hwnd, CB_RESETCONTENT, 0, 0)
    w.items = items
    for item in items:
      discard SendMessageW(w.hwnd, CB_ADDSTRING, 0,
                           LPARAM(wcPtr(item)))
  of "listbox":
    discard SendMessageW(w.hwnd, LB_RESETCONTENT, 0, 0)
    w.items = items
    for item in items:
      discard SendMessageW(w.hwnd, LB_ADDSTRING, 0,
                           LPARAM(wcPtr(item)))
  else:
    return false
  true

proc setControlSelection*(name: string, text: string): bool =
  ## set dropdown / listbox selection by value
  let w = findWidget(name)
  if w == nil: return false
  case w.kind
  of "dropdown":
    for i, item in w.items:
      if item == text:
        discard SendMessageW(w.hwnd, CB_SETCURSEL, WPARAM(i), 0)
        return true
  of "listbox":
    for i, item in w.items:
      if item == text:
        discard SendMessageW(w.hwnd, LB_SETCURSEL, WPARAM(i), 0)
        return true
  else:
    return false
  false

proc setSelectedIndex*(name: string, idx: int): bool =
  let w = findWidget(name)
  if w == nil: return false
  case w.kind
  of "dropdown":
    discard SendMessageW(w.hwnd, CB_SETCURSEL, WPARAM(idx - 1), 0)
  of "listbox":
    discard SendMessageW(w.hwnd, LB_SETCURSEL, WPARAM(idx - 1), 0)
  of "notebook":
    discard SendMessageW(w.hwnd, TCM_SETCURSEL, WPARAM(idx - 1), 0)
    selectTabPage(w, idx - 1)
  else:
    return false
  true

var gGdiplusToken: int = 0

proc gdiplusBitmapFromFile(path: string): HANDLE =
  ## decode any image format (png/jpg/gif/bmp) via GDI+ (loaded dynamically)
  let lib = LoadLibraryW(newWideCString("gdiplus.dll"))
  if int(lib) == 0: return 0
  type StartupP = proc(token: ptr int, inp: pointer, outer: pointer): int32 {.stdcall.}
  type FromFileP = proc(wc: ptr uint16, bmp: ptr pointer): int32 {.stdcall.}
  type ToHbmP = proc(img: pointer, hbm: ptr HANDLE, bg: uint32): int32 {.stdcall.}
  let startup = cast[StartupP](GetProcAddress(lib, "GdiplusStartup"))
  let fromFile = cast[FromFileP](GetProcAddress(lib, "GdipCreateBitmapFromFile"))
  let toHbm = cast[ToHbmP](GetProcAddress(lib, "GdipCreateHBITMAPFromBitmap"))
  if startup == nil or fromFile == nil or toHbm == nil: return 0
  if gGdiplusToken == 0:
    var si = (uint32(1), pointer(nil), int32(0), int32(0))
    if startup(addr gGdiplusToken, addr si, nil) != 0: return 0
  var wc: seq[uint16] = @[]
  for r in path.toRunes(): wc.add(uint16(ord(r)))
  wc.add(0)
  var img: pointer = nil
  if fromFile(addr wc[0], addr img) != 0 or img == nil: return 0
  var hb: HANDLE = 0
  discard toHbm(img, addr hb, uint32(0xFF000000))
  hb

proc loadBitmapFromFile*(path: string): HANDLE =
  when defined(SEPLDBG):
    echo "loadBitmapFromFile path=", path
  if path.toLowerAscii().endsWith(".bmp"):
    let hb = LoadImageW(HINSTANCE(0), newWideCString(path), UINT(IMAGE_BITMAP),
                        0, 0, UINT(0x0010))
    if hb != 0: return hb
  let hb = gdiplusBitmapFromFile(path)
  when defined(SEPLDBG):
    echo "loadBitmapFromFile result=", int(hb)
  hb

proc setImage*(name, path: string): bool =
  if webgui.webGuiActive(): return webgui.setImage(name, path)
  let w = findWidget(name)
  if w == nil or w.kind != "image": return false
  let hb = loadBitmapFromFile(path)
  if hb == 0: return false
  w.bitmap = hb
  discard SendMessageW(w.hwnd, STM_SETIMAGE, IMAGE_BITMAP, LPARAM(hb))
  reflowAll()
  true

# ---------------------------------------------------------------- reads
proc readText*(name: string): string =
  let w = findWidget(name)
  if w == nil: return ""
  hwndText(w.hwnd)

proc readValueNum*(name: string): int =
  let w = findWidget(name)
  if w == nil: return 0
  case w.kind
  of "checkbox":
    int(SendMessageW(w.hwnd, BM_GETCHECK, 0, 0))
  of "slider":
    int(SendMessageW(w.hwnd, TBM_GETPOS, 0, 0))
  of "spinner":
    int(SendMessageW(w.updown, UDM_GETPOS32, 0, 0))
  of "progressbar":
    int(SendMessageW(w.hwnd, PBM_GETPOS, 0, 0))
  else:
    0

proc readValueText*(name: string): string =
  ## dropdown / listbox / textarea etc: the selected or current text
  let w = findWidget(name)
  if w == nil: return ""
  case w.kind
  of "dropdown":
    let i = int(SendMessageW(w.hwnd, CB_GETCURSEL, 0, 0))
    if i >= 0 and i < w.items.len: w.items[i] else: ""
  of "listbox":
    let i = int(SendMessageW(w.hwnd, LB_GETCURSEL, 0, 0))
    if i >= 0 and i < w.items.len: w.items[i] else: ""
  else:
    hwndText(w.hwnd)

proc readValueBool*(name: string): bool =
  let w = findWidget(name)
  if w == nil: return false
  case w.kind
  of "checkbox":
    SendMessageW(w.hwnd, BM_GETCHECK, 0, 0) != 0
  else:
    false

proc readSelection*(name: string): string =
  let w = findWidget(name)
  if w == nil: return ""
  case w.kind
  of "listbox":
    readValueText(name)
  of "dropdown":
    readValueText(name)
  of "tree":
    let sel = SendMessageW(w.hwnd, TVM_GETSEL, 0, 0)
    if sel == 0: return ""
    var it: TVITEMW
    it.mask = UINT(TVIF_TEXT)
    it.hItem = HANDLE(sel)
    var buf = newWideCString("", 256)
    it.pszText = buf
    it.cchTextMax = 256
    discard SendMessageW(w.hwnd, TVM_GETITEMW, 0, LPARAM(cast[int](addr it)))
    $buf
  of "listview":
    let sel = SendMessageW(w.hwnd, LVM_GETNEXTITEM, -1,
                           LPARAM(LVNI_SELECTED))
    if sel < 0: return ""
    var lv: LVITEMW
    lv.mask = UINT(LVIF_TEXT)
    lv.iItem = int32(sel)
    lv.iSubItem = 0
    var buf = newWideCString("", 256)
    lv.pszText = buf
    lv.cchTextMax = 256
    discard SendMessageW(w.hwnd, LVM_GETITEMW, 0, LPARAM(cast[int](addr lv)))
    $buf
  else:
    ""

proc readCaretLine*(name: string): int =
  let w = findWidget(name)
  if w == nil: return 1
  int(SendMessageW(w.hwnd, EM_LINEFROMCHAR, -1, 0)) + 1

proc readCaretColumn*(name: string): int =
  let w = findWidget(name)
  if w == nil: return 1
  let lineIdx = SendMessageW(w.hwnd, EM_LINEFROMCHAR, -1, 0)
  let lineStart = SendMessageW(w.hwnd, EM_LINEINDEX, WPARAM(lineIdx), 0)
  let pos = SendMessageW(w.hwnd, EM_GETSEL, 0, 0)
  int(LOWORD(pos)) - int(lineStart) + 1

proc gotoLine*(name: string, lineNo: int) =
  if webgui.webGuiActive():
    webgui.gotoLine(name, lineNo)
    return
  let w = findWidget(name)
  if w == nil: return
  let idx = SendMessageW(w.hwnd, EM_LINEINDEX, WPARAM(lineNo - 1), 0)
  discard SendMessageW(w.hwnd, EM_SETSEL, WPARAM(idx), LPARAM(idx))
  discard SendMessageW(w.hwnd, EM_SCROLLCARET, 0, 0)
  discard SetFocus(w.hwnd)

proc selectRange*(name: string, a, b: int) =
  if webgui.webGuiActive():
    webgui.selectRange(name, a, b)
    return
  let w = findWidget(name)
  if w == nil: return
  discard SendMessageW(w.hwnd, EM_SETSEL, WPARAM(a - 1), LPARAM(b))
  discard SendMessageW(w.hwnd, EM_SCROLLCARET, 0, 0)

proc editorOp*(name, op: string): bool =
  if webgui.webGuiActive(): return webgui.editorOp(name, op)
  let w = findWidget(name)
  if w == nil: return false
  case op
  of "undo":
    discard SendMessageW(w.hwnd, EM_UNDO, 0, 0)
  of "copy":
    discard SendMessageW(w.hwnd, WM_COPY, 0, 0)
  of "cut":
    discard SendMessageW(w.hwnd, WM_CUT, 0, 0)
  of "paste":
    discard SendMessageW(w.hwnd, WM_PASTE, 0, 0)
  of "select all", "selectall":
    let n = GetWindowTextLengthW(w.hwnd)
    discard SendMessageW(w.hwnd, EM_SETSEL, 0, LPARAM(n))
  else:
    return false
  true

proc isModified*(name: string): bool =
  let w = findWidget(name)
  if w == nil: return false
  SendMessageW(w.hwnd, EM_GETMODIFY, 0, 0) != 0

proc setModified*(name: string, flag: bool) =
  let w = findWidget(name)
  if w == nil: return
  discard SendMessageW(w.hwnd, EM_SETMODIFY, WPARAM(ord(flag)), 0)

# ---------------------------------------------------------------- tabs
proc addTab*(tabLayoutName, pageName, label: string): bool =
  if webgui.webGuiActive(): return webgui.addTab(tabLayoutName, pageName, label)
  ## a tab page: a panel parented to the tab control, hidden until selected
  ensureClasses()
  if not gLayouts.hasKey(tabLayoutName): return false
  let lay = gLayouts[tabLayoutName]
  if lay.kind != "tab": return false
  let inst = GetModuleHandleW(nil)
  let page = CreateWindowExW(0, newWideCString("SEPLPANEL"), newWideCString(""),
                             DWORD(WS_CHILD or WS_CLIPSIBLINGS or
                                   WS_EX_CONTROLPARENT),
                             0, 0, 100, 80, lay.tabCtrl, HMENU(0), inst, nil)
  gByHwnd[int(page)] = Widget(hwnd: page, kind: "panel", name: pageName,
                              fg: -1, bg: BG_DEFAULT)
  let pageLay = Layout(kind: "vertical", panel: page, name: pageName)
  gLayouts[pageName] = pageLay
  gPanelLayout[int(page)] = pageLay
  let tc = lay.tabCtrl
  var tie: TCITEMW
  tie.mask = UINT(TCIF_TEXT)
  var lab = newWideCString(label)
  tie.pszText = lab
  discard SendMessageW(tc, TCM_INSERTITEMW,
                       WPARAM(SendMessageW(tc, TCM_GETITEMCOUNT, 0, 0)),
                       LPARAM(cast[int](addr tie)))
  let nb = gWidgets.getOrDefault(tabLayoutName)
  if nb != nil:
    nb.pages.add(page)
    nb.pageNames.add(pageName)
  if int(SendMessageW(tc, TCM_GETITEMCOUNT, 0, 0)) == 1:
    discard ShowWindow(page, SW_SHOW)
  reflowAll()
  true

proc removeTab*(tabLayoutName, pageName: string): bool =
  if webgui.webGuiActive(): return webgui.removeTab(tabLayoutName, pageName)
  if not gLayouts.hasKey(tabLayoutName): return false
  let lay = gLayouts[tabLayoutName]
  let nb = gWidgets.getOrDefault(tabLayoutName)
  if nb == nil: return false
  var idx = -1
  for i, pn in nb.pageNames:
    if pn == pageName: idx = i
  if idx < 0: return false
  discard SendMessageW(lay.tabCtrl, TCM_DELETEITEM, WPARAM(idx), 0)
  discard DestroyWindow(nb.pages[idx])
  nb.pages.delete(idx)
  nb.pageNames.delete(idx)
  selectTabPage(nb, 0)
  reflowAll()
  true

# ---------------------------------------------------------------- statusbar
proc addStatusbar*(winName, name: string, fields: int): bool =
  if webgui.webGuiActive(): return webgui.addStatusbar(winName, name, fields)
  let win = findWindowInfo(winName)
  if win == nil: return false
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  let sb = CreateWindowExW(0, newWideCString(WC_STATUSBAR), newWideCString(""),
                           DWORD(WS_CHILD or WS_VISIBLE),
                           0, 0, 0, 0, win.hwnd, HMENU(0), inst, nil)
  discard SendMessageW(sb, WM_SIZE, 0, 0)
  let w = Widget(hwnd: sb, kind: "statusbar", name: name, fg: -1, bg: -1)
  registerWidget(w)
  win.statusBar = sb
  win.sbFields = max(1, fields)
  reflowWindow(win)
  true

proc setStatusText*(name, text: string, field: int): bool =
  if webgui.webGuiActive(): return webgui.setStatusText(name, text, field)
  let w = findWidget(name)
  if w == nil or w.kind != "statusbar": return false
  let f = if field > 0: field - 1 else: 0
  discard SendMessageW(w.hwnd, SB_SETTEXTW, WPARAM(f),
                       LPARAM(wcPtr(text)))
  true

# ---------------------------------------------------------------- menus
var gMenus: Table[string, HMENU]     # menu name -> popup handle
var gWinMenuOf: Table[string, HMENU] # window name -> menubar
var gMenuItemIds: Table[string, int]   # menu item name -> command id
var gMenuItemMenu: Table[string, HMENU] # menu item name -> its menu
var gMenuItemCheckable: Table[int, bool] # command id -> checkable
var gMenuItemMenuById: Table[int, HMENU] # command id -> its menu
var gAccels: seq[ACCEL] = @[]        # menu shortcuts for the accelerator table
var gAccelTable: HANDLE = 0

proc rebuildAccelTable() =
  ## (re)build the accelerator table from the collected menu shortcuts
  if gAccelTable != 0:
    discard DestroyAcceleratorTable(gAccelTable)
    gAccelTable = 0
  if gAccels.len > 0:
    gAccelTable = CreateAcceleratorTableW(addr gAccels[0],
                                          int32(gAccels.len))

proc addAccel(shortcut: string, id: int) =
  ## parse a "Ctrl+Shift+S" style shortcut into an ACCEL entry
  var virt: uint8 = 0x01  # FVIRTKEY
  var key: uint16 = 0
  var parts = shortcut.split('+')
  if parts.len == 1:
    parts = shortcut.split('-')
  for i, p in parts:
    let t = p.strip()
    case t.toLowerAscii()
    of "ctrl", "control": virt = virt or 0x08  # FCONTROL
    of "shift": virt = virt or 0x04       # FSHIFT
    of "alt": virt = virt or 0x10         # FALT
    else:
      if i == parts.len - 1:
        let up = t.toUpperAscii()
        if up.len == 1 and up[0] >= '0' and up[0] <= 'Z':
          key = uint16(up[0])
        elif up.startsWith("F") and up.len in {2, 3}:
          try:
            let fn = parseInt(up[1 .. ^1])
            if fn >= 1 and fn <= 12: key = uint16(0x70 + fn - 1)  # VK_F1..
          except CatchableError: discard
        elif up == "DELETE" or up == "DEL": key = 0x2E
        elif up == "INSERT" or up == "INS": key = 0x2D
        elif up == "ENTER" or up == "RETURN": key = 0x0D
        elif up == "TAB": key = 0x09
        elif up == "ESC" or up == "ESCAPE": key = 0x1B
        elif up == "SPACE": key = 0x20
        elif up == "UP": key = 0x26
        elif up == "DOWN": key = 0x28
        elif up == "LEFT": key = 0x25
        elif up == "RIGHT": key = 0x27
        elif up == "HOME": key = 0x24
        elif up == "END": key = 0x23
        elif up == "BACK" or up == "BACKSPACE": key = 0x08
        elif up == "PAGEUP": key = 0x21
        elif up == "PAGEDOWN": key = 0x22
  if key != 0:
    gAccels.add(ACCEL(fVirt: virt, key: key, cmd: uint16(id)))
    rebuildAccelTable()

proc ensureMenuBar(win: WinInfo): HMENU =
  if win.menuBar == 0:
    win.menuBar = CreateMenu()
    discard SetMenu(win.hwnd, win.menuBar)
  win.menuBar

proc addMenu*(winName, menuName, label: string): bool =
  if webgui.webGuiActive(): return webgui.addMenu(winName, menuName, label)
  let win = findWindowInfo(winName)
  if win == nil: return false
  let mb = ensureMenuBar(win)
  let popup = CreatePopupMenu()
  discard AppendMenuW(mb, UINT(MF_POPUP), UINT(int(popup)),
                      newWideCString(label))
  gMenus[menuName] = popup
  gWinMenuOf[winName] = mb
  discard DrawMenuBar(win.hwnd)
  reflowAll()
  true

proc addMenuItem*(menuName, label, shortcut: string): bool =
  if not gMenus.hasKey(menuName): return false
  let id = nextId()
  var full = label
  if shortcut.len > 0:
    full = label & "\t" & shortcut
  discard AppendMenuW(gMenus[menuName], UINT(MF_STRING), UINT(id),
                      newWideCString(full))
  gMenuIdToText[id] = label
  gMenuHandlers[id] = @[]
  if shortcut.len > 0:
    addAccel(shortcut, id)
  true

proc addMenuItemEx*(menuName, name, label, shortcut: string,
                    checkable: bool, body: NodeBody): bool =
  if webgui.webGuiActive(): return webgui.addMenuItemEx(menuName, name, label, shortcut, checkable, body)
  ## add a menu item with an optional SEPL name and check mark; the name
  ## makes it addressable for `set X checked/enabled to` and `value in X`
  if not gMenus.hasKey(menuName): return false
  if not addMenuItem(menuName, label, shortcut): return false
  let id = gIdCounter  # the id just assigned by addMenuItem
  if name.len > 0:
    gMenuItemIds[name] = id
    gMenuItemMenu[name] = gMenus[menuName]
  gMenuItemCheckable[id] = checkable
  gMenuItemMenuById[id] = gMenus[menuName]
  if body.len > 0:
    gMenuHandlers[id] = body
  true

proc addMenuSeparator*(menuName: string): bool =
  if webgui.webGuiActive(): return webgui.addMenuSeparator(menuName)
  if not gMenus.hasKey(menuName): return false
  discard AppendMenuW(gMenus[menuName], UINT(MF_SEPARATOR), 0, nil)
  true

proc clearMenuItems*(menuName: string): bool =
  if webgui.webGuiActive(): return webgui.clearMenuItems(menuName)
  ## remove every item from a menu (`clear the menu M`) and forget the
  ## named menu items that lived in it, as the Python runtime does
  if not gMenus.hasKey(menuName): return false
  let h = gMenus[menuName]
  while GetMenuItemCount(h) > 0:
    let cmd = GetMenuItemID(h, 0)
    if cmd != high(UINT):
      gAccels = gAccels.filterIt(it.cmd != uint16(cmd))
      gMenuHandlers.del(int(cmd))
      gMenuIdToText.del(int(cmd))
      gMenuItemCheckable.del(int(cmd))
      gMenuItemMenuById.del(int(cmd))
    discard DeleteMenu(h, UINT(0), UINT(MF_BYPOSITION))
  var dead: seq[string] = @[]
  for nm, m in gMenuItemMenu:
    if m == h: dead.add(nm)
  for nm in dead:
    gMenuItemIds.del(nm)
    gMenuItemMenu.del(nm)
  rebuildAccelTable()
  true

proc addSubmenu*(menuName, subName, label: string): bool =
  if webgui.webGuiActive(): return webgui.addSubmenu(menuName, subName, label)
  if not gMenus.hasKey(menuName): return false
  let popup = CreatePopupMenu()
  discard AppendMenuW(gMenus[menuName], UINT(MF_POPUP), UINT(int(popup)),
                      newWideCString(label))
  gMenus[subName] = popup
  true

proc addMenuItemHandler*(menuName, label, shortcut: string,
                         body: NodeBody): bool =
  ## add a menu item (with optional shortcut) and remember its handler body
  if not gMenus.hasKey(menuName): return false
  if not addMenuItem(menuName, label, shortcut): return false
  let id = gIdCounter  # the id just assigned by addMenuItem
  gMenuHandlers[id] = body
  true

proc isMenuItem*(name: string): bool =
  if webgui.webGuiActive(): return webgui.isMenuItem(name)
  gMenuItemIds.hasKey(name)

proc setMenuItemProp*(name, prop: string, on: bool): bool =
  if webgui.webGuiActive(): return webgui.setMenuItemProp(name, prop, on)
  ## check/uncheck or enable/disable a named menu item
  if not gMenuItemIds.hasKey(name): return false
  let id = UINT(gMenuItemIds[name])
  let menu = gMenuItemMenu[name]
  if prop == "checked":
    discard CheckMenuItem(menu, id,
                          UINT(MF_BYCOMMAND or (if on: MF_CHECKED
                                                else: MF_UNCHECKED)))
  elif prop == "enabled":
    discard EnableMenuItem(menu, id,
                           UINT(MF_BYCOMMAND or (if on: MF_ENABLED
                                                 else: MF_GRAYED)))
  else:
    return false
  true

proc menuItemChecked*(name: string): bool =
  if webgui.webGuiActive(): return webgui.menuItemChecked(name)
  if not gMenuItemIds.hasKey(name): return false
  let id = UINT(gMenuItemIds[name])
  let state = GetMenuState(gMenuItemMenu[name], id, UINT(MF_BYCOMMAND))
  (state and UINT(MF_CHECKED)) != 0

proc dispatchMenuCommand*(id: int): bool =
  if gMenuItemCheckable.getOrDefault(id, false):
    # wx toggles a checkable item before its handler runs; match that
    let menu = gMenuItemMenuById.getOrDefault(id)
    if menu != 0:
      let now = (GetMenuState(menu, UINT(id), UINT(MF_BYCOMMAND)) and
                 UINT(MF_CHECKED)) != 0
      discard CheckMenuItem(menu, UINT(id),
                            UINT(MF_BYCOMMAND or (if now: MF_UNCHECKED
                                                  else: MF_CHECKED)))
  if gMenuHandlers.hasKey(id) and gMenuHandlers[id].len > 0:
    if gMenuIdToText.hasKey(id):
      gLastMenuText = gMenuIdToText[id]
    if seplRunBody != nil: seplRunBody(gMenuHandlers[id])
    return true
  false

proc menuLabelText*(): string =
  if webgui.webGuiActive(): return webgui.controlMenuLabelText()
  gLastMenuText

# ---------------------------------------------------------------- toolbar
proc addToolbar*(winName, name: string): bool =
  if webgui.webGuiActive(): return webgui.addToolbar(winName, name)
  let win = findWindowInfo(winName)
  if win == nil: return false
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  let tb = CreateWindowExW(0, newWideCString(WC_TOOLBAR), newWideCString(""),
                           DWORD(WS_CHILD or WS_VISIBLE or TBSTYLE_FLAT or
                                 TBSTYLE_LIST or TBSTYLE_TOOLTIPS),
                           0, 0, 0, 30, win.hwnd, HMENU(0), inst, nil)
  discard SendMessageW(tb, TB_BUTTONSTRUCTSIZE, WPARAM(sizeof(TBBUTTON)), 0)
  win.toolbar = tb
  gToolbars[name] = tb
  let w = Widget(hwnd: tb, kind: "toolbar", name: name, fg: -1, bg: -1)
  registerWidget(w)
  reflowWindow(win)
  true

proc addTool*(tbName, name, label, shortcut: string, body: NodeBody): bool =
  if webgui.webGuiActive(): return webgui.addTool(tbName, name, label, shortcut, body)
  if not gToolbars.hasKey(tbName): return false
  let tb = gToolbars[tbName]
  let id = nextId()
  let w = findWidget(name)
  var wide: WideCString = nil
  var owner: Widget = nil
  if w != nil and w.kind == "toolbar":
    owner = w
  else:
    owner = gByHwnd.getOrDefault(int(tb))
  if owner != nil:
    wide = newWideCString(label)
    owner.toolbarStrings.add(wide)
  var btn: TBBUTTON
  btn.iBitmap = -2  # I_IMAGENONE
  btn.idCommand = int32(id)
  btn.fsState = uint8(TBSTATE_ENABLED)
  btn.fsStyle = uint8(BTNS_BUTTON or 0x10)  # BTNS_AUTOSIZE
  btn.iString = wcPtr(label)
  discard SendMessageW(tb, TB_ADDBUTTONSW, 1, LPARAM(cast[int](addr btn)))
  discard SendMessageW(tb, TB_AUTOSIZE, 0, 0)
  gToolHandlers[id] = body
  gIdToName[id] = name
  reflowWindow(findWindowInfo(gCurrentWindow))
  true

proc toolbars*(): Table[string, HWND] = gToolbars

proc addToolbarSeparator*(tbName: string): bool =
  if webgui.webGuiActive(): return webgui.addToolbarSeparator(tbName)
  if not gToolbars.hasKey(tbName): return false
  let tb = gToolbars[tbName]
  var btn: TBBUTTON
  btn.iBitmap = -2
  btn.idCommand = 0
  btn.fsState = uint8(TBSTATE_ENABLED)
  btn.fsStyle = uint8(BTNS_SEP)
  btn.iString = 0
  discard SendMessageW(tb, TB_ADDBUTTONSW, 1, LPARAM(cast[int](addr btn)))
  discard SendMessageW(tb, TB_AUTOSIZE, 0, 0)
  true

# ---------------------------------------------------------------- events (window)
proc dispatchCommand*(id: int): bool =
  ## called for toolbar buttons and menu items sharing the id space
  if gToolHandlers.hasKey(id):
    if seplRunBody != nil: seplRunBody(gToolHandlers[id])
    return true
  dispatchMenuCommand(id)

# ---------------------------------------------------------------- dialogs
type ModalResult* = object
  ok*: bool
  text*: string

var gModalDone = false
var gModalResult = 0
var gOrigDlgProc: LPARAM = 0
var gOrigDlgEditProc: LPARAM = 0

proc modalDlgProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.} =
  case msg
  of WM_COMMAND:
    let id = int(LOWORD(wp))
    let code = int(HIWORD(wp))
    if id == 1 or id == 2:  # OK / Cancel buttons
      gModalDone = true
      gModalResult = id
      return 0
    if id == 100 and code == 2:  # double-click on the choices list = OK
      gModalDone = true
      gModalResult = 1
      return 0
  of WM_CLOSE:
    gModalDone = true
    gModalResult = 2
    return 0
  else:
    if gOrigDlgProc != 0:
      return CallWindowProcW(gOrigDlgProc, h, msg, wp, lp)
    return DefWindowProcW(h, msg, wp, lp)

proc dlgEditSubProc(h: HWND, msg: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.stdcall.} =
  ## Enter = OK, Esc = Cancel inside the modal input dialog
  when defined(SEPLDBG):
    if msg == WM_KEYDOWN: echo "dlgEdit KEYDOWN wp=", int(wp)
  if msg == WM_KEYDOWN:
    if int(wp) == 0x0D:
      gModalDone = true
      gModalResult = 1
      return 0
    if int(wp) == 0x1B:
      gModalDone = true
      gModalResult = 2
      return 0
  return CallWindowProcW(gOrigDlgEditProc, h, msg, wp, lp)

proc runModal(h: HWND): int =
  gModalDone = false
  gModalResult = 0
  discard EnableWindow(GetParent(h), 0)
  discard ShowWindow(h, SW_SHOW)
  discard UpdateWindow(h)
  discard SetActiveWindow(h)
  discard SetForegroundWindow(h)
  var msg: MSG
  while not gModalDone and GetMessageW(addr msg, HWND(0), UINT(0), UINT(0)) > 0:
    discard TranslateMessage(addr msg)
    discard DispatchMessageW(addr msg)
  discard EnableWindow(GetParent(h), 1)
  gModalResult

proc inputDialog*(prompt, title: string, kind: string,
                  choices: seq[string]): ModalResult =
  ## kind: text / number / password / longtext / choices / question
  ensureClasses()
  let inst = GetModuleHandleW(nil)
  let owner = currentOrMainWin()
  let ownerH = if owner != nil: owner.hwnd else: HWND(0)
  let isMulti = kind == "longtext"
  let dlgH = S(140) + (if isMulti: S(90) else: 0) +
            (if choices.len > 0: S(140) else: 0)
  let dlg = CreateWindowExW(DWORD(WS_EX_DLGMODALFRAME), newWideCString("SEPLPANEL"),
                            newWideCString(title),
                            DWORD(WS_POPUP or WS_CAPTION or WS_SYSMENU or
                                  WS_VISIBLE),
                            int32(S(200)), int32(S(180)), int32(S(380)),
                            int32(dlgH), ownerH, HMENU(0),
                            inst, nil)
  # paint background like a dialog
  gByHwnd[int(dlg)] = Widget(hwnd: dlg, kind: "panel", name: "__dlg__",
                             fg: -1, bg: BG_DEFAULT)
  gPanelLayout[int(dlg)] = nil
  gOrigDlgProc = GetWindowLongPtrW(dlg, GWLP_WNDPROC)
  discard SetWindowLongPtrW(dlg, GWLP_WNDPROC, cast[LPARAM](modalDlgProc))
  if ownerH != 0:
    var orr: RECT
    discard GetWindowRect2(ownerH, addr orr)
    var drr: RECT
    discard GetWindowRect2(dlg, addr drr)
    let dw = drr.right - drr.left
    let dh = drr.bottom - drr.top
    discard SetWindowPos(dlg, HWND(0),
                         orr.left + ((orr.right - orr.left) - dw) div 2,
                         orr.top + ((orr.bottom - orr.top) - dh) div 2,
                         0, 0, SWP_NOSIZE or SWP_NOZORDER)
  var y: int32 = int32(S(14))
  if prompt.len > 0:
    let lab = CreateWindowExW(0, newWideCString("STATIC"), newWideCString(prompt),
                              DWORD(WS_CHILD or WS_VISIBLE),
                              int32(S(14)), y, int32(S(340)), int32(S(20)),
                              dlg, HMENU(0), inst, nil)
    discard SendMessageW(lab, WM_SETFONT, WPARAM(int(ensureFont())), 1)
    y += int32(S(30))
  var inputH = HWND(0)
  if choices.len > 0:
    inputH = CreateWindowExW(0, newWideCString("LISTBOX"), newWideCString(""),
                             DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP or
                                   WS_VSCROLL or LBS_NOTIFY or LBS_SORT),
                             int32(S(14)), y, int32(S(340)),
                             int32(dlgH - y - S(60)), dlg,
                             HMENU(100), inst, nil)
    for c in choices:
      discard SendMessageW(inputH, LB_ADDSTRING, 0,
                           LPARAM(wcPtr(c)))
  elif isMulti:
    inputH = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("EDIT"),
                             newWideCString(""),
                             DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP or
                                   WS_VSCROLL or ES_LEFT or ES_MULTILINE or
                                   ES_AUTOVSCROLL or ES_WANTRETURN),
                             int32(S(14)), y, int32(S(340)),
                             int32(dlgH - y - S(60)), dlg,
                             HMENU(100), inst, nil)
  else:
    var es = DWORD(ES_LEFT or ES_AUTOHSCROLL)
    if kind == "password": es = es or DWORD(ES_PASSWORD)
    inputH = CreateWindowExW(DWORD(WS_EX_CLIENTEDGE), newWideCString("EDIT"),
                             newWideCString(""),
                             DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP) or es,
                             int32(S(14)), y, int32(S(340)), int32(S(24)),
                             dlg, HMENU(100), inst, nil)
  if inputH != 0:
    discard SendMessageW(inputH, WM_SETFONT, WPARAM(int(ensureFont())), 1)
    gOrigDlgEditProc = GetWindowLongPtrW(inputH, GWLP_WNDPROC)
    discard SetWindowLongPtrW(inputH, GWLP_WNDPROC, cast[LPARAM](dlgEditSubProc))
  let by = int32(dlgH) - int32(S(40))
  let okB = CreateWindowExW(0, newWideCString("BUTTON"), newWideCString("OK"),
                            DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP or
                                  BS_DEFPUSHBUTTON),
                            int32(S(150)), by, int32(S(90)), int32(S(28)),
                            dlg, HMENU(1), inst, nil)
  let cancelB = CreateWindowExW(0, newWideCString("BUTTON"),
                                newWideCString("Cancel"),
                                DWORD(WS_CHILD or WS_VISIBLE or WS_TABSTOP or
                                      BS_PUSHBUTTON),
                                int32(S(250)), by, int32(S(90)), int32(S(28)),
                                dlg, HMENU(2), inst, nil)
  discard SendMessageW(okB, WM_SETFONT, WPARAM(int(ensureFont())), 1)
  discard SendMessageW(cancelB, WM_SETFONT, WPARAM(int(ensureFont())), 1)
  if inputH != 0:
    discard SetFocus(inputH)
  let res = runModal(dlg)
  when defined(SEPLDBG):
    echo "runModal res=", res
  # read the text while the dialog (and its edit) still exists
  let txt = if inputH != 0: hwndText(inputH) else: ""
  discard DestroyWindow(dlg)
  gByHwnd.del(int(dlg))
  gPanelLayout.del(int(dlg))
  if res == 1:
    ModalResult(ok: true, text: txt)
  else:
    ModalResult(ok: false, text: "")

proc msgBox*(text, kind: string): string =
  if webgui.webGuiActive(): return webgui.msgBox(text, kind)
  var flags: UINT = UINT(MB_OK or MB_ICONINFORMATION)
  case kind
  of "warning": flags = UINT(MB_OK or MB_ICONWARNING)
  of "error": flags = UINT(MB_OK or MB_ICONERROR)
  of "question": flags = UINT(MB_YESNO or MB_ICONQUESTION)
  of "okcancel": flags = UINT(MB_OKCANCEL or MB_ICONQUESTION)
  of "yesnocancel": flags = UINT(MB_YESNOCANCEL or MB_ICONQUESTION)
  of "retrycancel": flags = UINT(MB_RETRYCANCEL or MB_ICONWARNING)
  else: discard
  let owner = currentOrMainWin()
  let ownerH = if owner != nil: owner.hwnd else: HWND(0)
  let r = MessageBoxW(ownerH, newWideCString(text), newWideCString("SEPL"), flags)
  case r
  of IDYES: "yes"
  of IDNO: "no"
  of IDCANCEL: "cancel"
  of IDRETRY: "retry"
  else: "ok"

proc fileDialog*(save: bool): string =
  var buf = newWideCString("", 1024)
  var ofn: OPENFILENAMEW
  ofn.lStructSize = DWORD(sizeof(OPENFILENAMEW))
  let owner = currentOrMainWin()
  ofn.hwndOwner = if owner != nil: owner.hwnd else: HWND(0)
  ofn.lpstrFile = buf
  ofn.nMaxFile = 1024
  ofn.lpstrFilter = newWideCString("All files\0*.*\0")
  ofn.Flags = DWORD(OFN_OVERWRITEPROMPT or OFN_FILEMUSTEXIST)
  let ok = if save: GetSaveFileNameW(addr ofn) else: GetOpenFileNameW(addr ofn)
  if ok != 0: $ofn.lpstrFile else: ""

proc folderDialog*(): string =
  var bi: BROWSEINFOW
  let owner = currentOrMainWin()
  bi.hwndOwner = if owner != nil: owner.hwnd else: HWND(0)
  bi.lpszTitle = newWideCString("Choose a folder")
  bi.ulFlags = 0x0001  # BIF_RETURNONLYFSDIRS
  let pidl = SHBrowseForFolderW(addr bi)
  if pidl == nil: return ""
  var buf = newWideCString("", 1024)
  discard SHGetPathFromIDListW(pidl, buf)
  CoTaskMemFree(pidl)
  $buf

proc colorDialog*(): string =
  var cust: array[16, COLORREF]
  var cc: CHOOSECOLORPARAMS
  cc.lStructSize = DWORD(sizeof(CHOOSECOLORPARAMS))
  let owner = currentOrMainWin()
  cc.hwndOwner = if owner != nil: owner.hwnd else: HWND(0)
  cc.lpCustColors = cast[ptr array[16, COLORREF]](addr cust[0])
  cc.Flags = 0x000001  # CC_FULLOPEN
  if ChooseColorW(addr cc) != 0:
    let c = int(cc.rgbResult)
    let r = (c and 0xFF)
    let g = (c shr 8) and 0xFF
    let b = (c shr 16) and 0xFF
    "#" & toHex(r, 2) & toHex(g, 2) & toHex(b, 2)
  else:
    ""

# ---------------------------------------------------------------- event loop
proc pump*(): bool =
  ## one message pump iteration; returns false when quit was requested
  var msg: MSG
  let r = GetMessageW(addr msg, HWND(0), UINT(0), UINT(0))
  if r <= 0:
    return false
  if gAccelTable != 0:
    let target = gWinByHwnd.getOrDefault(int(msg.hwnd))
    let fw = if target != nil: target.hwnd
             else: msg.hwnd
    let tr = TranslateAcceleratorW(fw, gAccelTable, addr msg)
    if tr != 0:
      return true
  discard TranslateMessage(addr msg)
  discard DispatchMessageW(addr msg)
  true

proc runEventLoop*(winName: string) =
  ## show the window and run the message loop until it is closed
  if webgui.webGuiActive():
    webgui.webRunEventLoop(winName)
    return
  var name = winName
  if name.len == 0:
    let cur = currentOrMainWin()
    if cur != nil: name = cur.name
  let win = findWindowInfo(name)
  if win == nil: return
  discard ShowWindow(win.hwnd, SW_SHOW)
  discard UpdateWindow(win.hwnd)
  reflowWindow(win)
  dumpRects(win)
  armScreenshot(win)
  gEvLoopHWND = win.hwnd
  gInEventLoop = true
  var running = true
  while running:
    running = pump()
  gInEventLoop = false
  gEvLoopHWND = HWND(0)

proc quitLoop*() =
  if webgui.webGuiActive():
    webgui.webQuitLoop()
    return
  PostQuitMessage(0)


# ---------------------------------------------------------------- tree & listview
proc MAKELPARAM*(lo, hi: int): LPARAM = LPARAM((hi shl 16) or (lo and 0xFFFF))

var gBranchTree: Table[string, string]  # branch name -> tree name

proc addTreeLeaf*(treeName, parentName, label: string): bool

proc addTreeLeafAt*(target, label: string): bool =
  if webgui.webGuiActive(): return webgui.addTreeLeafAt(target, label)
  ## target is a branch name (leaf under it) or a tree name (leaf at root)
  var treeName = target
  var parentName = ""
  if gBranchTree.hasKey(target):
    treeName = gBranchTree[target]
    parentName = target
  addTreeLeaf(treeName, parentName, label)

proc addTreeBranch*(treeName, branchName, label: string): bool =
  if webgui.webGuiActive(): return webgui.addTreeBranch(treeName, branchName, label)
  let w = findWidget(treeName)
  if w == nil or w.kind != "tree": return false
  var it: TVITEMW
  it.mask = UINT(TVIF_TEXT or TVIF_PARAM)
  var lab = newWideCString(label)
  it.pszText = lab
  it.lParam = 0
  var tis: TVINSERTSTRUCTW
  tis.hParent = HANDLE(0)
  tis.hInsertAfter = HANDLE(int(TVI_LAST))
  tis.item = it
  let h = SendMessageW(w.hwnd, TVM_INSERTITEMW, 0, LPARAM(cast[int](addr tis)))
  w.treeItems[branchName] = HANDLE(h)
  gBranchTree[branchName] = treeName
  true

proc addTreeLeaf*(treeName, parentName, label: string): bool =
  if webgui.webGuiActive(): return webgui.addTreeLeaf(treeName, parentName, label)
  let w = findWidget(treeName)
  if w == nil or w.kind != "tree": return false
  var it: TVITEMW
  it.mask = UINT(TVIF_TEXT)
  var lab = newWideCString(label)
  it.pszText = lab
  var tis: TVINSERTSTRUCTW
  tis.hParent = if parentName.len > 0 and w.treeItems.hasKey(parentName):
                  w.treeItems[parentName]
                else: HANDLE(0)
  tis.hInsertAfter = HANDLE(int(TVI_LAST))
  tis.item = it
  discard SendMessageW(w.hwnd, TVM_INSERTITEMW, 0, LPARAM(cast[int](addr tis)))
  true

proc addListColumn*(name, label: string, width: int): bool =
  if webgui.webGuiActive(): return webgui.addListColumn(name, label, width)
  let w = findWidget(name)
  when defined(SEPLDBG):
    echo "addListColumn name=", name, " found=", w != nil,
         " kind=", (if w != nil: w.kind else: "?"), " label=", label
  if w == nil or w.kind != "listview": return false
  var col: LVCOLUMNW
  col.mask = UINT(LVCF_TEXT or LVCF_WIDTH or LVCF_FMT)
  col.fmt = int32(LVCFMT_LEFT)
  col.cx = int32(if width > 0: S(width) else: S(120))
  var lab = newWideCString(label)
  col.pszText = lab
  discard SendMessageW(w.hwnd, LVM_INSERTCOLUMNW,
                       WPARAM(w.colCount), LPARAM(cast[int](addr col)))
  w.columns.add(label)
  if width > 0:
    w.columnWidths.add(S(width))
  else:
    w.columnWidths.add(S(120))
  inc w.colCount
  true

proc addListRow*(name: string, values: seq[string]): bool =
  if webgui.webGuiActive(): return webgui.addListRow(name, values)
  let w = findWidget(name)
  if w == nil or w.kind != "listview": return false
  var lv: LVITEMW
  lv.mask = UINT(LVIF_TEXT)
  lv.iItem = int32(w.rowCount)
  lv.iSubItem = 0
  var c0 = newWideCString(if values.len > 0: values[0] else: "")
  lv.pszText = c0
  let idx = SendMessageW(w.hwnd, LVM_INSERTITEMW, 0, LPARAM(cast[int](addr lv)))
  for i in 1 ..< values.len:
    var si: LVITEMW
    si.mask = UINT(LVIF_TEXT)
    si.iItem = int32(idx)
    si.iSubItem = int32(i)
    var ci = newWideCString(values[i])
    si.pszText = ci
    discard SendMessageW(w.hwnd, LVM_SETITEMW, 0, LPARAM(cast[int](addr si)))
  inc w.rowCount
  true

proc setListColumnWidth*(name, label: string, width: int): bool =
  if webgui.webGuiActive(): return webgui.setListColumnWidth(name, label, width)
  let w = findWidget(name)
  if w == nil or w.kind != "listview": return false
  for i, c in w.columns:
    if c == label:
      discard SendMessageW(w.hwnd, LVM_SETCOLUMNWIDTH, WPARAM(i),
                           LPARAM(MAKELPARAM(S(width), 0)))
      return true
  false

proc setWidgetFont*(name, fontName: string, size: int, bold, italic: bool): bool =
  if webgui.webGuiActive(): return webgui.setWidgetFont(name, fontName, size, bold, italic)
  let w = findWidget(name)
  if w == nil: return false
  applyFont(w, fontName, size, bold, italic)
  true

proc refreshFontsForDpi*() =
  ## rebuild the default font and every custom font after a DPI change
  if gDefaultFont != HFONT(0):
    discard DeleteObject(HGDIOBJ(gDefaultFont))
    gDefaultFont = HFONT(0)
  let df = ensureFont()
  for w in gWidgets.values:
    if w.fontName.len > 0:
      w.font = makeFont(w.fontName, w.fontSize, w.fontBold, w.fontItalic)
    discard SendMessageW(w.hwnd, WM_SETFONT, WPARAM(int(
      if w.font != 0: w.font else: df)), 1)
    if w.kind == "button" and w.bg != -1:
      discard InvalidateRect(w.hwnd, nil, 1)

# ---------------------------------------------------------------- interp bridges
type
  GuiValKind* = enum guiValueStr, guiValueInt, guiValueBool
  GuiVal* = object
    kind*: GuiValKind
    s*: string
    i*: int64
    b*: bool

proc readControlText*(name: string): string =
  if webgui.webGuiActive(): return webgui.readControlText(name)
  readText(name)

proc readControlValueAny*(name: string): GuiVal =
  if webgui.webGuiActive():
    let (k, sv, iv, bv) = webgui.webReadValue(name)
    case k
    of "bool": return GuiVal(kind: guiValueBool, b: bv)
    of "int": return GuiVal(kind: guiValueInt, i: int64(iv))
    else: return GuiVal(kind: guiValueStr, s: sv)
  let w = findWidget(name)
  if w == nil: return GuiVal(kind: guiValueStr, s: "")
  case w.kind
  of "checkbox":
    GuiVal(kind: guiValueBool, b: readValueBool(name))
  of "radiobutton":
    GuiVal(kind: guiValueBool,
           b: int(SendMessageW(w.hwnd, BM_GETCHECK, 0, 0)) == BST_CHECKED)
  of "tristate":
    let st = int(SendMessageW(w.hwnd, BM_GETCHECK, 0, 0))
    if st == BST_INDETERMINATE:
      GuiVal(kind: guiValueStr, s: "unknown")
    else:
      GuiVal(kind: guiValueBool, b: st == BST_CHECKED)
  of "datepicker", "timepicker", "fontpicker", "colorpicker":
    GuiVal(kind: guiValueStr, s: pickerValue(w))
  of "slider", "spinner", "progressbar":
    GuiVal(kind: guiValueInt, i: int64(readValueNum(name)))
  of "dropdown", "listbox":
    GuiVal(kind: guiValueStr, s: readValueText(name))
  else:
    GuiVal(kind: guiValueStr, s: hwndText(w.hwnd))

proc readControlSelection*(name: string): string =
  if webgui.webGuiActive(): return webgui.readControlSelection(name)
  readSelection(name)

proc readControlCaret*(name: string, part: string = "line"): int =
  if webgui.webGuiActive(): return webgui.readControlCaret(name, part)
  if part == "column":
    return readCaretColumn(name)
  readCaretLine(name)

proc controlMessageBox*(text, kind: string): string =
  if webgui.webGuiActive(): return webgui.controlMessageBox(text, kind)
  msgBox(text, kind)

proc controlInputDialog*(prompt, kind: string,
                         choices: seq[string]): ModalResult =
  var k = kind
  if kind == "long text": k = "longtext"
  inputDialog(prompt, "SEPL", k, choices)

proc controlFileDialog*(save: bool): string =
  if webgui.webGuiActive(): return webgui.controlFileDialog(save)
  fileDialog(save)
proc controlFolderDialog*(): string =
  if webgui.webGuiActive(): return webgui.controlFolderDialog()
  folderDialog()
proc controlColorDialog*(): string =
  if webgui.webGuiActive(): return webgui.controlColorDialog()
  colorDialog()
proc controlMenuLabelText*(): string =
  if webgui.webGuiActive(): return webgui.controlMenuLabelText()
  menuLabelText()

# ---------------------------------------------------------------- widget flags / pickers
proc setWidgetFlag*(name, prop: string, on: bool): bool =
  ## widget-level `checked` (check boxes) and `enabled` (every widget)
  if webgui.webGuiActive(): return webgui.setWidgetFlag(name, prop, on)
  let w = findWidget(name)
  if w == nil: return false
  case prop
  of "checked":
    if w.kind in ["checkbox", "tristate", "radiobutton"]:
      discard SendMessageW(w.hwnd, BM_SETCHECK,
                           WPARAM(if on: BST_CHECKED else: BST_UNCHECKED), 0)
      return true
    false
  of "enabled":
    discard EnableWindow(w.hwnd, WINBOOL(on))
    true
  else: false

proc setStatusbarWidths*(name: string, widths: seq[int]): bool =
  if webgui.webGuiActive(): return webgui.setStatusbarWidths(name, widths)
  let w = findWidget(name)
  if w == nil or w.kind != "statusbar" or widths.len == 0: return false
  var edges: seq[int32] = @[]
  for wd in widths: edges.add(int32(wd))
  discard SendMessageW(w.hwnd, SB_SETPARTS, WPARAM(edges.len),
                       LPARAM(cast[int](addr edges[0])))
  true

proc setEditable*(name: string, editable: bool): bool =
  if webgui.webGuiActive(): return webgui.setControlProp(name, "editable",
                                                         if editable: "true" else: "false", 0)
  let w = findWidget(name)
  if w == nil: return false
  if w.kind in ["textbox", "textarea", "codeeditor"]:
    discard SendMessageW(w.hwnd, EM_SETREADONLY,
                         WPARAM(if editable: 0 else: 1), 0)
    return true
  false

proc setTooltip*(name, tip: string): bool =
  if webgui.webGuiActive():
    return webgui.setControlProp(name, "tooltip", tip, 0)
  let w = findWidget(name)
  if w == nil: return false
  ensureClasses()
  if gTooltip == 0:
    gTooltip = CreateWindowExW(0, newWideCString(TOOLTIPS_CLASSW),
                               newWideCString(""), DWORD(WS_POPUP or TTS_ALWAYSTIP),
                               0, 0, 0, 0, HWND(0), HMENU(0),
                               GetModuleHandleW(nil), nil)
  if gTooltip == 0: return false
  var ti: TOOLINFOW
  ti.cbSize = UINT(sizeof(TOOLINFOW))
  ti.hwnd = w.hwnd
  ti.uFlags = UINT(TTF_SUBCLASS)
  ti.lpszText = cast[ptr uint16](wcPtr(tip))
  ti.uId = UINT_PTR(int(w.hwnd))
  ti.rect = RECT(left: 0, top: 0, right: 2000, bottom: 2000)
  discard SendMessageW(gTooltip, TTM_ADDTOOLW, 0, LPARAM(cast[int](addr ti)))
  true

proc setDateValue(h: HWND, s: string) =
  ## set a date picker from "YYYY-MM-DD"
  let parts = s.split("-")
  if parts.len == 3:
    var st: SYSTEMTIME
    st.wYear = int16(parseInt(parts[0]))
    st.wMonth = int16(parseInt(parts[1]))
    st.wDay = int16(parseInt(parts[2]))
    discard SendMessageW(h, DTM_SETSYSTEMTIME, WPARAM(GDT_VALID),
                         LPARAM(cast[int](addr st)))

proc setTimeValue(h: HWND, s: string) =
  ## set a time picker from "HH:MM:SS"
  let parts = s.split(":")
  if parts.len >= 2:
    var st: SYSTEMTIME
    st.wHour = int16(parseInt(parts[0]))
    st.wMinute = int16(parseInt(parts[1]))
    st.wSecond = if parts.len > 2: int16(parseInt(parts[2])) else: 0
    discard SendMessageW(h, DTM_SETSYSTEMTIME, WPARAM(GDT_VALID),
                         LPARAM(cast[int](addr st)))

proc pickerValue*(w: Widget): string =
  ## value in X for the picker kinds
  case w.kind
  of "datepicker":
    var st: SYSTEMTIME
    if SendMessageW(w.hwnd, DTM_GETSYSTEMTIME, 0,
                    LPARAM(cast[int](addr st))) == GDT_VALID:
      $int(st.wYear) & "-" & toHex(int(st.wMonth), 2) & "-" &
        toHex(int(st.wDay), 2)
    else: ""
  of "timepicker":
    var st: SYSTEMTIME
    if SendMessageW(w.hwnd, DTM_GETSYSTEMTIME, 0,
                    LPARAM(cast[int](addr st))) == GDT_VALID:
      toHex(int(st.wHour), 2) & ":" & toHex(int(st.wMinute), 2) & ":" &
        toHex(int(st.wSecond), 2)
    else: ""
  of "fontpicker":
    var buf = newWideCString("", 128)
    let idx = SendMessageW(w.hwnd, CB_GETCURSEL, 0, 0)
    if idx >= 0:
      discard SendMessageW(w.hwnd, CB_GETLBTEXT, WPARAM(idx),
                           LPARAM(cast[int](addr buf[0])))
      $buf
    else: ""
  of "colorpicker":
    w.text
  else: ""

proc colorPickerClick*(w: Widget) =
  ## open the colour dialog and remember the choice
  let picked = colorDialog()
  if picked.len > 0:
    w.text = picked
    setHwndText(w.hwnd, picked)
    fireHandlers(handlerKey(w.name, "changed"))

# ---------------------------------------------------------------- hide/focus/destroy/window state
proc hideControl*(name: string): bool =
  if webgui.webGuiActive(): return webgui.hideOrShow(name, false)
  let w = findWidget(name)
  if w != nil:
    discard ShowWindow(w.hwnd, SW_HIDE)
    return true
  let win = findWindowInfo(name)
  if win != nil:
    discard ShowWindow(win.hwnd, SW_HIDE)
    return true
  false

proc focusControl*(name: string): bool =
  if webgui.webGuiActive(): return webgui.focusControl(name)
  let w = findWidget(name)
  if w != nil:
    discard SetFocus(w.hwnd)
    return true
  let win = findWindowInfo(name)
  if win != nil:
    discard SetFocus(win.hwnd)
    return true
  false

proc destroyControl*(name: string): bool =
  if webgui.webGuiActive(): return webgui.destroyControl(name)
  let w = findWidget(name)
  if w != nil:
    discard DestroyWindow(w.hwnd)
    gWidgets.del(name)
    gByHwnd.del(int(w.hwnd))
    return true
  let win = findWindowInfo(name)
  if win != nil:
    discard closeWindow(name)
    return true
  false

proc applyWindowState*(name, state: string): bool =
  if webgui.webGuiActive(): return webgui.windowState(name, state)
  let win = findWindowInfo(name)
  if win == nil: return false
  let cmd = case state
    of "maximize": SW_MAXIMIZE
    of "minimize": SW_MINIMIZE
    else: SW_RESTORE
  discard ShowWindow(win.hwnd, int32(cmd))
  true

# ---------------------------------------------------------------- timers
type
  TimerEntry = object
    ms: int
    repeat: bool
    body: NodeBody

var gTimers: Table[UINT_PTR, TimerEntry]
var gTimerNames: Table[string, UINT_PTR]
var gTimerIdCounter: UINT_PTR = 100

proc timerStart*(ms: int, name: string, repeat: bool, body: NodeBody): bool =
  ## schedule a handler body; works on the desktop (WM_TIMER) and in the
  ## browser (the page runs the timer and calls the handler back)
  if webgui.webGuiActive():
    return webgui.timerStart(ms, name, repeat, body)
  let win = currentOrMainWin()
  if win == nil or ms < 1: return false
  inc(gTimerIdCounter)
  let id = gTimerIdCounter
  gTimers[id] = TimerEntry(ms: ms, repeat: repeat, body: body)
  if name.len > 0: gTimerNames[name] = id
  discard SetTimer(win.hwnd, UINT(id), UINT(ms), nil)
  true

proc stopTimer*(name: string): bool =
  if webgui.webGuiActive(): return webgui.stopTimer(name)
  if not gTimerNames.hasKey(name): return false
  let id = gTimerNames[name]
  let win = currentOrMainWin()
  if win != nil:
    discard KillTimer(win.hwnd, UINT(id))
  gTimers.del(id)
  gTimerNames.del(name)
  true

proc fireTimer(wp: WPARAM) =
  ## called from the frame proc when a sepl timer fires
  if gTimers.hasKey(wp):
    let entry = gTimers[wp]
    if not entry.repeat:
      let win = currentOrMainWin()
      if win != nil: discard KillTimer(win.hwnd, UINT(wp))
      gTimers.del(wp)
      for n, id in gTimerNames:
        if id == wp:
          gTimerNames.del(n)
          break
    if seplRunBody != nil:
      seplRunBody(entry.body)

# ---------------------------------------------------------------- web bridge

proc webActive*(): bool = webgui.webGuiActive()

proc nameKnown*(name: string): bool =
  ## does any GUI object (control, window, layout, menu item, toolbar) use
  ## this name — in either backend
  if webgui.webGuiActive(): return webgui.webNameExists(name)
  findWidget(name) != nil or findWindowInfo(name) != nil or
  gLayouts.hasKey(name)

proc isToolbarName*(name: string): bool =
  if webgui.webGuiActive(): return webgui.webIsToolbar(name)
  gToolbars.hasKey(name)

proc requestCancelClose*() =
  if webgui.webGuiActive():
    webgui.requestCancelClose()
  else:
    gCancelCloseFlag = true

proc setClipboard*(text: string) =
  ## copy text to the system clipboard (Win32) or the browser (web mode)
  if webgui.webGuiActive():
    webgui.setClipboard(text)
    return
  when defined(windows):
    discard OpenClipboard(HWND(0))
    discard EmptyClipboard()
    let wide = newWideCString(text)
    let bytes = (wide.len + 1) * 2
    let h = GlobalAlloc(GMEM_MOVEABLE, UINT(bytes))
    if h != HANDLE(0):
      let p = GlobalLock(h)
      if p != nil:
        copyMem(p, unsafeAddr wide[0], bytes)
        discard GlobalUnlock(h)
        discard SetClipboardData(CF_UNICODETEXT, h)
    discard CloseClipboard()

proc bindWebBridge*() =
  ## give the web backend the callbacks it needs into the interpreter
  if webgui.webRunNodeBody != nil: return
  webgui.webRunNodeBody = proc(body: NodeBody) =
    if seplRunBody != nil: seplRunBody(body)
  webgui.webFireWidgetEvent = proc(widget, event: string) =
    fireHandlers(handlerKey(widget.toLowerAscii(), event.toLowerAscii()))
