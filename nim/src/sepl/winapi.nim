## Thin Win32 declarations for the SEPL GUI engine.
import winlean
export winlean.DWORD, winlean.WINBOOL, winlean.HDC, winlean.LONG,
       winlean.ULONG

type
  HWND* = distinct int
  HMENU* = distinct int
  HINSTANCE* = distinct int
  HICON* = distinct int
  HCURSOR* = distinct int
  HBRUSH* = distinct int
  HGDIOBJ* = distinct int
  HFONT* = distinct HGDIOBJ
  HBITMAP* = distinct HGDIOBJ
  HHOOK* = distinct int
  ATOM* = int16
  UINT* = int32
  WORD* = uint16
  WPARAM* = int
  LPARAM* = int
  LRESULT* = int
  COLORREF* = int32  # 0x00bbggrr
  LPCVOID* = pointer
  LPVOID* = pointer
  UINT_PTR* = int
  FARPROC* = pointer
  HTREEITEM* = distinct int
  HANDLE* = int


const
  CW_USEDEFAULT* = 0x80000000'i32
  INVALID_HANDLE_VALUE* = HANDLE(-1)

# Common control message ranges
const
  TV_FIRST* = 0x1100
  TVN_FIRST* = -400
  LVM_FIRST* = 0x1000
  LVN_FIRST* = -100

# Window styles
const
  WS_OVERLAPPED* = 0x00000000'i32
  WS_CHILD* = 0x40000000'i32
  WS_VISIBLE* = 0x10000000'i32
  WS_DISABLED* = 0x08000000'i32
  WS_CLIPSIBLINGS* = 0x04000000'i32
  WS_CLIPCHILDREN* = 0x02000000'i32
  WS_CAPTION* = 0x00C00000'i32
  WS_SYSMENU* = 0x00080000'i32
  WS_THICKFRAME* = 0x00040000'i32
  WS_MINIMIZEBOX* = 0x00020000'i32
  WS_MAXIMIZEBOX* = 0x00010000'i32
  WS_OVERLAPPEDWINDOW* = WS_OVERLAPPED or WS_CAPTION or WS_SYSMENU or
    WS_THICKFRAME or WS_MINIMIZEBOX or WS_MAXIMIZEBOX
  WS_TABSTOP* = 0x00010000'i32
  WS_GROUP* = 0x00020000'i32
  WS_VSCROLL* = 0x00200000'i32
  WS_HSCROLL* = 0x00100000'i32
  WS_BORDER* = 0x00800000'i32
  WS_POPUP* = 0x80000000'i32
  WS_EX_CLIENTEDGE* = 0x00000200'i32
  WS_EX_CONTROLPARENT* = 0x00010000'i32
  WS_EX_DLGMODALFRAME* = 0x00000001'i32

# Button styles
const
  BS_PUSHBUTTON* = 0x00000000'i32
  BS_DEFPUSHBUTTON* = 0x00000001'i32
  BS_CHECKBOX* = 0x00000002'i32
  BS_AUTOCHECKBOX* = 0x00000003'i32
  BS_OWNERDRAW* = 0x0000000B'i32
  BM_GETCHECK* = 0x00F0
  BM_SETCHECK* = 0x00F1
  BST_CHECKED* = 1

# Edit styles
const
  ES_LEFT* = 0x0000'i32
  ES_CENTER* = 0x0001'i32
  ES_RIGHT* = 0x0002'i32
  ES_MULTILINE* = 0x0004'i32
  ES_PASSWORD* = 0x0020'i32
  ES_AUTOHSCROLL* = 0x0080'i32
  ES_AUTOVSCROLL* = 0x0040'i32
  ES_READONLY* = 0x0800'i32
  ES_WANTRETURN* = 0x1000'i32
  ES_NOHIDESEL* = 0x0100'i32
  ES_NUMBER* = 0x2000'i32

# Static styles
const
  SS_LEFT* = 0x00000000'i32
  SS_CENTER* = 0x00000001'i32
  SS_RIGHT* = 0x00000002'i32
  SS_BITMAP* = 0x0000000E'i32
  SS_BLACKRECT* = 0x00000004'i32
  SS_ETCHEDHORZ* = 0x00000010'i32

# Combo
const
  CBS_DROPDOWNLIST* = 0x0003'i32
  CBS_HASSTRINGS* = 0x0200'i32

# Listbox
const
  LBS_NOTIFY* = 0x0001'i32
  LBS_SORT* = 0x0002'i32

# Scroll/trackbar etc
const
  TBS_HORZ* = 0x0000'i32
  TBS_AUTOTICKS* = 0x0001'i32
  UDS_SETBUDDYINT* = 0x0002'i32
  UDS_ALIGNRIGHT* = 0x0004'i32
  UDS_ARROWKEYS* = 0x0020'i32
  UDS_AUTOBUDDY* = 0x0010'i32
  PBS_SMOOTH* = 0x01'i32

# Tree/list view styles
const
  TVS_HASLINES* = 0x0004'i32
  TVS_LINESATROOT* = 0x0008'i32
  TVS_HASBUTTONS* = 0x0001'i32
  TVS_SHOWSELALWAYS* = 0x0020'i32
  LVS_REPORT* = 0x0001'i32
  LVS_SHOWSELALWAYS* = 0x0008'i32
  LVS_SINGLESEL* = 0x0004'i32
  LVS_NOCOLUMNHEADER* = 0x4000'i32

# Common control class names
const
  WC_TABCONTROL* = "SysTabControl32"
  WC_TREEVIEW* = "SysTreeView32"
  WC_LISTVIEW* = "SysListView32"
  WC_TRACKBAR* = "msctls_trackbar32"
  WC_UPDOWN* = "msctls_updown32"
  WC_PROGRESS* = "msctls_progress32"
  WC_STATUSBAR* = "msctls_statusbar32"
  WC_TOOLBAR* = "ToolbarWindow32"
  WC_HOTKEY* = "hotkey32"

# Messages
const
  WM_NULL* = 0x0000
  WM_CREATE* = 0x0001
  WM_DESTROY* = 0x0002
  WM_SIZE* = 0x0005
  WM_ACTIVATE* = 0x0006
  WM_SETFONT* = 0x0030
  WM_GETFONT* = 0x0031
  WM_CLOSE* = 0x0010
  WM_QUIT* = 0x0012
  WM_ERASEBKGND* = 0x0014
  WM_SHOWWINDOW* = 0x0018
  WM_SETREDRAW* = 0x000B
  WM_PAINT* = 0x000F
  WM_SETTEXT* = 0x000C
  WM_GETTEXT* = 0x000D
  WM_GETTEXTLENGTH* = 0x000E
  WM_KEYDOWN* = 0x0100
  WM_KEYUP* = 0x0101
  WM_CHAR* = 0x0102
  WM_COMMAND* = 0x0111
  WM_SYSCOMMAND* = 0x0112
  WM_TIMER* = 0x0113
  WM_CUT* = 0x0300
  WM_COPY* = 0x0301
  WM_PASTE* = 0x0302
  WM_CLEAR* = 0x0303
  WM_HSCROLL* = 0x0114
  WM_VSCROLL* = 0x0115
  WM_CTLCOLORMSGBOX* = 0x0132
  WM_CTLCOLOREDIT* = 0x0133
  WM_CTLCOLORLISTBOX* = 0x0134
  WM_CTLCOLORBTN* = 0x0135
  WM_CTLCOLORDLG* = 0x0136
  WM_CTLCOLORSCROLLBAR* = 0x0137
  WM_CTLCOLORSTATIC* = 0x0138
  WM_MOUSEMOVE* = 0x0200
  WM_LBUTTONDOWN* = 0x0201
  WM_DRAWITEM* = 0x002B
  WM_MEASUREITEM* = 0x002C
  WM_DELETEITEM* = 0x002D
  WM_NOTIFY* = 0x004E
  WM_USER* = 0x0400
  WM_APP* = 0x8000

# Edit control messages
const
  EM_SETSEL* = 0x00B1
  EM_REPLACESEL* = 0x00C2
  EM_GETSEL* = 0x00B0
  EM_SETREADONLY* = 0x00CF
  EM_SCROLLCARET* = 0x00B7
  EM_LINEFROMCHAR* = 0x00C9
  EM_LINEINDEX* = 0x00BB
  EM_LINELENGTH* = 0x00C1
  EM_SETMODIFY* = 0x00B9
  EM_GETMODIFY* = 0x00B8
  EM_LIMITTEXT* = 0x00C5
  EM_UNDO* = 0x00C7
  EM_CANUNDO* = 0x00C6
  EM_SETEVENTMASK* = 0x0445
  EM_EXGETSEL* = WM_USER + 52
  EM_EXSETSEL* = WM_USER + 55
  EM_FINDTEXTW* = WM_USER + 56
  EM_SETBKGNDCOLOR* = WM_USER + 67
  EN_SETFOCUS* = 0x0100
  EN_KILLFOCUS* = 0x0200
  EN_CHANGE* = 0x0300
  EN_UPDATE* = 0x0400
  EN_ERRSPACE* = 0x0500
  EN_MAXTEXT* = 0x0501
  EN_HSCROLL* = 0x0601
  EN_VSCROLL* = 0x0602

# Combo / listbox messages
const
  CB_ADDSTRING* = 0x0143
  CB_SETCURSEL* = 0x014E
  CB_GETCURSEL* = 0x0147
  CB_RESETCONTENT* = 0x014B
  CB_GETLBTEXT* = 0x0148
  CB_GETLBTEXTLEN* = 0x0149
  CB_SELECTSTRING* = 0x014D
  CBN_SELCHANGE* = 1
  LB_ADDSTRING* = 0x0180
  LB_INSERTSTRING* = 0x0181
  LB_DELETESTRING* = 0x0182
  LB_RESETCONTENT* = 0x0184
  LB_SETCURSEL* = 0x0186
  LB_GETCURSEL* = 0x0188
  LB_GETTEXT* = 0x0189
  LB_GETTEXTLEN* = 0x018A
  LB_GETCOUNT* = 0x018B
  LB_SETHORIZONTALEXTENT* = 0x0194
  LB_SETITEMHEIGHT* = 0x01A0
  LBN_SELCHANGE* = 1
  LBN_DBLCLK* = 2

# Button notifications
const
  BN_CLICKED* = 0

# Static messages
const STM_SETIMAGE* = 0x0172
const IMAGE_BITMAP* = 0

# Progress messages
const
  PBM_SETRANGE32* = WM_USER + 6
  PBM_SETPOS* = WM_USER + 2
  PBM_GETPOS* = WM_USER + 8

# Trackbar messages
const
  TBM_SETRANGE* = WM_USER + 6
  TBM_SETPOS* = WM_USER + 5
  TBM_GETPOS* = WM_USER
  TB_THUMBTRACK* = 4
  TB_ENDTRACK* = 8
  TB_LINEUP* = 0
  TB_LINEDOWN* = 1

# Updown messages
const
  UDM_SETBUDDY* = WM_USER + 105
  UDM_SETRANGE32* = WM_USER + 111
  UDM_SETPOS32* = WM_USER + 113
  UDM_GETPOS32* = WM_USER + 114
  UDN_DELTAPOS* = -722'i32

# Statusbar messages
const
  SB_SETTEXTW* = WM_USER + 11
  SB_SETPARTS* = WM_USER + 4
  SB_SETBKCOLOR* = WM_USER + 20

# Toolbar messages
const
  TB_BUTTONSTRUCTSIZE* = WM_USER + 30
  TB_ADDSTRINGW* = WM_USER + 77
  TB_ADDBUTTONSW* = WM_USER + 68
  TB_INSERTBUTTONW* = WM_USER + 67
  TB_ADDSTRING* = WM_USER + 28
  TB_AUTOSIZE* = WM_USER + 33
  TB_SETBUTTONSIZE* = WM_USER + 31
  TB_GETBUTTONSIZE* = WM_USER + 58
  TBSTYLE_FLAT* = 0x0800'i32
  TBSTYLE_LIST* = 0x1000'i32
  TBSTYLE_TOOLTIPS* = 0x0100'i32
  BTNS_BUTTON* = 0x0001
  BTNS_SEP* = 0x0004
  TBSTATE_ENABLED* = 4

# Tab control messages
const
  TCM_INSERTITEMW* = 0x133E
  TCM_SETITEMW* = 0x133D
  TCM_GETCURSEL* = 0x130B
  TCM_SETCURSEL* = 0x130C
  TCM_ADJUSTRECT* = 0x132C
  TCM_GETITEMRECT* = 0x130A
  TCM_DELETEITEM* = 0x1308
  TCM_GETITEMCOUNT* = 0x1304
  TCIF_TEXT* = 1
  TCN_SELCHANGE* = -551'i32
  TCN_SELCHANGING* = -552'i32

# Tree view messages
const
  TVM_INSERTITEMW* = TV_FIRST + 50
  TVM_GETSEL* = TV_FIRST + 11
  TVM_SELECTITEM* = TV_FIRST + 11
  TVM_GETITEMW* = TV_FIRST + 62
  TVM_DELETEITEM* = TV_FIRST + 1
  TVN_SELCHANGEDW* = TVN_FIRST - 2
  TVIF_TEXT* = 1
  TVIF_PARAM* = 4
  TVI_ROOT* = HTREEITEM(0xFFFF0000)
  TVI_LAST* = HTREEITEM(0xFFFF0002)

# List view messages
const
  LVM_INSERTCOLUMNW* = LVM_FIRST + 97
  LVM_INSERTITEMW* = LVM_FIRST + 77
  LVM_SETITEMW* = LVM_FIRST + 76
  LVM_DELETEALLITEMS* = LVM_FIRST + 9
  LVM_GETITEMW* = LVM_FIRST + 75
  LVM_GETNEXTITEM* = LVM_FIRST + 12
  LVM_SETCOLUMNWIDTH* = LVM_FIRST + 30
  LVN_ITEMCHANGED* = LVN_FIRST - 1
  LVIF_TEXT* = 1
  LVIF_PARAM* = 4
  LVCF_WIDTH* = 2
  LVCF_TEXT* = 4
  LVCF_FMT* = 1
  LVCFMT_LEFT* = 0
  LVNI_SELECTED* = 8
  LV_ITEMCHANGED_SEL* = 1

# GetOpenFileName
const OFN_OVERWRITEPROMPT* = 0x00000002'i32
const OFN_FILEMUSTEXIST* = 0x00001000'i32

# MessageBox
const
  MB_OK* = 0x00000000
  MB_OKCANCEL* = 0x00000001
  MB_YESNOCANCEL* = 0x00000003
  MB_YESNO* = 0x00000004
  MB_RETRYCANCEL* = 0x00000005
  MB_ICONERROR* = 0x00000010
  MB_ICONQUESTION* = 0x00000020
  MB_ICONWARNING* = 0x00000030
  MB_ICONINFORMATION* = 0x00000040
  IDOK* = 1
  IDCANCEL* = 2
  IDYES* = 6
  IDNO* = 7
  IDRETRY* = 4

# ShowWindow
const SW_SHOW* = 5
const SW_HIDE* = 0

# GetSystemMetrics
const
  SM_CXSCREEN* = 0
  SM_CYSCREEN* = 1

# SetWindowPos flags
const
  SWP_NOMOVE* = 0x0002
  SWP_NOSIZE* = 0x0001
  SWP_NOZORDER* = 0x0004
  SWP_NOACTIVATE* = 0x0010

type
  POINT* = object
    x*, y*: int32

  RECT* = object
    left*, top*, right*, bottom*: int32

  MSG* = object
    hwnd*: HWND
    message*: UINT
    wParam*: WPARAM
    lParam*: LPARAM
    time*: DWORD
    pt*: POINT

  WNDCLASSW* = object
    style*: UINT
    lpfnWndProc*: pointer
    cbClsExtra*: int32
    cbWndExtra*: int32
    hInstance*: HINSTANCE
    hIcon*: HICON
    hCursor*: HCURSOR
    hbrBackground*: HBRUSH
    lpszMenuName*: WideCString
    lpszClassName*: WideCString

  NMHDR* = object
    hwndFrom*: HWND
    idFrom*: int          # UINT_PTR: 8 bytes on win64
    code*: UINT

  DRAWITEMSTRUCT* = object
    ctlType*: UINT
    ctlID*: UINT
    itemID*: UINT
    itemAction*: UINT
    itemState*: UINT
    hwndItem*: HWND
    hdc*: HDC
    rcItem*: RECT
    itemData*: LPARAM

  NMHDRUPDOWN* = object
    hdr*: NMHDR
    iDelta*: int32
    iPos*: int32

  TVITEMW* = object
    mask*: UINT
    hItem*: HANDLE
    state*: UINT
    stateMask*: UINT
    pszText*: WideCString
    cchTextMax*: int32
    iImage*: int32
    iSelectedImage*: int32
    cChildren*: int32
    lParam*: LPARAM

  TVINSERTSTRUCTW* = object
    hParent*: HANDLE
    hInsertAfter*: HANDLE
    item*: TVITEMW

  LVCOLUMNW* = object
    mask*: UINT
    fmt*: int32
    cx*: int32
    pszText*: WideCString
    cchTextMax*: int32
    iSubItem*: int32
    iImage*: int32
    iOrder*: int32
    cxMin*: int32
    cxDefault*: int32
    cxIdeal*: int32

  LVITEMW* = object
    mask*: UINT
    iItem*: int32
    iSubItem*: int32
    state*: UINT
    stateMask*: UINT
    pszText*: WideCString
    cchTextMax*: int32
    iImage*: int32
    lParam*: LPARAM
    iIndent*: int32
    iGroupId*: int32
    cColumns*: UINT
    puColumns*: pointer

  TBBUTTON* = object
    iBitmap*: int32
    idCommand*: int32
    fsState*: uint8
    fsStyle*: uint8
    bReserved*: array[2, uint8]
    dwData*: LPVOID
    iString*: int

  CHOOSECOLORPARAMS* = object
    lStructSize*: DWORD
    hwndOwner*: HWND
    hInstance*: HWND
    rgbResult*: COLORREF
    lpCustColors*: ptr array[16, COLORREF]
    Flags*: DWORD
    lCustData*: LPARAM
    lpfnHook*: pointer
    lpTemplateName*: WideCString

  OPENFILENAMEW* = object
    lStructSize*: DWORD
    hwndOwner*: HWND
    hInstance*: HINSTANCE
    lpstrFilter*: WideCString
    lpstrCustomFilter*: WideCString
    nMaxCustFilter*: DWORD
    nFilterIndex*: DWORD
    lpstrFile*: WideCString
    nMaxFile*: DWORD
    lpstrFileTitle*: WideCString
    nMaxFileTitle*: DWORD
    lpstrInitialDir*: WideCString
    lpstrTitle*: WideCString
    Flags*: DWORD
    nFileOffset*: WORD
    nFileExtension*: WORD
    lpstrDefExt*: WideCString
    lCustData*: LPARAM
    lpfnHook*: pointer
    lpTemplateName*: WideCString
    pvReserved*: pointer
    dwReserved*: DWORD
    FlagsEx*: DWORD

  BROWSEINFOW* = object
    hwndOwner*: HWND
    pidlRoot*: pointer
    pszDisplayName*: WideCString
    lpszTitle*: WideCString
    ulFlags*: UINT
    lpfn*: pointer
    lParam*: LPARAM
    iImage*: int32

  TCITEMW* = object
    mask*: UINT
    dwState*: DWORD
    dwStateMask*: DWORD
    pszText*: WideCString
    cchTextMax*: int32
    iImage*: int32
    lParam*: LPARAM

  ACCEL* = object
    fVirt*: uint8
    key*: uint16
    cmd*: uint16

  PAINTSTRUCT* = object
    hdc*: HDC
    fErase*: WINBOOL
    rcPaint*: RECT
    fRestore*: WINBOOL
    fIncUpdate*: WINBOOL
    rgbReserved*: array[32, byte]

  LOGBRUSH* = object
    lbStyle*: UINT
    lbColor*: COLORREF
    lbHatch*: LPVOID

when defined(windows):
  proc RegisterClassW*(c: var WNDCLASSW): ATOM {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DefWindowProcW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc CreateWindowExW*(ex: DWORD, cls, name: WideCString, style: DWORD, x, y, w, h: int32,
                        parent: HWND, menu: HMENU, inst: HINSTANCE, param: LPVOID): HWND
    {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DestroyWindow*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc ShowWindow*(h: HWND, cmd: int32): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc UpdateWindow*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc InvalidateRect*(h: HWND, r: ptr RECT, erase: WINBOOL): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetMessageW*(m: ptr MSG, h: HWND, lo, hi: UINT): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc TranslateMessage*(m: ptr MSG): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DispatchMessageW*(m: ptr MSG): LRESULT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc CreateAcceleratorTableW*(a: ptr ACCEL, n: int32): HANDLE {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DestroyAcceleratorTable*(a: HANDLE): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc TranslateAcceleratorW*(h: HWND, t: HANDLE, m: ptr MSG): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc PostQuitMessage*(code: int32) {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc PostMessageW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SendMessageW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetWindowTextW*(h: HWND, s: WideCString): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetWindowTextW*(h: HWND, buf: WideCString, max: int32): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetWindowTextLengthW*(h: HWND): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc MoveWindow*(h: HWND, x, y, cw, ch: int32, repaint: WINBOOL): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetWindowPos*(h: HWND, after: HWND, x, y, cw, ch: int32, flags: UINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetClientRect*(h: HWND, r: ptr RECT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetWindowRect*(h: HWND, r: ptr RECT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc ScreenToClient*(h: HWND, p: ptr POINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc ClientToScreen*(h: HWND, p: ptr POINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc IsWindowVisible*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc IsWindow*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetFocus*(h: HWND): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetFocus*(): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetParent*(h: HWND): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetParent*(child, parent: HWND): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc MessageBoxW*(owner: HWND, text, caption: WideCString, flags: UINT): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetSystemMetrics*(i: int32): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc LoadCursorW*(inst: HINSTANCE, name: int): HCURSOR {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc LoadImageW*(inst: HINSTANCE, name: WideCString, typ: UINT, cx, cy: int32, flags: UINT): HANDLE
    {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetDC*(h: HWND): HDC {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc ReleaseDC*(h: HWND, dc: HDC): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc BeginPaint*(h: HWND, ps: ptr PAINTSTRUCT): HDC {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc EndPaint*(h: HWND, ps: ptr PAINTSTRUCT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc FillRect*(dc: HDC, r: ptr RECT, brush: HBRUSH): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetTimer*(h: HWND, id: UINT, ms: UINT, fn: pointer): UINT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc KillTimer*(h: HWND, id: UINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetWindowLongPtrW*(h: HWND, i: int32): LPARAM {.importc: "GetWindowLongPtrW", dynlib: "user32", stdcall.}
when defined(windows):
  proc SetWindowLongPtrW*(h: HWND, i: int32, v: LPARAM): LPARAM {.importc: "SetWindowLongPtrW", dynlib: "user32", stdcall.}
when defined(windows):
  proc CallWindowProcW*(prev: LPARAM, h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT
    {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc CreateMenu*(): HMENU {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc CreatePopupMenu*(): HMENU {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc AppendMenuW*(m: HMENU, flags: UINT, id: UINT, s: WideCString): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc CheckMenuItem*(m: HMENU, id: UINT, flags: UINT): DWORD {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc EnableMenuItem*(m: HMENU, id: UINT, flags: UINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetMenuState*(m: HMENU, id: UINT, flags: UINT): UINT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetMenuItemCount*(m: HMENU): int32 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetMenuItemID*(m: HMENU, pos: int32): UINT {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DeleteMenu*(m: HMENU, uPosition: UINT, flags: UINT): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetMenu*(h: HWND, m: HMENU): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DrawMenuBar*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetSubMenu*(m: HMENU, pos: int32): HMENU {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc DestroyMenu*(m: HMENU): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetDlgItem*(h: HWND, id: int32): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc EndDialog*(h: HWND, code: LPARAM): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc EnableWindow*(h: HWND, e: WINBOOL): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetForegroundWindow*(h: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc SetActiveWindow*(h: HWND): HWND {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetKeyState*(k: int32): int16 {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetWindowRect2*(h: HWND, r: ptr RECT): WINBOOL {.importc: "GetWindowRect", dynlib: "user32", stdcall.}
when defined(windows):
  proc AdjustWindowRectEx*(r: ptr RECT, style: DWORD, menu: WINBOOL, ex: DWORD): WINBOOL
    {.importc, dynlib: "user32", stdcall.}
when defined(windows):
  proc GetClassNameW2*(h: HWND, buf: WideCString, max: int32): int32
    {.importc: "GetClassNameW", dynlib: "user32", stdcall.}

const GWLP_WNDPROC* = -4
const GWL_ID* = -12
const GWL_STYLE* = -16
const MF_POPUP* = 0x10
const MF_STRING* = 0x0
const MF_SEPARATOR* = 0x800
const MF_CHECKED* = 0x8
const MF_UNCHECKED* = 0x0
const MF_ENABLED* = 0x0
const MF_GRAYED* = 0x1
const MF_BYCOMMAND* = 0x0
const MF_BYPOSITION* = 0x400

when defined(windows):
  proc GetModuleHandleW*(name: WideCString): HINSTANCE {.importc, dynlib: "kernel32", stdcall.}
when defined(windows):
  proc LoadLibraryW*(name: WideCString): HINSTANCE {.importc, dynlib: "kernel32", stdcall.}
when defined(windows):
  proc GetProcAddress*(lib: HINSTANCE, name: cstring): pointer {.importc, dynlib: "kernel32", stdcall.}
when defined(windows):
  proc MulDiv*(a, b, c: int32): int32 {.importc, dynlib: "kernel32", stdcall.}
when defined(windows):
  proc GetDeviceCaps*(dc: HDC, index: int32): int32 {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc SetProcessDPIAware*(): WINBOOL {.importc, dynlib: "user32", stdcall.}

const
  LOGPIXELSX* = 88
  LOGPIXELSY* = 90
  WM_DPICHANGED* = 0x02E0

type
  BITMAP* = object
    bmType*: int32
    bmWidth*: int32
    bmHeight*: int32
    bmWidthBytes*: int32
    bmPlanes*: int16
    bmBitsPixel*: int16
    bmBits*: pointer

when defined(windows):
  proc GetObjectW*(h: HANDLE, c: int32, pv: pointer): int32 {.importc, dynlib: "gdi32", stdcall.}

# GDI
when defined(windows):
  proc GetStockObject*(i: int32): HGDIOBJ {.importc, dynlib: "gdi32", stdcall.}
const NULL_BRUSH* = 5
const DEFAULT_GUI_FONT* = 17
when defined(windows):
  proc CreateSolidBrush*(c: COLORREF): HBRUSH {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc DeleteObject*(o: HGDIOBJ): WINBOOL {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc SetTextColor*(dc: HDC, c: COLORREF): COLORREF {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc SetBkColor*(dc: HDC, c: COLORREF): COLORREF {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc SetBkMode*(dc: HDC, m: int32): int32 {.importc, dynlib: "gdi32", stdcall.}
const TRANSPARENT* = 1
when defined(windows):
  proc CreateFontW*(h: int32, w: int32, esc: int32, ori: int32, weight: int32,
                    italic: DWORD, underline: DWORD, strike: DWORD, charset: DWORD,
                    outprec: DWORD, clip: DWORD, quality: DWORD, pitch: DWORD,
                    face: WideCString): HFONT {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc SelectObject*(dc: HDC, o: HGDIOBJ): HGDIOBJ {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc DeleteDC*(dc: HDC): WINBOOL {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc CreateCompatibleDC*(dc: HDC): HDC {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc CreateCompatibleBitmap*(dc: HDC, w, h: int32): HBITMAP {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc BitBlt*(dst: HDC, dx, dy, dw, dh: int32, src: HDC, sx, sy: int32, rop: DWORD): WINBOOL
    {.importc, dynlib: "gdi32", stdcall.}
const SRCCOPY* = 0x00CC0020
when defined(windows):
  proc GetDIBits*(dc: HDC, bmp: HBITMAP, start, lines: UINT, bits: LPVOID, bi: LPVOID, usage: UINT): int32
    {.importc, dynlib: "gdi32", stdcall.}
const DIB_RGB_COLORS* = 0
when defined(windows):
  proc TextOutW*(dc: HDC, x, y: int32, s: WideCString, n: int32): WINBOOL {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc DrawTextW*(dc: HDC, s: WideCString, n: int32, r: ptr RECT, flags: UINT): int32
    {.importc, dynlib: "user32", stdcall.}
const
  DT_CENTER* = 0x1
  DT_VCENTER* = 0x4
  DT_SINGLELINE* = 0x20
  DT_LEFT* = 0x0
  DT_RIGHT* = 0x2
when defined(windows):
  proc GetTextExtentPoint32W*(dc: HDC, s: WideCString, n: int32, sz: ptr POINT): WINBOOL
    {.importc, dynlib: "gdi32", stdcall.}
when defined(windows):
  proc PatBlt*(dc: HDC, x, y, w, h: int32, rop: DWORD): WINBOOL {.importc, dynlib: "gdi32", stdcall.}
const WHITENESS* = 0x00FF0062

# Common controls
when defined(windows):
  proc InitCommonControls*() {.importc, dynlib: "comctl32", stdcall.}
type
  ICCSEX* = object
    dwSize*: DWORD
    dwICC*: DWORD
when defined(windows):
  proc InitCommonControlsEx*(i: ptr ICCSEX): WINBOOL
    {.importc, dynlib: "comctl32", stdcall.}
const
  ICC_STANDARD_CLASSES* = 0x00004000
  ICC_BAR_CLASSES* = 0x00000004
  ICC_UPDOWN_CLASS* = 0x00000010
  ICC_TAB_CLASSES* = 0x00000008
  ICC_LISTVIEW_CLASSES* = 0x00000001
  ICC_TREEVIEW_CLASSES* = 0x00000002

# Comdlg32
when defined(windows):
  proc GetOpenFileNameW*(o: ptr OPENFILENAMEW): WINBOOL {.importc, dynlib: "comdlg32", stdcall.}
when defined(windows):
  proc GetSaveFileNameW*(o: ptr OPENFILENAMEW): WINBOOL {.importc, dynlib: "comdlg32", stdcall.}
when defined(windows):
  proc ChooseColorW*(c: ptr CHOOSECOLORPARAMS): WINBOOL {.importc, dynlib: "comdlg32", stdcall.}

# Shell32
when defined(windows):
  proc SHBrowseForFolderW*(b: ptr BROWSEINFOW): pointer {.importc, dynlib: "shell32", stdcall.}
when defined(windows):
  proc SHGetPathFromIDListW*(pidl: pointer, path: WideCString): WINBOOL {.importc, dynlib: "shell32", stdcall.}
when defined(windows):
  proc CoTaskMemFree*(p: pointer) {.importc, dynlib: "ole32", stdcall.}

# Uxtheme (to give buttons/panels a flat modern look is out of scope; unused)

when defined(windows):
  proc GetLastError*(): DWORD {.importc, dynlib: "kernel32", stdcall.}

proc LOWORD*(l: LPARAM): int32 = int32(l and 0xFFFF)
proc HIWORD*(l: LPARAM): int32 = int32((l shr 16) and 0xFFFF)

proc rgb*(r, g, b: int): COLORREF = COLORREF(r or (g shl 8) or (b shl 16))

proc hRed*(c: COLORREF): int = int(c) and 0xFF
proc hGreen*(c: COLORREF): int = (int(c) shr 8) and 0xFF
proc hBlue*(c: COLORREF): int = (int(c) shr 16) and 0xFF

# distinct-type comparisons against integer literals
proc `==`*(a, b: HFONT): bool = int(a) == int(b)
proc `==`*(a: HFONT, b: int): bool = int(a) == b
proc `==`*(a, b: HWND): bool = int(a) == int(b)
proc `==`*(a: HWND, b: int): bool = int(a) == b
proc `==`*(a, b: HMENU): bool = int(a) == int(b)
proc `==`*(a: HMENU, b: int): bool = int(a) == b
proc `==`*(a, b: HBRUSH): bool = int(a) == int(b)
proc `==`*(a: HBRUSH, b: int): bool = int(a) == b
proc `==`*(a, b: HCURSOR): bool = int(a) == int(b)
proc `==`*(a, b: HICON): bool = int(a) == int(b)
proc `==`*(a, b: HGDIOBJ): bool = int(a) == int(b)
proc `==`*(a: HGDIOBJ, b: int): bool = int(a) == b
proc `==`*(a, b: HBITMAP): bool = int(a) == int(b)


# ----------------------------------------------------------------
# non-windows stubs: GUI statements are gated at runtime, so these
# are never called — they exist only so the file links

when not defined(windows):
  proc RegisterClassW*(c: var WNDCLASSW): ATOM =
    default(ATOM)
when not defined(windows):
  proc DefWindowProcW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT =
    default(LRESULT)
when not defined(windows):
  proc DestroyWindow*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc ShowWindow*(h: HWND, cmd: int32): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc UpdateWindow*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc InvalidateRect*(h: HWND, r: ptr RECT, erase: WINBOOL): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetMessageW*(m: ptr MSG, h: HWND, lo, hi: UINT): int32 =
    default(int32)
when not defined(windows):
  proc TranslateMessage*(m: ptr MSG): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc DispatchMessageW*(m: ptr MSG): LRESULT =
    default(LRESULT)
when not defined(windows):
  proc CreateAcceleratorTableW*(a: ptr ACCEL, n: int32): HANDLE =
    default(HANDLE)
when not defined(windows):
  proc DestroyAcceleratorTable*(a: HANDLE): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc TranslateAcceleratorW*(h: HWND, t: HANDLE, m: ptr MSG): int32 =
    default(int32)
when not defined(windows):
  proc PostQuitMessage*(code: int32) =
    discard
when not defined(windows):
  proc PostMessageW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SendMessageW*(h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT =
    default(LRESULT)
when not defined(windows):
  proc SetWindowTextW*(h: HWND, s: WideCString): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetWindowTextW*(h: HWND, buf: WideCString, max: int32): int32 =
    default(int32)
when not defined(windows):
  proc GetWindowTextLengthW*(h: HWND): int32 =
    default(int32)
when not defined(windows):
  proc MoveWindow*(h: HWND, x, y, cw, ch: int32, repaint: WINBOOL): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetWindowPos*(h: HWND, after: HWND, x, y, cw, ch: int32, flags: UINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetClientRect*(h: HWND, r: ptr RECT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetWindowRect*(h: HWND, r: ptr RECT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc ScreenToClient*(h: HWND, p: ptr POINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc ClientToScreen*(h: HWND, p: ptr POINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc IsWindowVisible*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc IsWindow*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetFocus*(h: HWND): HWND =
    default(HWND)
when not defined(windows):
  proc GetFocus*(): HWND =
    default(HWND)
when not defined(windows):
  proc GetParent*(h: HWND): HWND =
    default(HWND)
when not defined(windows):
  proc SetParent*(child, parent: HWND): HWND =
    default(HWND)
when not defined(windows):
  proc MessageBoxW*(owner: HWND, text, caption: WideCString, flags: UINT): int32 =
    default(int32)
when not defined(windows):
  proc GetSystemMetrics*(i: int32): int32 =
    default(int32)
when not defined(windows):
  proc LoadCursorW*(inst: HINSTANCE, name: int): HCURSOR =
    default(HCURSOR)
when not defined(windows):
  proc GetDC*(h: HWND): HDC =
    default(HDC)
when not defined(windows):
  proc ReleaseDC*(h: HWND, dc: HDC): int32 =
    default(int32)
when not defined(windows):
  proc BeginPaint*(h: HWND, ps: ptr PAINTSTRUCT): HDC =
    default(HDC)
when not defined(windows):
  proc EndPaint*(h: HWND, ps: ptr PAINTSTRUCT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc FillRect*(dc: HDC, r: ptr RECT, brush: HBRUSH): int32 =
    default(int32)
when not defined(windows):
  proc SetTimer*(h: HWND, id: UINT, ms: UINT, fn: pointer): UINT =
    default(UINT)
when not defined(windows):
  proc KillTimer*(h: HWND, id: UINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetWindowLongPtrW*(h: HWND, i: int32): LPARAM =
    default(LPARAM)
when not defined(windows):
  proc SetWindowLongPtrW*(h: HWND, i: int32, v: LPARAM): LPARAM =
    default(LPARAM)
when not defined(windows):
  proc CreateMenu*(): HMENU =
    default(HMENU)
when not defined(windows):
  proc CreatePopupMenu*(): HMENU =
    default(HMENU)
when not defined(windows):
  proc AppendMenuW*(m: HMENU, flags: UINT, id: UINT, s: WideCString): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc CheckMenuItem*(m: HMENU, id: UINT, flags: UINT): DWORD =
    default(DWORD)
when not defined(windows):
  proc EnableMenuItem*(m: HMENU, id: UINT, flags: UINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetMenuState*(m: HMENU, id: UINT, flags: UINT): UINT =
    default(UINT)
when not defined(windows):
  proc GetMenuItemCount*(m: HMENU): int32 =
    default(int32)
when not defined(windows):
  proc GetMenuItemID*(m: HMENU, pos: int32): UINT =
    default(UINT)
when not defined(windows):
  proc DeleteMenu*(m: HMENU, uPosition: UINT, flags: UINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetMenu*(h: HWND, m: HMENU): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc DrawMenuBar*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetSubMenu*(m: HMENU, pos: int32): HMENU =
    default(HMENU)
when not defined(windows):
  proc DestroyMenu*(m: HMENU): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetDlgItem*(h: HWND, id: int32): HWND =
    default(HWND)
when not defined(windows):
  proc EndDialog*(h: HWND, code: LPARAM): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc EnableWindow*(h: HWND, e: WINBOOL): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetForegroundWindow*(h: HWND): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetActiveWindow*(h: HWND): HWND =
    default(HWND)
when not defined(windows):
  proc GetKeyState*(k: int32): int16 =
    default(int16)
when not defined(windows):
  proc GetWindowRect2*(h: HWND, r: ptr RECT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetModuleHandleW*(name: WideCString): HINSTANCE =
    default(HINSTANCE)
when not defined(windows):
  proc LoadLibraryW*(name: WideCString): HINSTANCE =
    default(HINSTANCE)
when not defined(windows):
  proc GetProcAddress*(lib: HINSTANCE, name: cstring): pointer =
    default(pointer)
when not defined(windows):
  proc MulDiv*(a, b, c: int32): int32 =
    default(int32)
when not defined(windows):
  proc GetDeviceCaps*(dc: HDC, index: int32): int32 =
    default(int32)
when not defined(windows):
  proc SetProcessDPIAware*(): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetObjectW*(h: HANDLE, c: int32, pv: pointer): int32 =
    default(int32)
when not defined(windows):
  proc GetStockObject*(i: int32): HGDIOBJ =
    default(HGDIOBJ)
when not defined(windows):
  proc CreateSolidBrush*(c: COLORREF): HBRUSH =
    default(HBRUSH)
when not defined(windows):
  proc DeleteObject*(o: HGDIOBJ): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SetTextColor*(dc: HDC, c: COLORREF): COLORREF =
    default(COLORREF)
when not defined(windows):
  proc SetBkColor*(dc: HDC, c: COLORREF): COLORREF =
    default(COLORREF)
when not defined(windows):
  proc SetBkMode*(dc: HDC, m: int32): int32 =
    default(int32)
when not defined(windows):
  proc SelectObject*(dc: HDC, o: HGDIOBJ): HGDIOBJ =
    default(HGDIOBJ)
when not defined(windows):
  proc DeleteDC*(dc: HDC): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc CreateCompatibleDC*(dc: HDC): HDC =
    default(HDC)
when not defined(windows):
  proc CreateCompatibleBitmap*(dc: HDC, w, h: int32): HBITMAP =
    default(HBITMAP)
when not defined(windows):
  proc TextOutW*(dc: HDC, x, y: int32, s: WideCString, n: int32): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc PatBlt*(dc: HDC, x, y, w, h: int32, rop: DWORD): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc InitCommonControls*() =
    discard
when not defined(windows):
  proc GetOpenFileNameW*(o: ptr OPENFILENAMEW): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetSaveFileNameW*(o: ptr OPENFILENAMEW): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc ChooseColorW*(c: ptr CHOOSECOLORPARAMS): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc SHBrowseForFolderW*(b: ptr BROWSEINFOW): pointer =
    default(pointer)
when not defined(windows):
  proc SHGetPathFromIDListW*(pidl: pointer, path: WideCString): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc CoTaskMemFree*(p: pointer) =
    discard
when not defined(windows):
  proc GetLastError*(): DWORD =
    default(DWORD)


# ----------------------------------------------------------------
# non-windows stubs: GUI statements are gated at runtime, so these
# are never called — they exist only so the file links

when not defined(windows):
  proc CreateWindowExW*(ex: DWORD, cls, name: WideCString, style: DWORD, x, y, w, h: int32, parent: HWND, menu: HMENU, inst: HINSTANCE, param: LPVOID): HWND =
    default(HWND)
when not defined(windows):
  proc LoadImageW*(inst: HINSTANCE, name: WideCString, typ: UINT, cx, cy: int32, flags: UINT): HANDLE =
    default(HANDLE)
when not defined(windows):
  proc CallWindowProcW*(prev: LPARAM, h: HWND, m: UINT, wp: WPARAM, lp: LPARAM): LRESULT =
    default(LRESULT)
when not defined(windows):
  proc AdjustWindowRectEx*(r: ptr RECT, style: DWORD, menu: WINBOOL, ex: DWORD): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetClassNameW2*(h: HWND, buf: WideCString, max: int32): int32 =
    default(int32)
when not defined(windows):
  proc CreateFontW*(h: int32, w: int32, esc: int32, ori: int32, weight: int32, italic: DWORD, underline: DWORD, strike: DWORD, charset: DWORD, outprec: DWORD, clip: DWORD, quality: DWORD, pitch: DWORD, face: WideCString): HFONT =
    default(HFONT)
when not defined(windows):
  proc BitBlt*(dst: HDC, dx, dy, dw, dh: int32, src: HDC, sx, sy: int32, rop: DWORD): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc GetDIBits*(dc: HDC, bmp: HBITMAP, start, lines: UINT, bits: LPVOID, bi: LPVOID, usage: UINT): int32 =
    default(int32)
when not defined(windows):
  proc DrawTextW*(dc: HDC, s: WideCString, n: int32, r: ptr RECT, flags: UINT): int32 =
    default(int32)
when not defined(windows):
  proc GetTextExtentPoint32W*(dc: HDC, s: WideCString, n: int32, sz: ptr POINT): WINBOOL =
    default(WINBOOL)
when not defined(windows):
  proc InitCommonControlsEx*(i: ptr ICCSEX): WINBOOL =
    default(WINBOOL)

# ---------------------------------------------------------------- clipboard
const
  GMEM_MOVEABLE* = 0x0002
  CF_UNICODETEXT* = 13

when defined(windows):
  proc OpenClipboard*(owner: HWND): WINBOOL {.importc, dynlib: "user32", stdcall.}
  proc CloseClipboard*(): WINBOOL {.importc, dynlib: "user32", stdcall.}
  proc EmptyClipboard*(): WINBOOL {.importc, dynlib: "user32", stdcall.}
  proc SetClipboardData*(fmt: UINT, mem: HANDLE): HANDLE {.importc, dynlib: "user32", stdcall.}
  proc GlobalAlloc*(flags: UINT, bytes: int): HANDLE {.importc, dynlib: "kernel32", stdcall.}
  proc GlobalLock*(mem: HANDLE): LPVOID {.importc, dynlib: "kernel32", stdcall.}
  proc GlobalUnlock*(mem: HANDLE): WINBOOL {.importc, dynlib: "kernel32", stdcall.}
when not defined(windows):
  proc OpenClipboard*(owner: HWND): WINBOOL = default(WINBOOL)
  proc CloseClipboard*(): WINBOOL = default(WINBOOL)
  proc EmptyClipboard*(): WINBOOL = default(WINBOOL)
  proc SetClipboardData*(fmt: UINT, mem: HANDLE): HANDLE = default(HANDLE)
  proc GlobalAlloc*(flags: UINT, bytes: int): HANDLE = default(HANDLE)
  proc GlobalLock*(mem: HANDLE): LPVOID = default(LPVOID)
  proc GlobalUnlock*(mem: HANDLE): WINBOOL = default(WINBOOL)

const
  BST_UNCHECKED* = 0
  BST_INDETERMINATE* = 2
  SW_MAXIMIZE* = 3
  SW_MINIMIZE* = 6
  SW_RESTORE* = 9
  TTM_ADDTOOLW* = WM_USER + 50
  TTF_SUBCLASS* = 0x0010
  TOOLTIPS_CLASSW* = "tooltips_class32"
  ICC_DATE_CLASSES* = 0x00000100
  DTM_GETSYSTEMTIME* = 0x1001
  DTM_SETSYSTEMTIME* = 0x1002
  GDT_VALID* = 0
  DTS_TIMEFORMAT* = 0x0009
  TVN_ITEMEXPANDEDW* = TVN_FIRST - 6
  TVN_EXPANDED* = 2
  TVN_COLLAPSED* = 1

type
  SYSTEMTIME* = object
    wYear*: int16
    wMonth*: int16
    wDayOfWeek*: int16
    wDay*: int16
    wHour*: int16
    wMinute*: int16
    wSecond*: int16
    wMilliseconds*: int16

  TOOLINFOW* = object
    cbSize*: UINT
    uFlags*: UINT
    hwnd*: HWND
    uId*: UINT_PTR
    rect*: RECT
    hinst*: HINSTANCE
    lpszText*: ptr uint16
    lParam*: LPVOID


const
  BS_AUTORADIOBUTTON* = 0x0009
  BS_AUTO3STATE* = 0x0006
  DATETIMEPICK_CLASSW* = "SysDateTimePick32"


const TTS_ALWAYSTIP* = 0x0001
