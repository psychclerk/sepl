"""GUI event tests: when/bind handlers, timers, state and drop events."""

import pytest

from conftest import WX_AVAILABLE, requires_wx, run_ok, run_sepl, click

pytestmark = requires_wx

if WX_AVAILABLE:
    import wx
    wx.App.MainLoop = lambda self: 0


def test_click_handler_runs():
    interp, _ = run_ok(
        "create a window called w\nadd a button called b to w\n"
        "clicked = false\nwhen b is clicked:\n    clicked = true\n"
        "show w\nrun the event loop")
    click(interp.widgets["b"])
    assert interp.globals.get("clicked") is True


def test_bind_shorthand():
    interp, _ = run_ok(
        "create a window called w\nadd a button called b to w\n"
        "clicked = false\nbind b to clicked:\n    clicked = true\n"
        "show w\nrun the event loop")
    click(interp.widgets["b"])
    assert interp.globals.get("clicked") is True


def test_entered_handler_reads_the_text():
    interp, _ = run_ok(
        'create a window called w\nadd a text box called tb to w\n'
        "set tb text to \"typed\"\nmsg = \"\"\n"
        "when tb is entered:\n    msg = text in tb\n"
        "show w\nrun the event loop")
    tb = interp.widgets["tb"]
    event = wx.CommandEvent(wx.EVT_TEXT_ENTER.typeId, tb.GetId())
    event.SetEventObject(tb)
    tb.ProcessEvent(event)
    assert interp.globals.get("msg") == "typed"


def test_changed_handlers():
    interp, _ = run_ok(
        "create a window called w\nadd a checkbox called cb to w\n"
        'add a three state checkbox called cb3 to w\n'
        "add a radio button called rb to w\n"
        "seen = \"\"\nwhen cb is changed:\n    seen = seen + \"c\"\n"
        "when cb3 is changed:\n    seen = seen + \"3\"\n"
        "when rb is changed:\n    seen = seen + \"r\"\n"
        "show w\nrun the event loop")
    for name, type_id in (("cb", wx.EVT_CHECKBOX.typeId),
                          ("cb3", wx.EVT_CHECKBOX.typeId),
                          ("rb", wx.EVT_RADIOBUTTON.typeId)):
        widget = interp.widgets[name]
        event = wx.CommandEvent(type_id, widget.GetId())
        event.SetEventObject(widget)
        widget.ProcessEvent(event)
    assert interp.globals.get("seen") == "c3r"


def test_list_selection_handler():
    interp, _ = run_ok(
        'create a window called w\nadd a list called lb to w\n'
        'set lb items to ["a", "b", "c"]\nset lb value to "b"\n'
        'picked = ""\n'
        "when lb is changed:\n    picked = selection in lb\n"
        "show w\nrun the event loop")
    lb = interp.widgets["lb"]
    event = wx.CommandEvent(wx.EVT_LISTBOX.typeId, lb.GetId())
    event.SetEventObject(lb)
    event.SetString("b")
    event.SetInt(1)
    lb.ProcessEvent(event)
    assert interp.globals.get("picked") == "b"


def test_window_events_bind_cleanly():
    run_ok(
        "create a window called w\nshow w\n"
        "when w is resized:\n    x = 1\n"
        "when w is rightclicked:\n    x = 1\n"
        "when w is activated:\n    x = 1\n"
        "when w is deactivated:\n    x = 1\n"
        "when w is minimized:\n    x = 1\n"
        "when w is restored:\n    x = 1\n"
        "when the app is idle:\n    x = 1\n"
        "when files are dropped on w:\n    x = 1\n"
        "run the event loop")


def test_tree_expand_collapse_events():
    run_ok(
        'create a window called w\nadd a tree called t to w\n'
        'add a branch called root saying "A" to t\n'
        "when t is expanded:\n    x = 1\n"
        "when t is collapsed:\n    x = 1\n"
        "show w\nrun the event loop")


def test_close_handler_and_veto():
    interp, _ = run_ok(
        "create a window called w\nlocked = true\n"
        "when w is closed:\n    if locked:\n        cancel the close\n"
        "    otherwise:\n        locked = false\n"
        "show w\nrun the event loop")
    frame = interp.windows["w"]
    frame.Close()
    assert interp._close_was_vetoed is True
    interp.globals["locked"] = False
    frame.Close()
    assert interp._close_was_vetoed is False


def test_error_inside_handler_is_contained():
    interp, _ = run_ok(
        "create a window called w\nadd a button called b to w\n"
        "when b is clicked:\n    x = tointeger(\"bad\")\n"
        "show w\nrun the event loop")
    click(interp.widgets["b"])


def test_timers_register_and_stop():
    interp, _ = run_ok(
        "after 500 milliseconds:\n    x = 1\n"
        "every 2 seconds called ticker:\n    x = 1\n")
    assert "ticker" in interp.timers
    run_ok("every 2 seconds called t2:\n    x = 1\nstop the timer t2")
    interp2, _, err = run_sepl("stop the timer nosuchtimer")
    assert err is not None


def test_unknown_event_fails_cleanly():
    _, _, err = run_sepl(
        "create a window called w\nadd a button called b to w\n"
        "when b is nonsuchevent:\n    x = 1")
    assert err is not None
    assert "event" in str(err).lower()
