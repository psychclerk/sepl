"""Statusbar and toolbar tests."""

import pytest

from conftest import WX_AVAILABLE, requires_wx, run_ok, run_sepl

pytestmark = requires_wx

if WX_AVAILABLE:
    import wx
    wx.App.MainLoop = lambda self: 0


def test_statusbar_fields_and_reads():
    interp, _ = run_ok(
        "create a window called w\n"
        "add a statusbar called sb on w with 3 fields\n"
        'set sb text to "Ready"\nset sb text to "Ln 1" in field 2\n'
        'set sb text to "12:00" in field 3\n'
        'set sb field widths to [-1, 120, 90]\n'
        'f1 = text in sb\nf2 = field 2 of sb\nf3 = field 3 of sb\n'
        "show w\nrun the event loop")
    env = interp.globals
    assert env.get("f1") == "Ready"
    assert env.get("f2") == "Ln 1"
    assert env.get("f3") == "12:00"
    frame = interp.windows["w"]
    bar = frame.GetStatusBar()
    assert bar.GetFieldsCount() == 3


def test_statusbar_field_widths_applied():
    interp, _ = run_ok(
        "create a window called w\n"
        "add a statusbar called sb on w with 2 fields\n"
        "set sb field widths to [-1, 150]\nshow w\nrun the event loop")
    bar = interp.windows["w"].GetStatusBar()
    widths = []
    for i in range(bar.GetFieldsCount()):
        widths.append(bar.GetStatusWidth(i) if hasattr(bar, "GetStatusWidth")
                      else bar.GetSizes()[i][1])
    assert widths[1] == 150


def test_toolbar_tools_and_tooltips():
    interp, _ = run_ok(
        "create a window called w\nadd a toolbar called tb on w\n"
        'add a tool called saveTool saying "Save" with icon "save"'
        " to tb:\n    x = 1\nadd a separator to tb\n"
        'set saveTool tooltip to "Saves the file"\n'
        "show w\nrun the event loop")
    assert interp.widgets["saveTool"].GetLongHelp() == "Saves the file"


def test_menu_items_checkable_radio_enable():
    interp, _ = run_ok(
        'create a window called w\nadd a menu called m saying "M"\n'
        'add a checkable menu item called wrapItem saying "Wrap" to m:\n'
        "    x = 1\n"
        'add a radio menu item called r1 saying "One" to m:\n    x = 1\n'
        'add a radio menu item called r2 saying "Two" to m:\n    x = 1\n'
        "set r2 value to true\nset wrapItem checked to true\n"
        "set wrapItem enabled to false\n"
        'set wrapItem text to "Wrap text"\n'
        'set wrapItem tooltip to "toggle wrap"\n'
        "v1 = value in wrapItem\nv2 = value in r2\n"
        "show w\nrun the event loop")
    env = interp.globals
    assert env.get("v1") is True
    assert env.get("v2") is True
    item = interp.menu_items["wrapItem"]
    assert item.GetItemLabelText() == "Wrap text"
    assert not item.IsEnabled()


def test_remove_menu_item():
    interp, _ = run_ok(
        'create a window called w\nadd a menu called m saying "M"\n'
        'add a menu item called goneItem saying "Gone" to m:\n    x = 1\n'
        "remove the menu item goneItem\nshow w\nrun the event loop")
    assert "goneItem" not in interp.menu_items


def test_submenu_and_separator():
    run_ok(
        'create a window called w\nadd a menu called m saying "M"\n'
        'add a submenu called sub saying "Recent" to m\n'
        'add a menu item saying "a.se" to sub:\n    x = 1\n'
        "add a menu separator to m\nshow w\nrun the event loop")
