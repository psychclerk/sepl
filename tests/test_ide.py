"""Visual IDE (sepl_ide.py) tests: components, generators, round-trips.

These only exercise the parts that do not need an event loop, but they do
import wx (sepl_ide imports it at load time), so they need wxPython
installed — no display required.
"""

import os

import pytest

from conftest import ROOT

sepl_ide = pytest.importorskip("sepl_ide")

import sepl  # noqa: E402

EXAMPLES = os.path.join(ROOT, "examples")


def all_component_ids():
    return sorted(sepl_ide.COMPONENTS)


def test_no_duplicate_component_ids():
    import re
    source = open(os.path.join(ROOT, "sepl_ide.py"),
                  encoding="utf-8").read()
    ids = re.findall(r'_reg\(_c\("([a-z_0-9]+)"', source)
    assert len(ids) == len(set(ids)), \
        f"duplicate component ids: {sorted(i for i in ids if ids.count(i) > 1)}"


@pytest.mark.parametrize("cid", all_component_ids())
def test_component_generates_sepl(cid):
    comp = sepl_ide.COMPONENTS[cid]
    if cid == "raw" or comp["block"]:
        pytest.skip("raw/block components generate with user data")
    fields = {}
    for spec in comp["fields"]:
        fields[spec[0]] = spec[2] if len(spec) > 2 else ""
    line = comp["gen"](fields)
    assert line and line.strip(), f"{cid} generated an empty line"
    if cid in ("otherwise", "receive", "receive_default", "add_column",
               "update_set"):
        pytest.skip("valid only inside a block")
    try:
        sepl.Parser(sepl.Lexer(line).tokenize()).parse()
    except sepl.SEPLError as exc:
        pytest.fail(f"component {cid} generates invalid SEPL: {exc}\n"
                    f"line: {line!r}")


@pytest.mark.parametrize("name", [
    "showcase.se", "calculator.se", "editor.se", "editor1.se",
    "example.se", "images.se", "test.se",
])
def test_example_imports_and_round_trips(name):
    source = open(os.path.join(EXAMPLES, name), encoding="utf-8").read()
    steps = sepl_ide.import_source(source)
    assert steps, f"{name} imported to no steps"
    code = sepl_ide.steps_to_code(steps)
    try:
        sepl.Parser(sepl.Lexer(code).tokenize()).parse()
    except sepl.SEPLError as exc:
        pytest.fail(f"{name} round-trip does not parse: {exc}")


def test_import_preserves_statements():
    """A simple program must survive import -> code unchanged in meaning."""
    source = (
        'create a window called w\n'
        'set its title to "Demo"\n'
        'set its size to 400 by 300\n'
        'add a button called b to w\n'
        'set b caption to "Go"\n'
        'when b is clicked:\n'
        '    set b caption to "Done"\n'
        'show w\n'
        'run the event loop\n')
    steps = sepl_ide.import_source(source)
    code = sepl_ide.steps_to_code(steps)
    sepl.Parser(sepl.Lexer(code).tokenize()).parse()
    for needed in ("create a window called w",
                   'set its title to "Demo"',
                   "add a button called b to w",
                   'set b caption to "Go"',
                   "when b is clicked:",
                   'set b caption to "Done"',
                   "show w",
                   "run the event loop"):
        assert needed in code, f"round-trip lost: {needed!r}"
