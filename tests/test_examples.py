"""Every example program must parse; GUI examples must build headless."""

import os

import pytest

from conftest import ROOT, run_sepl

EXAMPLES = os.path.join(ROOT, "examples")


def all_examples():
    return sorted(name for name in os.listdir(EXAMPLES)
                  if name.endswith(".se"))


@pytest.mark.parametrize("name", all_examples())
def test_example_parses(name):
    import sepl
    source = open(os.path.join(EXAMPLES, name), encoding="utf-8").read()
    tokens = sepl.Lexer(source).tokenize()
    sepl.Parser(tokens).parse()


@pytest.mark.parametrize("name", [
    "showcase.se", "images.se", "example.se", "calculator.se",
])
def test_gui_example_builds_headless(name):
    if not __import__("conftest").WX_AVAILABLE:
        pytest.skip("wxPython with a display is not available")
    import wx as _wx
    _wx.App.MainLoop = lambda self: 0
    prev = os.getcwd()
    os.chdir(EXAMPLES)
    try:
        source = open(name, encoding="utf-8").read()
        interp, out, err = run_sepl(source)
    finally:
        os.chdir(prev)
    if err is not None and "webkit" in str(err).lower():
        pytest.skip("webkit2gtk not available on this system")
    assert err is None, f"{name}: {err}"


def test_test_suite_example_runs():
    """examples/test.se is the language's own suite: it must fully pass."""
    if not __import__("conftest").WX_AVAILABLE:
        pytest.skip("wxPython with a display is not available")
    import shutil
    import subprocess
    import sys
    env = dict(os.environ, DISPLAY=os.environ.get("DISPLAY", ":99"),
               NO_COLOR="1", PYTHONIOENCODING="utf-8")
    completed = subprocess.run(
        [sys.executable, os.path.join(ROOT, "sepl.py"), "test.se"],
        cwd=EXAMPLES, env=env, capture_output=True, text=True, timeout=300)
    combined = (completed.stdout + completed.stderr)
    assert completed.returncode == 0, combined[-2000:]
    assert "ALL TESTS PASSED" in combined
    assert "failed" not in combined.lower().replace("failed: 0", "")
