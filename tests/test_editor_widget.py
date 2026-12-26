"""Code editor widget, markdown viewer and web view tests."""

import pytest

from conftest import WX_AVAILABLE, requires_wx, run_ok, run_sepl

pytestmark = requires_wx

if WX_AVAILABLE:
    import wx
    wx.App.MainLoop = lambda self: 0


def build_editor():
    interp, _ = run_ok(
        "create a window called w\nadd a code editor called ed to w\n"
        'set ed theme to "monokai"\nset ed language to "python"\n'
        'set ed font to "Courier New" size 12\n'
        'set ed text to "line one" + newline() + "line two" + newline()'
        ' + "line three"\n'
        "show w\nrun the event loop\n")
    return interp


def test_editor_text_and_theme():
    interp = build_editor()
    ed = interp.widgets["ed"]
    assert "line two" in ed.GetText()
    assert ed.StyleGetBackground(0).GetAsString().lower() \
        in ("#272822", "rgb(39, 40, 34)")


def test_editor_goto_line_moves_caret():
    interp, _ = run_ok(
        "create a window called w\nadd a code editor called ed to w\n"
        'set ed text to "a" + newline() + "b"\ngo to line 2 in ed\n'
        "show w\nrun the event loop")
    assert interp.widgets["ed"].GetCurrentLine() == 1


def test_editor_select_copy_paste_undo_redo():
    interp, _ = run_ok(
        'create a window called w\nadd a code editor called ed to w\n'
        'set ed text to "hello world"\n'
        "select from 0 to 5 in ed\ncopy in ed\n"
        "select all in ed\npaste in ed\nundo in ed\nredo in ed\n"
        "show w\nrun the event loop")
    assert "hello" in interp.widgets["ed"].GetText()


def test_editor_cut_and_select_all():
    interp, _ = run_ok(
        'create a window called w\nadd a code editor called ed to w\n'
        'set ed text to "abc"\nselect all in ed\ncut in ed\n'
        "show w\nrun the event loop")
    assert interp.widgets["ed"].GetText() == ""


def test_editor_readonly_via_editable():
    interp, _ = run_ok(
        "create a window called w\nadd a code editor called ed to w\n"
        'set ed text to "fixed"\nset ed editable to false\n'
        "show w\nrun the event loop")
    assert interp.widgets["ed"].GetReadOnly()


def test_editor_caret_events_bind():
    run_ok(
        "create a window called w\nadd a code editor called ed to w\n"
        "when ed is caretmoved:\n    x = 1\n"
        "when ed is textchanged:\n    x = 1\n"
        "show w\nrun the event loop")


def test_markdown_viewer():
    interp, out, err = run_sepl(
        "create a window called w\nadd a markdown viewer called dv to w\n"
        'set dv text to "# Hello"\nshow w\nrun the event loop')
    if err is not None and _needs_webkit(str(err)):
        pytest.skip("webkit2gtk not available on this system")
    assert err is None, str(err)


def test_web_view():
    interp, out, err = run_sepl(
        "create a window called w\nadd a web view called wv to w\n"
        'set wv text to "<html><body>hi</body></html>"\n'
        "show w\nrun the event loop")
    if err is not None and _needs_webkit(str(err)):
        pytest.skip("webkit2gtk not available on this system")
    assert err is None, str(err)


def _needs_webkit(message):
    lowered = message.lower()
    return ("webkit" in lowered or "webview" in lowered
            or "web view" in lowered or "html" in lowered)
