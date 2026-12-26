"""Shared fixtures and helpers for the SEPL pytest suite.

Language tests run everywhere (wx is optional in sepl.py). GUI tests are
skipped automatically when wxPython or a display is unavailable (run
pytest under xvfb-run on CI).
"""

import contextlib
import io
import os
import sys

import pytest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
if ROOT not in sys.path:
    sys.path.insert(0, ROOT)

import sepl  # noqa: E402


def run_sepl(code):
    """Run a snippet in a fresh interpreter. Returns (interp, out, error)."""
    interp = sepl.Interpreter()
    out = io.StringIO()
    err = None
    with contextlib.redirect_stdout(out):
        try:
            sepl.execute_source(code, interp)
        except sepl.SEPLError as exc:
            err = exc
        except Exception as exc:  # raw Python errors are failures in waiting
            err = exc
    return interp, out.getvalue(), err


def run_ok(code):
    """Run a snippet that must succeed; returns (interp, out)."""
    interp, out, err = run_sepl(code)
    assert err is None, f"snippet failed: {err}"
    return interp, out


def parse_only(code):
    """Lex and parse a snippet; returns the AST (raises SEPLParseError)."""
    tokens = sepl.Lexer(code).tokenize()
    return sepl.Parser(tokens).parse()


def click(widget):
    """Fire a button's click handler in-process (real wx, no event loop)."""
    import wx

    event = wx.CommandEvent(wx.EVT_BUTTON.typeId, widget.GetId())
    event.SetEventObject(widget)
    widget.ProcessEvent(event)


def _wx_display_available():
    if sys.platform.startswith("linux") and not os.environ.get("DISPLAY"):
        return False
    return True


WX_AVAILABLE = sepl.wx is not None and _wx_display_available()

if WX_AVAILABLE:
    import wx  # noqa: E402

    wx.App.MainLoop = lambda self: 0

    def _instant_show_modal(self):
        return wx.ID_OK

    wx.Dialog.ShowModal = _instant_show_modal


requires_wx = pytest.mark.skipif(
    not WX_AVAILABLE, reason="wxPython with a display is not available")


@pytest.fixture()
def tmp_files(tmp_path, monkeypatch):
    """Run the test inside a fresh temporary directory."""
    monkeypatch.chdir(tmp_path)
    return tmp_path
