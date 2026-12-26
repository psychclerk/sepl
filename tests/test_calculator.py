"""End-to-end test of examples/calculator.se, driven by synthesized clicks."""

import os

from conftest import WX_AVAILABLE, requires_wx, run_ok, click

pytestmark = requires_wx

EXAMPLES = os.path.join(os.path.dirname(os.path.dirname(
    os.path.abspath(__file__))), "examples")
SOURCE = open(os.path.join(EXAMPLES, "calculator.se"),
              encoding="utf-8").read()


def build():
    prev = os.getcwd()
    os.chdir(EXAMPLES)
    try:
        interp, _ = run_ok(SOURCE)
    finally:
        os.chdir(prev)
    return interp


def display(interp):
    return interp.widgets["displayBox"].GetValue()


def press(interp, *names):
    for name in names:
        click(interp.widgets[name])


def test_first_calculation():
    interp = build()
    press(interp, "btn1", "btnAdd", "btn2", "btnEquals")
    assert display(interp) == "3"


def test_operate_on_the_result():
    interp = build()
    press(interp, "btn1", "btnAdd", "btn2", "btnEquals")
    press(interp, "btnMultiply", "btn6", "btnEquals")
    assert display(interp) == "18"


def test_division_and_clear():
    interp = build()
    press(interp, "btn8", "btnDivide", "btn2", "btnEquals")
    assert display(interp) == "4"
    press(interp, "btnClear")
    assert display(interp) == "0"


def test_decimal_entry():
    interp = build()
    press(interp, "btn1", "btnDot", "btn5", "btnAdd", "btn2", "btnEquals")
    assert display(interp) == "3.5"
