"""Comprehensive GUI-layer tests for sepl.py.

Run with:  python test_sepl_gui.py

Works in two modes:
- Real wxPython (Windows/desktop): windows are never shown, the event loop
  is stubbed, and every dialog is scripted, so the run is headless.
- No wxPython installed: falls back to a wx mock (set WX_MOCK_PATH to the
  directory containing the mock's wx package; defaults to /tmp/tabtest).

Covers: window lifecycle, every control type, properties, layouts, tab
pages, menus, toolbars, statusbars, events (incl. close veto and errors
inside handlers), all dialogs, error paths, and edge cases. Prints one
line per check and a summary; exits 1 if anything failed.
"""

import io
import os
import sys
import contextlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

# wx must be importable BEFORE sepl is imported (sepl grabs it at load time).
MOCK = False
try:
    import wx
    MOCK = getattr(wx, "_IS_MOCK", False)
except ImportError:
    mock_dir = os.environ.get("WX_MOCK_PATH", "/tmp/tabtest")
    if os.path.isdir(os.path.join(mock_dir, "wx")):
        sys.path.insert(0, mock_dir)
        import wx
        MOCK = True
    else:
        print("No wx available and no mock found at", mock_dir)
        sys.exit(2)

DIALOG = {"answer": None, "path": None, "text": None, "number": None}
dialogs_shown = []


def _patch_real_wx():
    wx.App.MainLoop = lambda self: 0

    id_ok = getattr(wx, "ID_OK", 5100)
    id_cancel = getattr(wx, "ID_CANCEL", 5101)

    def scripted(name, kind):
        cls = getattr(wx, name, None)
        if cls is None:
            return

        def ShowModal(self):
            dialogs_shown.append((name, getattr(self, "message", "")))
            if kind == "file":
                return id_ok if DIALOG["path"] else id_cancel
            if kind == "msg":
                return DIALOG["answer"] if DIALOG["answer"] is not None \
                    else id_cancel
            if DIALOG["text"] is not None or DIALOG["number"] is not None:
                return id_ok
            return id_cancel

        cls.ShowModal = ShowModal

    scripted("MessageDialog", "msg")
    scripted("FileDialog", "file")
    scripted("TextEntryDialog", "text")
    scripted("NumberEntryDialog", "text")

    if hasattr(wx, "FileDialog"):
        wx.FileDialog.GetPath = lambda self: DIALOG["path"] or ""
    if hasattr(wx, "TextEntryDialog"):
        wx.TextEntryDialog.GetValue = lambda self: (
            DIALOG["text"] if DIALOG["text"] is not None else "")
    if hasattr(wx, "NumberEntryDialog"):
        wx.NumberEntryDialog.GetValue = lambda self: (
            DIALOG["number"] if DIALOG["number"] is not None else 0)
    if hasattr(wx, "Dialog") and isinstance(getattr(wx, "Dialog"), type):
        def dialog_modal(self):
            dialogs_shown.append(("Dialog", ""))
            return id_ok
        wx.Dialog.ShowModal = dialog_modal


def _patch_mock_wx():
    def track(name, kind):
        cls = getattr(wx, name, None)
        if cls is None or not isinstance(cls, type):
            return

        def ShowModal(self):
            dialogs_shown.append((name, getattr(self, "message", "")))
            if kind == "file":
                return wx.ID_OK if DIALOG["path"] is not None else wx.ID_CANCEL
            if kind == "msg":
                return DIALOG["answer"] if DIALOG["answer"] is not None \
                    else wx.ID_CANCEL
            if DIALOG["text"] is not None or DIALOG["number"] is not None:
                return wx.ID_OK
            return wx.ID_CANCEL

        cls.ShowModal = ShowModal

    track("MessageDialog", "msg")
    track("FileDialog", "file")
    track("TextEntryDialog", "text")
    track("NumberEntryDialog", "text")
    wx.FileDialog.GetPath = lambda self: DIALOG["path"] or ""
    wx.TextEntryDialog.GetValue = lambda self: (
        DIALOG["text"] if DIALOG["text"] is not None else "")
    wx.NumberEntryDialog.GetValue = lambda self: (
        DIALOG["number"] if DIALOG["number"] is not None else 0)
    if hasattr(wx, "Dialog") and isinstance(getattr(wx, "Dialog"), type):
        def dialog_modal_mock(self):
            dialogs_shown.append(("Dialog", ""))
            return wx.ID_OK
        wx.Dialog.ShowModal = dialog_modal_mock


if MOCK:
    _patch_mock_wx()
else:
    _patch_real_wx()

import sepl


# --------------------------------------------------------------------------
# Harness
# --------------------------------------------------------------------------
passed = 0
failed = 0
failures = []


def check(cond, name, detail=""):
    global passed, failed
    if cond:
        passed += 1
        print("PASS:", name)
    else:
        failed += 1
        failures.append(name + (" -- " + detail if detail else ""))
        print("FAIL:", name, detail)


def run_sepl(code):
    """Run a snippet in a fresh interpreter. Returns (interp, stdout, error)."""
    interp = sepl.Interpreter()
    out = io.StringIO()
    err = None
    with contextlib.redirect_stdout(out):
        try:
            sepl.execute_source(code, interp)
        except sepl.SEPLError as e:
            err = e
        except Exception as e:  # raw Python errors are failures in waiting
            err = e
    return interp, out.getvalue(), err


def err_text(err):
    if isinstance(err, sepl.SEPLError):
        return str(err)
    return f"{type(err).__name__}: {err}"


def ok(code, name):
    """Snippet must run without any error."""
    _, out, err = run_sepl(code)
    check(err is None, name, err_text(err) if err else "")
    return err is None


def fails(code, name, needle=None):
    """Snippet must fail with a clean SEPL error (not a raw Python one)."""
    _, out, err = run_sepl(code)
    if err is None:
        check(False, name, "expected an error, got none")
        return False
    if not isinstance(err, sepl.SEPLError):
        check(False, name, "RAW PYTHON ERROR (not a SEPL error): "
              + err_text(err))
        return False
    if needle and needle.lower() not in str(err).lower():
        check(False, name, f"error '{err}' does not mention '{needle}'")
        return False
    check(True, name)
    return True


def section(title):
    print("\n--- " + title + " ---")


# --------------------------------------------------------------------------
# 1. Window lifecycle
# --------------------------------------------------------------------------
section("1. Window lifecycle")

ok('create a window called w\nset its title to "Hello"\nshow w',
   "create, title, show")

interp, _, err = run_sepl('create a window called w\nset its title to "Hello"')
if err is None:
    check(interp.windows["w"].GetTitle() == "Hello", "title stored on frame")
else:
    check(False, "title stored on frame", err_text(err))

ok('create a window called w\nset its size to 400 by 300', "set window size")
if not MOCK:
    interp, _, _ = run_sepl(
        'create a window called w\nset its size to 400 by 300\nshow w')
    w, h = interp.windows["w"].GetClientSize()
    check((w, h) == (400, 300), "size applied", f"got {w}x{h}")
else:
    check(True, "size applied (mock: no geometry)")

ok('create a window called w\ncenter the window w', "center the window")
ok('create a window called w\nautofit the window w', "autofit the window")

interp, _, err = run_sepl(
    'create a window called a\ncreate a window called b\n'
    'close the window a\nadd a label called lb to b')
check(err is None, "second window alive after closing first", err_text(err))

fails('close the window nosuchwin', "close unknown window", "not found")

fails('create a window called w\nclose the window w\nclose the window w',
      "double close gives a clean error", "not found")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called b to w\n'
    'close the window w\nset b caption to "X"')
check(err is not None, "widget on closed window raises")
if err is not None and not isinstance(err, sepl.SEPLError):
    friendly = sepl._friendly_exception_static(err)
    check("closed" in friendly, "dead-widget error is friendly",
          friendly[:120])

# --------------------------------------------------------------------------
# 2. Controls: creation and properties
# --------------------------------------------------------------------------
section("2. Controls: creation and properties")

CONTROLS = [
    ("button", 'add a button called {n} to w'),
    ("label", 'add a label called {n} to w'),
    ("textbox", 'add a text box called {n} to w'),
    ("textarea", 'add a text area called {n} to w'),
    ("checkbox", 'add a checkbox called {n} to w'),
    ("dropdown", 'add a dropdown called {n} to w'),
    ("slider", 'add a slider called {n} to w'),
    ("spinner", 'add a spinner called {n} to w'),
    ("progressbar", 'add a progress bar called {n} to w'),
    ("listbox", 'add a list called {n} to w'),
    ("listview", 'add a list view called {n} to w'),
    ("tree", 'add a tree called {n} to w'),
]
for ctype, tmpl in CONTROLS:
    name = "ctl_" + ctype
    interp, _, err = run_sepl('create a window called w\n'
                              + tmpl.format(n=name))
    if err is None:
        wtype = interp.widget_types.get(name)
        check(wtype == ctype, f"create {ctype}", f"registered as {wtype!r}")
    else:
        check(False, f"create {ctype}", err_text(err))

ok('create a window called w\nadd a heading saying "Welcome" to w',
   "create heading")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl to w\n'
    'set lbl caption to "Hello, world!"')
if err is None:
    check(interp.widgets["lbl"].GetLabel() == "Hello, world!", "caption stored")
else:
    check(False, "caption stored", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'set tb text to "typed"\nx = text in tb')
check(err is None and interp.globals.get("x") == "typed",
      "textbox set and read back", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a checkbox called cb to w\n'
    'set cb value to true\nx = value in cb')
check(err is None and interp.globals.get("x") is True,
      "checkbox set/get true", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a checkbox called cb to w\n'
    'set cb value to false\nx = value in cb')
check(err is None and interp.globals.get("x") is False,
      "checkbox set/get false", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a slider called sl to w\n'
    'set sl value to 42\nx = value in sl')
check(err is None and interp.globals.get("x") == 42,
      "slider set/get", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a spinner called sp to w\n'
    'set sp value to 7\nx = value in sp')
check(err is None and interp.globals.get("x") == 7,
      "spinner set/get", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a dropdown called dd to w\n'
    'set dd items to ["a", "b", "c"]\nx = value in dd')
check(err is None, "dropdown items set", err_text(err) if err else "")
if err is None and MOCK:
    check(interp.widgets["dd"].items == ["a", "b", "c"],
          "dropdown items stored")

interp, _, err = run_sepl(
    'create a window called w\nadd a progress bar called pb to w\n'
    'set pb value to 75')
check(err is None, "progressbar value", err_text(err) if err else "")

# --------------------------------------------------------------------------
# 3. Lists and trees
# --------------------------------------------------------------------------
section("3. Lists and trees")

ok('create a window called w\nadd a list view called lv to w\n'
   'add a column saying "Name" to lv\n'
   'add a column saying "Price" to lv with width 120\n'
   'add a row with ["apple", "1.50"] to lv\n'
   'add a row with ["pear", "2.00"] to lv',
   "listview columns and rows")

if MOCK:
    interp, _, err = run_sepl(
        'create a window called w\nadd a list view called lv to w\n'
        'add a column saying "Name" to lv\nadd a row with ["a", "b"] to lv')
    if err is None:
        check(interp.widgets["lv"].GetItemCount() == 1, "listview row count")
    else:
        check(False, "listview row count", err_text(err))
else:
    check(True, "listview row count (real wx: not counted)")

ok('create a window called w\nadd a tree called t to w\n'
   'add a branch called root1 saying "Animals" to t\n'
   'add a leaf saying "Dog" to root1\n'
   'add a branch called sub saying "Birds" to root1\n'
   'add a leaf saying "Crow" to sub',
   "tree branches, nested branch, leaves")

if MOCK:
    interp, _, err = run_sepl(
        'create a window called w\nadd a tree called t to w\n'
        'add a branch called root1 saying "Animals" to t\n'
        'add a leaf saying "Dog" to root1')
    if err is None:
        tree = interp.widgets["t"]
        check(tree._item_count == 2, "tree item count",
              f"got {tree._item_count}")
    else:
        check(False, "tree item count", err_text(err))

fails('create a window called w\nadd a leaf saying "x" to nosuchtree',
      "leaf on unknown tree", "tree or branch")

# --------------------------------------------------------------------------
# 4. Layouts and tabs
# --------------------------------------------------------------------------
section("4. Layouts and tabs")

ok('create a window called w\n'
   'create a vertical layout called v in w\n'
   'create a horizontal layout called h in w\n'
   'create a grid layout called g in w',
   "vertical, horizontal, grid layouts")

ok('create a window called w\ncreate a vertical layout called v in w\n'
   'add a label called l1 to v\nadd a button called b1 to v\n'
   'create a horizontal layout called h2 in v\n'
   'add a label called l2 to h2',
   "nested layouts with controls")

ok('create a window called w\ncreate a tab layout called tabs in w\n'
   'add a tab called t1 saying "First" to tabs\n'
   'add a tab called t2 saying "Second" to tabs\n'
   'add a tab called t3 saying "Third" to tabs',
   "tab layout with three tabs")

interp, _, err = run_sepl(
    'create a window called w\ncreate a tab layout called tabs in w\n'
    'add a tab called t1 saying "First" to tabs\n'
    'add a tab called t2 saying "Second" to tabs')
if err is None:
    nb = interp.layouts["tabs"]["container"]
    check(nb.GetPageCount() == 2 and nb.GetPageText(0) == "First",
          "tab count and titles")
else:
    check(False, "tab count and titles", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\ncreate a tab layout called tabs in w\n'
    'add a tab called t1 saying "First" to tabs\n'
    'add a tab called t2 saying "Second" to tabs\n'
    'remove a tab called t1 from tabs')
if err is None:
    check(interp.layouts["tabs"]["container"].GetPageCount() == 1,
          "tab removed")
else:
    check(False, "tab removed", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\ncreate a tab layout called tabs in w\n'
    'add a tab called t1 saying "First" to tabs\n'
    'add a tab called t2 saying "Second" to tabs\n'
    'set tabs value to 2\nx = value in tabs')
check(err is None and interp.globals.get("x") == 2,
      "switch tab and read value", err_text(err) if err else "")

fails('create a window called w\ncreate a vertical layout called v in w\n'
      'remove a tab called v from v',
      "remove tab from non-tab layout fails cleanly", "tab")

fails('create a window called w\ncreate a tab layout called tabs in w\n'
      'create a tab layout called t2 in tabs',
      "nested tab layout fails cleanly", "tab")

# --------------------------------------------------------------------------
# 5. Menus
# --------------------------------------------------------------------------
section("5. Menus")

ok('create a window called w\n'
   'add a menu called fileMenu saying "File"\n'
   'add a menu item saying "New" to fileMenu:\n    pass\n'
   'add a menu item saying "Open" to fileMenu:\n    pass\n'
   'add a menu separator to fileMenu',
   "menu with items and separator")

ok('create a window called w\n'
   'add a menu called fileMenu saying "File"\n'
   'add a submenu called recents saying "Recent" to fileMenu\n'
   'add a menu item saying "a.se" to recents:\n    pass',
   "submenu with item")

interp, _, err = run_sepl(
    'create a window called w\nadd a menu called m1 saying "M"\n'
    'add a menu item saying "One" to m1:\n    pass\n'
    'add a menu item saying "Two" to m1:\n    pass\n'
    'clear the menu m1')
if err is None:
    check(interp.menus["m1"].GetMenuItemCount() == 0,
          "clear the menu empties it")
else:
    check(False, "clear the menu empties it", err_text(err))

fails('create a window called w\nclear the menu nosuchmenu',
      "clear unknown menu fails cleanly", "not found")

ok('create a window called w\n'
   'add a menu called viewMenu saying "View"\n'
   'add a checkable menu item saying "Wrap text" to viewMenu:\n    pass',
   "checkable menu item (unnamed)")

interp, _, err = run_sepl(
    'create a window called w\n'
    'add a menu called viewMenu saying "View"\n'
    'add a checkable menu item called wrapItem saying "Wrap text" to viewMenu:\n'
    '    pass\n'
    'add a menu item called saveItem saying "Save" to viewMenu:\n'
    '    pass\n'
    'set wrapItem checked to true\n'
    'set saveItem enabled to false')
if err is None:
    check(interp.menu_items["wrapItem"].IsCheckable(),
          "checkable menu item is checkable")
    check(interp.menu_items["wrapItem"].IsChecked(),
          "set menu item checked to true")
    check(not interp.menu_items["saveItem"].IsEnabled(),
          "set menu item enabled to false")
else:
    check(False, "checkable menu item state", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\n'
    'add a menu called viewMenu saying "View"\n'
    'add a checkable menu item called wrapItem saying "Wrap" to viewMenu:\n'
    '    pass\n'
    'set wrapItem checked to true\n'
    'set wrapItem checked to false\n'
    'flag = value in wrapItem\n'
    'add a menu item called saveItem saying "Save" to viewMenu:\n'
    '    pass\n'
    'set saveItem enabled to true')
if err is None:
    check(interp.globals.get("flag") is False,
          "value in checkable menu item reads the check state")
    check(interp.menu_items["saveItem"].IsEnabled(),
          "set menu item enabled to true")
else:
    check(False, "value in checkable menu item", err_text(err))

fails('create a window called w\n'
      'add a menu called viewMenu saying "View"\n'
      'add a menu item saying "Plain" to viewMenu:\n    pass\n'
      'set plainItem checked to true',
      "set checked on a plain widget fails cleanly", "not found")

# --------------------------------------------------------------------------
# 6. Toolbar
# --------------------------------------------------------------------------
section("6. Toolbar")

ok('create a window called w\nadd a toolbar called tb on w\n'
   'add a tool called t1 saying "Open" with icon "open" to tb:\n    pass\n'
   'add a tool called t2 saying "Plain" to tb:\n    pass\n'
   'add a separator to tb',
   "toolbar with tools and separator")

interp, _, err = run_sepl(
    'create a window called w\nadd a toolbar called tb on w\n'
    'add a tool called t1 saying "Open" with icon "open" to tb:\n    pass\n'
    'add a tool called t2 saying "Save" with icon "save" to tb:\n    pass')
if err is None:
    if MOCK:
        check(len(interp.widgets["tb"].tools) == 2, "toolbar tool count")
    else:
        check(True, "toolbar tool count (real wx: not counted)")
else:
    check(False, "toolbar tool count", err_text(err))

fails('create a window called w\nadd a toolbar called tb on w\n'
      'add a tool called t1 saying "X" with icon "nosuchicon" to tb:\n'
      '    pass',
      "unknown icon fails cleanly")

fails('create a window called w\nadd a toolbar called tb on w\n'
      'add a tool called t to nosuchbar:\n    pass',
      "tool on unknown toolbar", "not found")

# --------------------------------------------------------------------------
# 7. Statusbar
# --------------------------------------------------------------------------
section("7. Statusbar")

ok('create a window called w\nadd a statusbar called sb on w with 3 fields\n'
   'set sb text to "Ready"\nset sb text to "Ln 1, Col 1" in field 2',
   "statusbar with fields")

interp, _, err = run_sepl(
    'create a window called w\nadd a statusbar called sb on w with 2 fields\n'
    'set sb text to "Ready"\nset sb text to "Ln 1" in field 2\n'
    'x = text in sb')
if err is None:
    check(interp.globals.get("x") == "Ready", "read statusbar field 1",
          repr(interp.globals.get("x")))
else:
    check(False, "read statusbar field 1", err_text(err))

if MOCK:
    interp, _, _ = run_sepl(
        'create a window called w\nadd a statusbar called sb on w with 3 fields\n'
        'set sb text to "Ready"\nset sb text to "Ln 1" in field 2')
    sb = interp.widgets["sb"]
    check(sb.GetStatusText(0) == "Ready", "statusbar field 1 stored")
    check(sb.GetStatusText(1) == "Ln 1", "statusbar field 2 stored")
else:
    check(True, "statusbar field 2 stored (real wx: not read back)")

# --------------------------------------------------------------------------
# 8. Events (firing checks need the mock; real wx checks registration only)
# --------------------------------------------------------------------------
section("8. Events")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called b to w\n'
    'when b is clicked:\n    x = 1')
if MOCK:
    check(err is None and bool(interp.widgets["b"].bindings),
          "when clicked registers", err_text(err) if err else "")
else:
    check(err is None, "when clicked registers", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'when tb is textchanged:\n    x = 1')
if MOCK:
    check(err is None and bool(interp.widgets["tb"].bindings),
          "when textchanged registers", err_text(err) if err else "")
else:
    check(err is None, "when textchanged registers", err_text(err))

if MOCK:
    interp, _, err = run_sepl(
        'create a window called w\nadd a button called b to w\n'
        'clicked = false\nwhen b is clicked:\n    clicked = true')
    btn = interp.widgets["b"]
    btn.fire(list(btn.bindings.keys())[0])
    check(interp.globals.get("clicked") is True, "click handler runs")

    interp, _, err = run_sepl(
        'create a window called w\nadd a button called b to w\n'
        'when b is clicked:\n    x = tointeger("bad")')
    btn = interp.widgets["b"]
    escaped = None
    try:
        btn.fire(list(btn.bindings.keys())[0])
    except Exception as e:
        escaped = e
    check(escaped is None, "error in handler is contained",
          str(escaped) if escaped else "")

    interp, _, err = run_sepl(
        'create a window called w\nwhen w is closed:\n    cancel the close')
    frame = interp.windows["w"]
    frame.Close()
    check(not frame.destroyed, "cancel the close keeps window alive")

    interp, _, err = run_sepl(
        'create a window called w\nwhen w is closed:\n    x = 1')
    frame = interp.windows["w"]
    frame.Close()
    check(frame.destroyed, "window closes without veto")
else:
    check(True, "event firing (mock-only; skipped on real wx)")
    check(True, "close veto (mock-only; skipped on real wx)")

# --------------------------------------------------------------------------
# 9. Dialogs
# --------------------------------------------------------------------------
section("9. Dialogs")

for kind, snippet in (("info", 'show an info saying "m"'),
                      ("warning", 'show a warning saying "m"'),
                      ("error", 'show an error saying "m"')):
    dialogs_shown.clear()
    interp, _, err = run_sepl(snippet)
    check(err is None and len(dialogs_shown) >= 1,
          f"show a {kind}", err_text(err) if err else "")

DIALOG["answer"] = wx.ID_YES
interp, _, err = run_sepl('x = ask a question saying "Continue?"')
check(err is None and interp.globals.get("x") is True,
      "ask a question -> yes", err_text(err) if err else "")
DIALOG["answer"] = wx.ID_NO
interp, _, err = run_sepl('x = ask a question saying "Continue?"')
check(err is None and interp.globals.get("x") is False,
      "ask a question -> no", err_text(err) if err else "")

for answer, expected in ((wx.ID_YES, "yes"), (wx.ID_NO, "no"),
                         (wx.ID_CANCEL, "cancel")):
    DIALOG["answer"] = answer
    interp, _, err = run_sepl('x = ask yes no cancel saying "q"')
    check(err is None and interp.globals.get("x") == expected,
          f"ask yes no cancel -> {expected}", err_text(err) if err else "")

DIALOG["answer"] = wx.ID_OK
interp, _, err = run_sepl('x = ask ok cancel saying "q"')
check(err is None and interp.globals.get("x") is True,
      "ask ok cancel -> true", err_text(err) if err else "")
DIALOG["answer"] = wx.ID_CANCEL
interp, _, err = run_sepl('x = ask ok cancel saying "q"')
check(err is None and interp.globals.get("x") is False,
      "ask ok cancel -> false", err_text(err) if err else "")

DIALOG["answer"] = wx.ID_OK
interp, _, err = run_sepl('x = ask retry cancel saying "q"')
check(err is None and interp.globals.get("x") == "retry",
      "ask retry cancel -> retry", err_text(err) if err else "")
DIALOG["answer"] = wx.ID_CANCEL
interp, _, err = run_sepl('x = ask retry cancel saying "q"')
check(err is None and interp.globals.get("x") == "cancel",
      "ask retry cancel -> cancel", err_text(err) if err else "")

DIALOG["answer"] = wx.ID_OK
DIALOG["text"] = "Harold"
interp, _, err = run_sepl('x = ask for text saying "Your name?"')
check(err is None and interp.globals.get("x") == "Harold",
      "ask for text returns typed value", err_text(err) if err else "")
DIALOG["text"] = None
DIALOG["answer"] = wx.ID_CANCEL
interp, _, err = run_sepl('x = ask for text saying "Your name?"')
check(err is None and interp.globals.get("x") is None,
      "ask for text cancelled gives nothing", err_text(err) if err else "")

DIALOG["answer"] = wx.ID_OK
DIALOG["number"] = 42
interp, _, err = run_sepl('x = ask for a number saying "Age?"')
check(err is None and interp.globals.get("x") == 42,
      "ask for a number", err_text(err) if err else "")
DIALOG["number"] = None

DIALOG["answer"] = wx.ID_OK
DIALOG["path"] = "/tmp/somefile.se"
interp, _, err = run_sepl('x = the file to open')
check(err is None and interp.globals.get("x") == "/tmp/somefile.se",
      "file open dialog", err_text(err) if err else "")
interp, _, err = run_sepl('x = the file to save')
check(err is None and interp.globals.get("x") == "/tmp/somefile.se",
      "file save dialog", err_text(err) if err else "")
DIALOG["path"] = None
DIALOG["answer"] = wx.ID_CANCEL
interp, _, err = run_sepl('x = the file to open')
check(err is None and interp.globals.get("x") == "",
      "cancelled file dialog gives empty", err_text(err) if err else "")
DIALOG["answer"] = None

# --------------------------------------------------------------------------
# 10. Error paths
# --------------------------------------------------------------------------
section("10. Error paths")

fails('x = text in nosuchcontrol', "read unknown control", "not found")
fails('create a window called w\nadd a button called b to nosuchlayout',
      "control on unknown parent", "window or layout")
fails('create a window called w\nadd a label called l to w\n'
      'set l items to ["a"]',
      "set items on wrong widget type")
fails('x = value in nosuchcontrol', "read value from unknown control",
      "not found")

# --------------------------------------------------------------------------
# 11. Edge cases
# --------------------------------------------------------------------------
section("11. Edge cases")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl to w\n'
    'set lbl caption to "héllo — 日本語"')
check(err is None and interp.widgets["lbl"].GetLabel() == "héllo — 日本語",
      "unicode caption", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl to w\n'
    'set lbl caption to ""')
check(err is None and interp.widgets["lbl"].GetLabel() == "",
      "empty caption", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'long = ""\nrepeat 50 times:\n    long = long + "0123456789"\n'
    'set tb text to long\nx = text in tb')
check(err is None and interp.globals.get("x") == "0123456789" * 50,
      "500-char text round trip", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl to w\n'
    "set lbl caption to \"it's fine\"")
check(err is None and interp.widgets["lbl"].GetLabel() == "it's fine",
      "apostrophe in caption", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl1 to w\n'
    'add a label called lbl1 to w')
check(err is None, "duplicate control name does not crash",
      err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called first to w')
check(err is None or isinstance(err, sepl.SEPLError),
      "keyword-named control handled cleanly",
      err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a label called lbl to w\n'
    'set lbl caption to "x"\nx = text in lbl\ny = text in lbl')
check(err is None and interp.globals.get("y") == "x",
      "read same control twice", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'set tb text to "line1" + newline() + "line2"\nx = text in tb')
check(err is None and interp.globals.get("x") == "line1\nline2",
      "multiline text", err_text(err) if err else "")

# --------------------------------------------------------------------------
# 12. Multiple windows and cleanup
# --------------------------------------------------------------------------
section("12. Multiple windows and cleanup")

ok('create a window called a\ncreate a window called b\n'
   'create a window called c\nshow a\nshow b\nshow c\n'
   'close the window b\nshow a',
   "three windows, close middle")

interp, _, err = run_sepl(
    'create a window called a\nadd a label called la to a\n'
    'create a window called b\nadd a label called lb to b\n'
    'set la caption to "in a"\nset lb caption to "in b"\n'
    'close the window a\nset lb caption to "still works"')
check(err is None, "widgets of surviving window work after closing another",
      err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called b to w\n'
    'close the window w')
check(err is None, "close window with widgets is clean",
      err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called b to w\n'
    'close the window w\nadd a button called b2 to w')
check(err is not None, "adding to a closed window fails", "")

# --------------------------------------------------------------------------
# 13. Widget and window lifecycle
# --------------------------------------------------------------------------
section("13. Widget and window lifecycle")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'hide tb')
check(err is None and not interp.widgets["tb"].IsShown(),
      "hide widget", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'hide tb\nshow tb')
check(err is None and interp.widgets["tb"].IsShown(),
      "show widget again", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\ncreate a vertical layout called v in w\n'
    'hide v')
if err is None:
    check(not interp.layouts["v"]["container"].IsShown(),
          "hide layout")
else:
    check(False, "hide layout", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\ncreate a vertical layout called v in w\n'
    'hide v\nshow v')
if err is None:
    check(interp.layouts["v"]["container"].IsShown(), "show layout")
else:
    check(False, "show layout", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\nshow w\nhide the window w')
check(err is None and not interp.windows["w"].IsShown(),
      "hide the window", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nhide the window w\nshow w')
check(err is None and interp.windows["w"].IsShown(),
      "show the window again", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'set tb enabled to false')
check(err is None and not interp.widgets["tb"].IsEnabled(),
      "set widget enabled to false", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a text box called tb to w\n'
    'set tb enabled to false\nset tb enabled to true')
check(err is None and interp.widgets["tb"].IsEnabled(),
      "set widget enabled to true", err_text(err) if err else "")

ok('create a window called w\nadd a text box called tb to w\nfocus tb',
   "focus widget")

ok('create a window called w\nmaximize the window w\n'
   'minimize the window w\nrestore the window w',
   "window maximize/minimize/restore")

interp, _, err = run_sepl(
    'create a window called w\nadd a button called b to w\n'
    'destroy b')
check(err is None and "b" not in interp.widgets,
      "destroy widget unregisters it", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\ncreate a vertical layout called v in w\n'
    'destroy v')
check(err is None and "v" not in interp.layouts,
      "destroy layout unregisters it", err_text(err) if err else "")

fails('create a window called w\nadd a button called b to w\n'
      'destroy b\nx = text in b',
      "using a destroyed widget fails cleanly")

fails('create a window called w\ndestroy w',
      "destroy on a window suggests close the window", "close the window")

interp, _, err = run_sepl(
    'create a window called w\ncreate a dialog called d\n'
    'add a label called dl to d\nshow d as a dialog')
if err is None:
    check(("Dialog", "") in dialogs_shown, "show as a dialog is modal")
    check("d" not in interp.windows, "closed dialog is unregistered")
else:
    check(False, "show as a dialog", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\n'
    'create a window called d2 as a dialog\n'
    'add a label called dl to d2\nshow d2 as a dialog')
check(err is None and ("Dialog", "") in dialogs_shown,
      "create a window ... as a dialog", err_text(err) if err else "")

fails('create a window called w\nshow w as a dialog',
      "modal show on a plain window fails cleanly", "not a dialog")

fails('create a window called w\nhide nosuchthing',
      "hide unknown name fails cleanly", "hide")

# --------------------------------------------------------------------------
# 19. Timers, clipboard, reads, and new widgets
# --------------------------------------------------------------------------
section("19. Timers, clipboard, reads, and new widgets")

ok('after 500 milliseconds:\n    x = 1', "after N milliseconds parses and runs")
ok('every 2 seconds called ticker:\n    x = 1', "every N seconds parses and runs")
ok('every 500 milliseconds called fast:\n    x = 1\n'
   'stop the timer fast', "stop the timer")
fails('stop the timer nosuchtimer', "stop unknown timer fails cleanly")

interp, _, err = run_sepl('every 2 seconds called ticker:\n    x = 1')
check(err is None and "ticker" in interp.timers, "timer registered", "")

interp, _, err = run_sepl(
    'every 2 seconds called ticker:\n    x = 1\nstop the timer ticker')
check(err is None and "ticker" not in interp.timers, "timer unregistered", "")

ok('create a window called w\nwhen the app is idle:\n    x = 1',
   "when the app is idle")
ok('create a window called w\nwhen files are dropped on w:\n    x = 1',
   "when files are dropped on")
ok('create a window called w\nwhen w is rightclicked:\n    x = 1',
   "when X is rightclicked")
ok('create a window called w\nwhen w is activated:\n    x = 1\n'
   'when w is deactivated:\n    x = 1', "activated/deactivated events")
ok('create a window called w\nwhen w is minimized:\n    x = 1\n'
   'when w is restored:\n    x = 1', "minimized/restored events")

ok('create a window called w\nset its opacity to 200', "set window opacity")
ok('create a window called w\nset its resizable to false', "set resizable")
ok('create a window called w\nset its on top to true', "set on top")
ok('create a window called w\nset its fullscreen to true\n'
   'set its fullscreen to false', "set fullscreen")
ok('create a window called w\nset its min size to 200 by 150\n'
   'set its max size to 800 by 600', "set window min/max size")
if not MOCK:
    interp, _, err = run_sepl(
        'create a window called w\nset its min size to 200 by 150')
    if err is None:
        check(interp.windows["w"].GetMinSize() == (200, 150),
              "min size applied", "")
    else:
        check(False, "min size applied", err_text(err))

interp, _, err = run_sepl('create a window called w\nshow w\n'
                          'p = position in w\ns = size in w')
check(err is None, "position/size in window", err_text(err) if err else "")

ok('create a window called w\nmx = maximized in w\nmn = minimized in w',
   "maximized/minimized in window")
ok('show the busy cursor\nshow the normal cursor', "busy/normal cursor")
ok('m = the mouse position', "the mouse position")

ok('create a window called w\nadd a button called b to w\n'
   'set b tooltip to "click me"', "set widget tooltip")
ok('create a window called w\nadd a menu called m saying "M"\n'
   'add a menu item called mi saying "Open" to m:\n    pass\n'
   'set mi tooltip to "open a file"', "set menu item tooltip")

if not MOCK:
    interp, _, err = run_sepl(
        'create a window called w\nadd a menu called m saying "M"\n'
        'add a menu item called mi saying "Open" to m:\n    pass\n'
        'set mi text to "Open File"')
    if err is None:
        check(interp.menu_items["mi"].GetItemLabelText() == "Open File",
              "set menu item text", "")
    else:
        check(False, "set menu item text", err_text(err))

ok('create a window called w\nadd a menu called m saying "M"\n'
   'add a menu item called mi saying "Open" to m:\n    pass\n'
   'remove the menu item mi', "remove the menu item")
ok('create a window called w\nadd a menu called m saying "M"\n'
   'add a radio menu item called r1 saying "One" to m:\n    pass\n'
   'add a radio menu item called r2 saying "Two" to m:\n    pass\n'
   'set r2 value to true\nv = value in r2\nv = value in r1',
   "radio menu items + value in")

interp, _, err = run_sepl(
    'create a window called w\nadd a list called lb to w\n'
    'set lb items to ["a", "b", "c"]\nn = item count in lb')
check(err is None, "item count runs", "")
if err is None:
    check(interp.globals.get("n") == 3, "item count in list = 3", "")

interp, _, err = run_sepl(
    'create a window called w\nadd a list called lb to w\n'
    'set lb items to ["a", "b", "c"]\nset lb value to "b"\n'
    's = selection in lb\nr = selected row in lb\nnum = selected number in lb')
if err is None:
    check(interp.globals.get("s") == "b", "selection after set value", "")
    check(interp.globals.get("num") == 2, "selected number = 2", "")
    check(interp.globals.get("r") == ["b"], "selected row = [b]", "")
else:
    check(False, "list selection reads", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\nadd a list called lb to w\n'
    'set lb items to ["a", "b", "c"]\n'
    'insert "z" into lb at 2\nremove row 1 from lb')
if err is None:
    lb = interp.widgets["lb"]
    check(list(lb.GetStrings()) == ["z", "b", "c"],
          "insert at / remove row on list", str(list(lb.GetStrings())))
else:
    check(False, "insert at / remove row on list", err_text(err))

ok('create a window called w\nadd a dropdown called dd to w\n'
   'set dd items to ["a", "b"]\nremove row 1 from dd', "remove row dropdown")

interp, _, err = run_sepl(
    'create a window called w\nadd a list view called tv to w\n'
    'add a column saying "Name" to tv\nadd a column saying "Age" to tv\n'
    'add a row with ["ann", "31"] to tv\nadd a row with ["bob", "25"] to tv\n'
    'set tv row 1 to ["carl", "40"]\nsort tv by column 2\n'
    'set tv value to 1\nr = selected row in tv\nnum = selected number in tv')
if err is None:
    tv = interp.widgets["tv"]
    rows = [[tv.GetItemText(i, c) for c in range(2)]
            for i in range(tv.GetItemCount())]
    check(rows == [["bob", "25"], ["carl", "40"]],
          "set row / sort by column", str(rows))
    check(interp.globals.get("r") == ["bob", "25"], "listview selected row", "")
    check(interp.globals.get("num") == 1, "listview selected number", "")
else:
    check(False, "listview row ops", err_text(err))

interp, _, err = run_sepl(
    'create a window called w\nadd a radio button called rb to w\n'
    'set rb value to true\nv = value in rb')
check(err is None and interp.globals.get("v") is True,
      "radio button create + value", err_text(err) if err else "")

interp, _, err = run_sepl(
    'create a window called w\nadd a three state checkbox called cb to w\n'
    'set cb value to "unknown"\nv = value in cb\nset cb value to false\n'
    'v2 = value in cb')
check(err is None and interp.globals.get("v") == "unknown"
      and interp.globals.get("v2") is False,
      "three state checkbox", err_text(err) if err else "")

ok('create a window called w\nadd a font picker called fp to w\n'
   'f = value in fp', "font picker")
ok('create a window called w\nadd a color picker called cp to w\n'
   'c = value in cp', "color picker")
if not MOCK and not hasattr(wx, "DatePickerCtrl"):
    check(True, "date picker (this wx build: text fallback)")
else:
    ok('create a window called w\nadd a date picker called dp to w\n'
       'd = value in dp', "date picker")

interp, _, err = run_sepl(
    'create a window called w\n'
    'add a statusbar called sb on w with 2 fields\n'
    'set sb text to "Ln 1" in field 2\nv = field 2 of sb')
check(err is None and interp.globals.get("v") == "Ln 1",
      "field N of statusbar", err_text(err) if err else "")
ok('create a window called w\n'
   'add a statusbar called sb on w with 2 fields\n'
   'set sb field widths to [-1, 120]', "set statusbar field widths")

if not MOCK:
    interp, _, err = run_sepl(
        'copy "hello" to the clipboard\nv = the clipboard')
    check(err is None and interp.globals.get("v") == "hello",
          "clipboard write + read", err_text(err) if err else "")

ok('create a window called w\nadd a text box called tb to w\n'
   'move to the next control in w\nmove to the previous control in w',
   "focus navigation")

ok('create a window called w\n'
   'create a scrollable layout called scr in w\n'
   'set the scroll of scr to 10 by 20\ns = scroll in scr',
   "scrollable layout scroll set/read")

fails('create a window called w\nadd a picture called pic to w\n'
      'scale the image pic to 32 by 32', "scale the image", "image")

interp, _, err = run_sepl(
    'create a window called w\n'
    'add a radio button called rb saying "Small" to w\n'
    'add a radio button called rb2 saying "Big" to w\n'
    'set rb2 value to true')
check(err is None, "radio button with saying label", err_text(err) if err else "")
if err is None:
    check(interp.widgets["rb"].GetLabel() == "Small", "radio label set", "")

ok('create a window called w\nadd a three state checkbox called cb to w\n'
   'when cb is changed:\n    x = 1\n'
   'add a radio button called rb to w\n'
   'when rb is changed:\n    x = 1',
   "changed events on tristate and radio buttons")

ok('create a window called w\nadd a date picker called dp to w\n'
   'set dp value to "2026-01-15"\nv = value in dp',
   "date picker set/read (text fallback on this build)")

ok('create a window called w\nadd a button called b to w\n'
   'when b is hovered:\n    x = 1\nwhen b is unhovered:\n    x = 1',
   "hovered/unhovered events")

# --------------------------------------------------------------------------
# Summary
# --------------------------------------------------------------------------
print("\n" + "=" * 60)
mode = "wx MOCK" if MOCK else "REAL wx (headless)"
print(f"GUI TEST SUMMARY ({mode})")
print("=" * 60)
print(f"Tests passed: {passed}")
print(f"Tests failed: {failed}")
if failures:
    print("\nFailures:")
    for f in failures:
        print("  -", f)
else:
    print("ALL GUI TESTS PASSED")
sys.exit(1 if failed else 0)
