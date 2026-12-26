"""Every SEPL code block in the README must parse.

SEPL blocks are fenced with ```sepl; shell blocks, the fill-in-the-blanks
templates and the expression reference tables stay untagged.
"""

import re
from pathlib import Path

import pytest

from conftest import ROOT


def readme_blocks():
    readme = (Path(ROOT) / "README.md").read_text(encoding="utf-8")
    return re.findall(r"```sepl\n(.*?)```", readme, re.S)


def test_readme_exists():
    assert (Path(ROOT) / "README.md").exists()


def test_readme_has_enough_code_blocks():
    assert len(readme_blocks()) >= 35, \
        f"expected the README's tagged SEPL blocks, " \
        f"found {len(readme_blocks())}"


@pytest.mark.parametrize("index", range(len(readme_blocks())))
def test_readme_block_parses(index):
    import sepl
    block = readme_blocks()[index]
    try:
        tokens = sepl.Lexer(block).tokenize()
        sepl.Parser(tokens).parse()
    except sepl.SEPLError as exc:
        pytest.fail(f"README code block {index} does not parse: {exc}\n"
                    f"first line: {block.splitlines()[0]!r}")
