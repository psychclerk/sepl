"""GUI widget and property tests (real wx, headless: event loop stubbed)."""

import pytest

from conftest import WX_AVAILABLE, requires_wx, run_ok, run_sepl

pytestmark = requires_wx

if WX_AVAILABLE:
    import wx
    wx.App.MainLoop = lambda self: 0


# ---------------------------------------------------------------- windows

def test_window_lifecycle_and_properties():
    interp, _ = run_ok(
        'create a window called w\nset its title to "Hello"\n'
        "set its size to 400 by 300\ncenter the window w\n"
        "set its min size to 200 by 150\nset its max size to 800 by 600\n"
        "set its resizable to false\nset its opacity to 200\n"
        "set its on top to false\nshow w\nrun the event loop")
    frame = interp.windows["w"]
    assert frame.GetTitle() == "Hello"
    assert tuple(frame.GetMinSize()) == (200, 150)
    assert tuple(frame.GetMaxSize()) == (800, 600)


def test_window_state_reads():
    interp, _ = run_ok(
        'create a window called w\nshow w\nrun the event loop\n'
        "p = position in w\ns = size in w\nmx = maximized in w\n"
        "mn = minimized in w")
    env = interp.globals
    assert isinstance(env.get("p"), list) and len(env.get("p")) == 2
    assert isinstance(env.get("s"), list) and len(env.get("s")) == 2
    assert env.get("mx") in (True, False)
    assert env.get("mn") in (True, False)


def test_maximize_minimize_restore():
    run_ok("create a window called w\nshow w\nmaximize the window w\n"
           "restore the window w\nminimize the window w\n"
           "restore the window w\nrun the event loop")


def test_close_unregisters():
    interp, _ = run_ok("create a window called a\nclose the window a")
    assert "a" not in interp.windows


# ---------------------------------------------------------------- widgets

def test_input_widgets_and_reads():
    interp, _ = run_ok(
        'create a window called w\nadd a text box called tb to w\n'
        'set tb text to "typed"\nadd a text area called ta to w\n'
        "add a checkbox called cb to w\nset cb value to true\n"
        'add a dropdown called dd to w\nset dd items to ["a", "b"]\n'
        "set dd value to \"b\"\nadd a slider called sl to w\n"
        "set sl value to 40\nadd a spinner called sp to w\n"
        "set sp value to 7\nadd a progress bar called pb to w\n"
        "set pb value to 65\nshow w\nrun the event loop\n"
        "t = text in tb\nc = value in cb\nd = value in dd\n"
        "v = value in sl\nn = value in sp")
    env = interp.globals
    assert env.get("t") == "typed"
    assert env.get("c") is True
    assert env.get("d") == "b"
    assert env.get("v") == 40
    assert env.get("n") == 7


def test_label_font_colors_caption():
    interp, _ = run_ok(
        'create a window called w\nadd a label called lb to w\n'
        'set lb caption to "Welcome"\nset lb font to "Arial" size 14'
        " bold italic\nset lb background to \"yellow\"\n"
        'set lb color to "red"\nshow w\nrun the event loop\nc = text in lb')
    assert interp.globals.get("c") == "Welcome"
    assert interp.widgets["lb"].GetLabel() == "Welcome"


def test_text_alignment_and_readonly():
    interp, _ = run_ok(
        'create a window called w\nadd a text box called tb to w\n'
        'set tb text to "1234.50"\nset tb text to aligned right\n'
        "set tb editable to false\nset tb text to \"999\"\n"
        "show w\nrun the event loop")
    widget = interp.widgets["tb"]
    assert widget.GetValue() == "999"
    assert not widget.IsEditable()
    assert widget.GetWindowStyle() & wx.TE_RIGHT


def test_enabled_and_tooltip():
    interp, _ = run_ok(
        'create a window called w\nadd a button called b to w\n'
        "set b enabled to false\nset b tooltip to \"click me\"\n"
        "show w\nrun the event loop")
    assert not interp.widgets["b"].IsEnabled()
    assert interp.widgets["b"].GetToolTipText() == "click me"


def test_hide_show_focus_destroy():
    interp, _ = run_ok(
        'create a window called w\nadd a label called lb to w\n'
        "add a text box called tb to w\nhide lb\nshow lb\nfocus tb\n"
        "show w\nrun the event loop")
    assert interp.widgets["lb"].IsShown()


def test_lists_and_reads():
    interp, _ = run_ok(
        'create a window called w\nadd a list called lb to w\n'
        'set lb items to ["a", "b", "c"]\n'
        'insert "z" into lb at 1\nremove row 2 from lb\n'
        'set lb value to "b"\n'
        "n = item count in lb\ns = selection in lb\n"
        "num = selected number in lb\nr = selected row in lb\n"
        "show w\nrun the event loop")
    env = interp.globals
    assert env.get("n") == 3
    assert env.get("s") == "b"
    assert env.get("num") == 2
    assert env.get("r") == ["b"]
    assert list(interp.widgets["lb"].GetStrings()) == ["z", "b", "c"]


def test_list_view_rows_and_sort():
    interp, _ = run_ok(
        "create a window called w\nadd a list view called tv to w\n"
        'add a column saying "Name" to tv\nadd a column saying "Age" to tv\n'
        'add a row with ["ann", "31"] to tv\n'
        'add a row with ["bob", "25"] to tv\n'
        'set tv row 1 to ["carl", "40"]\nsort tv by column 2\n'
        "set tv value to 1\nr = selected row in tv\n"
        "num = selected number in tv\nshow w\nrun the event loop")
    tv = interp.widgets["tv"]
    rows = [[tv.GetItemText(i, c) for c in range(2)]
            for i in range(tv.GetItemCount())]
    assert rows == [["bob", "25"], ["carl", "40"]]
    assert interp.globals.get("r") == ["bob", "25"]
    assert interp.globals.get("num") == 1


def test_tree_branches():
    interp, _ = run_ok(
        'create a window called w\nadd a tree called t to w\n'
        'add a branch called root saying "Animals" to t\n'
        'add a leaf saying "Dog" to root\n'
        'add a branch called sub saying "Birds" to root\n'
        'add a leaf saying "Crow" to sub\nshow w\nrun the event loop')
    assert interp.widgets["t"].GetCount() == 4


def test_radio_buttons_and_tristate():
    interp, _ = run_ok(
        'create a window called w\n'
        'add a radio button called rb saying "Small" to w\n'
        'add a radio button called rb2 saying "Big" to w\n'
        "set rb2 value to true\n"
        "add a three state checkbox called cb to w\n"
        'set cb value to "unknown"\nv1 = value in rb2\nv2 = value in cb\n'
        "set cb value to false\nv3 = value in cb\n"
        "show w\nrun the event loop")
    env = interp.globals
    assert env.get("v1") is True
    assert env.get("v2") == "unknown"
    assert env.get("v3") is False
    assert interp.widgets["rb"].GetLabel() == "Small"


def test_pickers():
    interp, _ = run_ok(
        "create a window called w\nadd a font picker called fp to w\n"
        "add a color picker called cp to w\nf = value in fp\n"
        "c = value in cp\nshow w\nrun the event loop")
    env = interp.globals
    assert isinstance(env.get("f"), str) and env.get("f")
    assert env.get("c").startswith("#")


def test_date_picker_value():
    interp, _ = run_ok(
        "create a window called w\nadd a date picker called dp to w\n"
        'set dp value to "2026-01-15"\nd = value in dp\n'
        "show w\nrun the event loop")
    assert interp.globals.get("d") == "2026-01-15"


def test_images_and_scaling():
    import os
    from pathlib import Path
    images = Path(os.path.join(os.path.dirname(os.path.dirname(
        os.path.abspath(__file__))), "examples", "images"))
    logo = (images / "logo.png").as_posix()
    interp, _ = run_ok(
        'create a window called w\nadd an image called pic to w\n'
        f'set pic image to "{logo}"\n'
        "scale the image pic to 32 by 32\nshow w\nrun the event loop")
    bmp = interp.widgets["pic"].GetBitmap()
    assert bmp.IsOk()


def test_scale_without_image_fails_cleanly():
    _, _, err = run_sepl(
        "create a window called w\nadd an image called pic to w\n"
        "scale the image pic to 32 by 32")
    assert err is not None
    assert "image" in str(err).lower()


# ---------------------------------------------------------------- layouts

def test_layouts_and_tabs():
    interp, _ = run_ok(
        "create a window called w\n"
        "create a vertical layout called col in w\n"
        "create a horizontal layout called row in col\n"
        "create a grid layout called formGrid in col\n"
        "create a scrollable layout called scr in col\n"
        "create a tab layout called tabs in col\n"
        'add a tab called t1 saying "Details" to tabs\n'
        'add a tab called t2 saying "More" to tabs\n'
        "set tabs value to 2\nn = value in tabs\n"
        "set the scroll of scr to 10 by 20\ns = scroll in scr\n"
        "remove a tab called t2 from tabs\n"
        "show w\nrun the event loop")
    env = interp.globals
    assert env.get("n") == 2
    assert len(env.get("s")) == 2


def test_alignment_on_add():
    interp, _ = run_ok(
        'create a window called w\n'
        "create a horizontal layout called row in w\n"
        'add a button called b to row aligned right\n'
        "show w\nrun the event loop")
    assert "b" in interp.widgets


# ---------------------------------------------------------------- dialogs

def test_dialog_windows_and_result():
    interp, _ = run_ok(
        'create a window called w\ncreate a dialog called d\n'
        'add a button called okBtn to d\n'
        "when okBtn is clicked:\n    close the window d\n"
        "show d as a dialog\nr = the dialog result")
    assert interp.globals.get("r") == "ok"
    assert "d" not in interp.windows


def test_clipboard_round_trip():
    interp, _ = run_ok('copy "hello" to the clipboard\nv = the clipboard')
    assert interp.globals.get("v") == "hello"


def test_mouse_position_and_cursor():
    interp, _ = run_ok("m = the mouse position\nshow the busy cursor\n"
                       "show the normal cursor")
    assert isinstance(interp.globals.get("m"), list)


def test_focus_navigation():
    run_ok('create a window called w\nadd a text box called tb to w\n'
           "add a button called b to w\nshow w\n"
           "move to the next control in w\n"
           "move to the previous control in w\nrun the event loop")


# ---------------------------------------------------------------- errors

def test_unknown_widget_fails_cleanly():
    _, _, err = run_sepl("say text in nosuchwidget")
    assert err is not None
    assert "python" not in type(err).__name__.lower()


def test_modal_on_plain_window_fails_cleanly():
    _, _, err = run_sepl(
        "create a window called w\nshow w as a dialog")
    assert err is not None
    assert "dialog" in str(err).lower()
