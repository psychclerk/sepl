"""
SEPL - Structured English Programming Language
Interpreter implementation in Python (Version 0.4.70 — GUI, editor, JIT and visual IDE)
"""

from __future__ import annotations
import re
import sys
sys.dont_write_bytecode = True
import os
import math
import time
import datetime
import importlib
import sqlite3
import shutil
import random
import subprocess
import tempfile
import webbrowser
from dataclasses import dataclass, field
from typing import Any, Optional, List, Dict, Tuple
try:
    import wx
    try:
        import wx.html2
    except Exception:
        pass
except ImportError:
    wx = None


# ============================================================================
# ERRORS
# ============================================================================

def _error_color_enabled() -> bool:
    if os.environ.get("NO_COLOR"):
        return False
    try:
        return sys.stderr.isatty()
    except Exception:
        return False


def _colorize_error_text(text: str) -> str:
    lines = text.split("\n")
    if lines and lines[0].startswith("SEPL Error:"):
        head, sep, rest = lines[0].partition(":")
        lines[0] = "\033[1;31m" + head + sep + "\033[0m\033[1m" + rest + "\033[0m"
    return "\n".join(lines)


class SEPLError(Exception):
    def __init__(self, message: str, line: Optional[int] = None,
                 instruction: Optional[str] = None, correction: Optional[str] = None,
                 col: Optional[int] = None, code: Optional[str] = None):
        self.line = line
        self.col = col
        self.code = code
        self.instruction = instruction
        self.correction = correction
        self.task_stack: Optional[List[Any]] = None
        self.source_lines: Optional[List[str]] = None
        super().__init__(message)

    def _default_code(self) -> str:
        if isinstance(self, SEPLParseError):
            return "E1000"
        if isinstance(self, SEPLRaisedError):
            return "E5000"
        return "E2100"

    def format(self, source_lines: Optional[List[str]] = None,
               color: Optional[bool] = None) -> str:
        if color is None:
            color = _error_color_enabled()

        def paint(text: str, *codes: int) -> str:
            if not color or not text:
                return text
            return "\033[" + ";".join(str(c) for c in codes) + "m" + text + "\033[0m"

        code = self.code or self._default_code()
        parts = [paint(f"[{code}] SEPL Error:", 1, 31) + " " + paint(str(self), 1)]
        if self.line is not None:
            parts.append(f"  {paint('Line:', 1)} {self.line}")
        if self.col is not None:
            parts.append(f"  {paint('Column:', 1)} {self.col}")
        if self.instruction:
            parts.append(f"  {paint('Instruction:', 1)} {self.instruction}")
        if self.correction:
            parts.append(f"  {paint('Expected:', 1)} {self.correction}")
        if source_lines and self.line is not None:
            lo = max(1, self.line - 1)
            hi = min(len(source_lines), self.line + 1)
            width = max(len(str(hi)), len(str(self.line)))
            source_parts = [paint("  Source:", 1)]
            for n in range(lo, hi + 1):
                text = source_lines[n - 1].rstrip("\r\n")
                marker = ">" if n == self.line else " "
                gutter = paint(f"{n:>{width}} |", 2)
                if n == self.line:
                    marker = paint(">", 1, 94)
                else:
                    marker = paint(marker, 2)
                source_parts.append(f"  {marker} {gutter} {text}")
            if self.col is not None:
                col = max(1, self.col)
            else:
                col = len(text.lstrip()) + 1 if text.strip() else 1
            caret_line = "  " + paint(" " * (width + 3) + "|", 2) + " " \
                + " " * (col - 1) + paint("^", 1, 31)
            source_parts.append(caret_line)
            parts.extend(source_parts)
        if self.task_stack:
            stack_parts = [paint("  Call stack:", 1)]
            for entry in self.task_stack:
                if isinstance(entry, tuple):
                    name, call_line = entry
                    if call_line:
                        stack_parts.append(paint(f"    in task '{name}' (line {call_line})", 2))
                    else:
                        stack_parts.append(paint(f"    in task '{name}'", 2))
                else:
                    stack_parts.append(paint(f"    in task '{entry}'", 2))
            parts.extend(stack_parts)
        return "\n".join(parts)


class SEPLParseError(SEPLError):
    pass


class SEPLRuntimeError(SEPLError):
    pass


class SEPLRaisedError(SEPLError):
    pass


# ============================================================================
# LEXER
# ============================================================================

KEYWORDS = {
    # structure
    "create", "program", "called", "module", "class", "task",
    "define", "as", "receive", "return", "call",
    # io
    "say", "ask", "for", "answer", "number", "text", "boolean",
    # control
    "if", "otherwise", "repeat", "times", "while", "until",
    "each", "in", "skip", "this", "repetition", "stop", "repeating",
    # logic
    "and", "or", "not",
    # values
    "true", "false", "nothing",
    # collections
    "list", "dictionary", "add", "remove", "from", "to", "set",
    "clear", "sort", "reverse", "first", "last", "of", "items",
    "contains", "keys", "values", "has", "key",
    # errors
    "try", "an", "error", "occurs", "raise", "saying",
    # files
    "read", "the", "file", "write", "append", "exists",
    # modules
    "use", "import", "menu", "submenu",
    # editing
    "undo", "redo", "cut", "copy", "paste", "select",
    "aligned", "center",
    # types
    "convert",
    # oop
    "give", "it", "property", "new", "constructor", "extends",
    # gui
    "window", "button", "label", "box", "heading", "layout", "draw",
    "vertical", "horizontal", "grid", "scrollable", "tab",
    "its", "title", "size", "by", "show", "caption", "when",
    "clicked", "entered", "run", "event", "loop", "bind",
    # database
    "open", "database", "table", "column", "find", "all", "whose",
    "is", "change", "query", "parameters",
    # common
    "with", "default", "value", "current", "directory",
    # output colors and screen
    "cls", "close", "red", "green", "blue", "yellow", "magenta", "cyan",
    "white", "black", "gray", "brightred", "brightgreen", "brightblue",
    "brightyellow", "brightmagenta", "brightcyan", "brightwhite",
}

_IDENT_START = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_")
_IDENT_CONT = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789")
_DIGITS = frozenset("0123456789")
_WS = frozenset(" \t")
_SINGLE_OPS = frozenset("+-*/%^=<>!():")

ANSI_COLORS = {
    "black": 30, "red": 31, "green": 32, "yellow": 33,
    "blue": 34, "magenta": 35, "cyan": 36, "white": 37,
    "gray": 90, "brightblack": 90, "brightred": 91, "brightgreen": 92,
    "brightyellow": 93, "brightblue": 94, "brightmagenta": 95,
    "brightcyan": 96, "brightwhite": 97,
}

# Tracks the interpreter that currently owns the process-wide GUI event loop
# and the main windows of every active loop. A program started with
# runProgram()/runJIT() from another SEPL program (e.g. the editor), or a
# second `run the event loop` inside the same program (e.g. a preview
# window), must not touch windows belonging to the outer program/loop.
_SEPL_EVLOOP_STATE = {"owner": None, "loops": []}

# wx allows only one wx.App per process. It is shared by every interpreter,
# so a program run from another program (e.g. the editor) never creates a
# second app — which would deregister the first and leave wx without an app
# once the child interpreter goes away.
_SEPL_WX_APP = {"app": None}


@dataclass
class Token:
    type: str
    value: Any
    line: int
    col: int


class Lexer:
    def __init__(self, source: str):
        self.source = source
        self.lines = source.split("\n")
        self.tokens: List[Token] = []
        self.indent_stack = [0]
        self.paren_depth = 0

    def tokenize(self) -> List[Token]:
        for i, line in enumerate(self.lines, start=1):
            self._tokenize_line(line, i)
        nlines = len(self.lines)
        tokens_append = self.tokens.append
        stack = self.indent_stack
        while len(stack) > 1:
            stack.pop()
            tokens_append(Token("DEDENT", None, nlines, 0))
        tokens_append(Token("EOF", None, nlines, 0))
        return self.tokens

    def _tokenize_line(self, line: str, line_num: int):
        stripped = line.strip()
        if not stripped or stripped.startswith("#") \
                or stripped.lower().startswith("note that"):
            return

        indent = len(line) - len(line.lstrip(" "))
        if indent % 4 != 0:
            raise SEPLParseError(
                "Invalid indentation", line_num, line.strip(),
                "Indentation must be a multiple of 4 spaces"
            )

        if self.paren_depth == 0:
            if indent > self.indent_stack[-1]:
                self.indent_stack.append(indent)
                self.tokens.append(Token("INDENT", indent, line_num, 0))
            else:
                while indent < self.indent_stack[-1]:
                    self.indent_stack.pop()
                    self.tokens.append(Token("DEDENT", None, line_num, 0))
                if indent != self.indent_stack[-1]:
                    raise SEPLParseError(
                        "Inconsistent indentation", line_num, line.strip(),
                        "Indentation must match a previous block level"
                    )

        pos = indent
        n = len(line)
        tokens_append = self.tokens.append
        Token_ = Token
        while pos < n:
            ch = line[pos]
            if ch in _WS:
                pos += 1
                continue
            if ch == "#":
                break
            if ch == '"':
                end = pos + 1
                buf = []
                buf_append = buf.append
                while end < n and line[end] != '"':
                    c = line[end]
                    if c == "\\" and end + 1 < n:
                        nxt = line[end + 1]
                        if nxt == "n":
                            buf_append("\n")
                        elif nxt == "t":
                            buf_append("\t")
                        elif nxt == "r":
                            buf_append("\r")
                        elif nxt in ('\\', '"'):
                            buf_append(nxt)
                        else:
                            # unknown escape: keep the backslash
                            # (Windows paths survive)
                            buf_append(c)
                            buf_append(nxt)
                        end += 2
                    else:
                        buf_append(c)
                        end += 1
                if end >= n:
                    raise SEPLParseError("Unterminated string", line_num, line.strip(),
                                         "Add closing quote")
                tokens_append(Token_("STRING", "".join(buf), line_num, pos))
                pos = end + 1
                continue
            if ch in _DIGITS or (ch == "-" and pos + 1 < n and line[pos + 1] in _DIGITS
                                 and (pos == 0 or line[pos - 1] in " (,=<>+-*/%")):
                start = pos
                if ch == "-":
                    pos += 1
                while pos < n and (line[pos] in _DIGITS or line[pos] == "."):
                    pos += 1
                val = line[start:pos]
                num = float(val) if "." in val else int(val)
                tokens_append(Token_("NUMBER", num, line_num, start))
                continue
            if ch in _IDENT_START:
                start = pos
                while pos < n and line[pos] in _IDENT_CONT:
                    pos += 1
                word = line[start:pos]
                low = word.lower()
                if low in KEYWORDS:
                    tokens_append(Token_("KEYWORD", low, line_num, start))
                else:
                    tokens_append(Token_("IDENT", word, line_num, start))
                continue
            if pos + 1 < n and line[pos:pos + 2] in ("==", "!=", ">=", "<=", "->"):
                op = line[pos:pos + 2]
                tokens_append(Token_("OP", op, line_num, pos))
                pos += 2
                continue
            if ch in "+-*/%^=<>()[],:{}.":
                if ch == "(":
                    self.paren_depth += 1
                elif ch == ")":
                    pd = self.paren_depth - 1
                    self.paren_depth = pd if pd > 0 else 0
                tokens_append(
                    Token_("OP" if ch in _SINGLE_OPS else "PUNCT", ch, line_num, pos)
                )
                pos += 1
                continue
            raise SEPLParseError(
                f"Unexpected character '{ch}'", line_num, line.strip(),
                "Remove or escape the character"
            )


# ============================================================================
# AST NODES
# ============================================================================

@dataclass
class Node:
    line: int


@dataclass
class Program(Node):
    name: Optional[str]
    body: List[Node]


@dataclass
class CancelClose(Node):
    pass


@dataclass
class Assign(Node):
    target: Any
    value: Node


@dataclass
class ConstantDef(Node):
    value: Node
    name: str


@dataclass
class Say(Node):
    value: Node
    color: Optional[str] = None
    ending: Optional[Node] = None
    color_expr: Optional[Node] = None


@dataclass
class ImportModule(Node):
    name: str
    alias: Optional[str] = None


@dataclass
class FromImport(Node):
    module: str
    names: List[Tuple[str, Optional[str]]]


@dataclass
class Cls(Node):
    pass


@dataclass
class CloseWindow(Node):
    name: str


@dataclass
class Ask(Node):
    prompt: Node
    target_var: Optional[str] = None
    typed: Optional[str] = None


@dataclass
class If(Node):
    branches: List[Tuple[Node, List[Node]]]
    otherwise: Optional[List[Node]]


@dataclass
class RepeatTimes(Node):
    count: Node
    body: List[Node]


@dataclass
class RepeatWhile(Node):
    condition: Node
    body: List[Node]


@dataclass
class RepeatUntil(Node):
    condition: Node
    body: List[Node]


@dataclass
class ForEach(Node):
    var: str
    collection: Node
    body: List[Node]


@dataclass
class Skip(Node):
    pass


@dataclass
class StopLoop(Node):
    pass


@dataclass
class TaskDef(Node):
    name: str
    params: List[Tuple[str, Optional[Node]]]
    body: List[Node]


@dataclass
class Return(Node):
    value: Optional[Node]


@dataclass
class CallStatement(Node):
    call: Node


@dataclass
class CallExpr(Node):
    name: str
    args: List[Node]
    module: Optional[str] = None
    kwargs: Dict[str, Node] = field(default_factory=dict)


@dataclass
class MethodCall(Node):
    obj: Node
    method: str
    args: List[Node]
    kwargs: Dict[str, Node] = field(default_factory=dict)


@dataclass
class BinOp(Node):
    op: str
    left: Node
    right: Node


@dataclass
class UnaryOp(Node):
    op: str
    operand: Node


@dataclass
class Literal(Node):
    value: Any


@dataclass
class Identifier(Node):
    name: str
    col: Optional[int] = None


@dataclass
class ListLiteral(Node):
    items: List[Node]


@dataclass
class DictLiteral(Node):
    items: List[Tuple[Node, Node]]


@dataclass
class ListCreate(Node):
    name: str


@dataclass
class DictCreate(Node):
    name: str


@dataclass
class ListAdd(Node):
    value: Node
    list_var: str

@dataclass
class ListSetItem(Node):
    list_var: str
    index: Node
    value: Node



@dataclass
class ListRemove(Node):
    value: Node
    list_var: str


@dataclass
class ListClear(Node):
    list_var: str


@dataclass
class ListSort(Node):
    list_var: str
    reverse: bool = False


@dataclass
class ListAccess(Node):
    target: Node
    index: Node


@dataclass
class ListFirst(Node):
    target: Node


@dataclass
class ListLast(Node):
    target: Node


@dataclass
class ListCount(Node):
    target: Node


@dataclass
class DictSet(Node):
    key: Node
    dict_var: str
    value: Node


@dataclass
class DictGet(Node):
    key: Node
    dict_var: str


@dataclass
class IndexGet(Node):
    target: Node
    index: Node


@dataclass
class DictRemove(Node):
    key: Node
    dict_var: str


@dataclass
class RemoveTab(Node):
    name: str
    notebook: str


@dataclass
class DictContains(Node):
    key: Node
    dict_var: str


@dataclass
class DictKeys(Node):
    dict_var: str


@dataclass
class DictValues(Node):
    dict_var: str


@dataclass
class DictHasKey(Node):
    key: Node
    dict_var: str


@dataclass
class DictAddEntry(Node):
    key: Node
    value: Node
    dict_var: str


@dataclass
class EditorEditOp(Node):
    widget: str
    op: str


@dataclass
class Try(Node):
    body: List[Node]
    handler_var: Optional[str]
    handler: List[Node]


@dataclass
class Raise(Node):
    message: Node


@dataclass
class Convert(Node):
    value: Node
    target_type: str


@dataclass
class FileRead(Node):
    path: Node


@dataclass
class FileWrite(Node):
    value: Node
    path: Node


@dataclass
class FileAppend(Node):
    value: Node
    path: Node


@dataclass
class FileExists(Node):
    path: Node


@dataclass
class UseModule(Node):
    name: str


@dataclass
class ModuleDef(Node):
    name: str
    body: List[Node]


@dataclass
class ClassDef(Node):
    name: str
    properties: List[str]
    methods: List[TaskDef]
    parent: Optional[str] = None
    constructor: Optional[TaskDef] = None


@dataclass
class CreateObject(Node):
    class_name: str
    var_name: str
    args: List[Node] = None
    kwargs: Dict[str, Node] = field(default_factory=dict)


@dataclass
class AttributeAccess(Node):
    obj: Node
    attr: str


@dataclass
class AttributeAssign(Node):
    obj: Node
    attr: str
    value: Node


@dataclass
class CreateWindow(Node):
    name: str
    is_dialog: bool = False


@dataclass
class SetWindowProperty(Node):
    window: str
    prop: str
    value: Any


@dataclass
class ShowWindow(Node):
    name: str
    modal: bool = False


@dataclass
class HideControl(Node):
    name: str


@dataclass
class FocusControl(Node):
    name: str


@dataclass
class DestroyControl(Node):
    name: str


@dataclass
class WindowState(Node):
    name: str
    action: str  # maximize | minimize | restore


@dataclass
class TimerAfter(Node):
    name: str
    duration: Any
    body: List[Node]


@dataclass
class TimerEvery(Node):
    name: str
    duration: Any
    body: List[Node]


@dataclass
class StopTimer(Node):
    name: str


@dataclass
class ShowMenuPopup(Node):
    menu: str


@dataclass
class BusyCursor(Node):
    busy: bool


@dataclass
class CopyToClipboard(Node):
    value: Any


@dataclass
class ListViewSetRow(Node):
    target: str
    row: Any
    values: Any


@dataclass
class ListRemoveRow(Node):
    target: str
    row: Any


@dataclass
class ListInsertItem(Node):
    target: str
    value: Any
    pos: Any


@dataclass
class ListSortColumn(Node):
    target: str
    column: Any


@dataclass
class MenuRemoveItem(Node):
    name: str


@dataclass
class SetScrollPos(Node):
    target: str
    x: Any
    y: Any


@dataclass
class ScaleImageWidget(Node):
    name: str
    w: Any
    h: Any


@dataclass
class NavigateFocus(Node):
    window: str
    forward: bool


@dataclass
class WhenDropped(Node):
    widget: str
    body: List[Node]


@dataclass
class AddControl(Node):
    control_type: str
    name: str
    window_or_layout: str
    text: Optional[str] = None
    align: Optional[str] = None
    date_format: Optional[str] = None


@dataclass
class CenterWindow(Node):
    name: str


@dataclass
class SetControlProperty(Node):
    control: str
    prop: str
    value: Node
    align: str = ""


@dataclass
class WhenClicked(Node):
    control: str
    body: List[Node]


@dataclass
class CreateLayout(Node):
    layout_type: str
    name: str
    parent: Optional[str] = None


@dataclass
class AddToLayout(Node):
    item: str
    layout: str


@dataclass
class SetWindowLayout(Node):
    window: str
    layout: str


@dataclass
class ReadControlText(Node):
    control: str


@dataclass
class ReadWindowInfo(Node):
    which: str
    target: str


@dataclass
class ReadWindowState(Node):
    which: str
    target: str


@dataclass
class ReadItemCount(Node):
    target: str


@dataclass
class ReadSelectedRow(Node):
    target: str
    which: str  # row | number | text


@dataclass
class ReadStatusField(Node):
    target: str
    field: Any


@dataclass
class ReadClipboard(Node):
    pass


@dataclass
class ReadMousePosition(Node):
    pass


@dataclass
class ReadDroppedFiles(Node):
    pass


@dataclass
class ReadDialogResult(Node):
    pass


@dataclass
class ReadControlValue(Node):
    control: str

@dataclass
class ReadSelection(Node):
    control: str


@dataclass
class ReadCaret(Node):
    control: str
    part: str


@dataclass
class ReadCanvasMouse(Node):
    target: str


@dataclass
class ReadCanvasKey(Node):
    target: str
    what: str = "key"  # key / shift


@dataclass
class DrawOn(Node):
    target: str
    kind: str  # rectangle / circle / line / text
    params: dict
    color: Any = None
    filled: bool = False


@dataclass
class SetStatusField(Node):
    control: str
    value: Any
    field: int

@dataclass
class AutofitWindow(Node):
    window: str

@dataclass
class GotoLine(Node):
    control: str
    line_node: Node


@dataclass
class EditorSelectRange(Node):
    widget: str
    start: Node
    end: Node


@dataclass
class WhenChanged(Node):
    control: str
    body: List[Node]


@dataclass
class MenuCreate(Node):
    name: str
    label: Optional[str] = None
    win: Optional[str] = None


@dataclass
class CreateStatusbar(Node):
    name: str
    window: Optional[str] = None
    fields: int = 1


@dataclass
class CreateToolbar(Node):
    name: str
    window: Optional[str] = None


@dataclass
class AddTool(Node):
    name: str
    label: Optional[str]
    icon: Optional[str]
    shortcut: Optional[str]
    toolbar: str
    body: List[Node]


@dataclass
class BindEvent(Node):
    widget: str
    event: str
    body: List[Node]


@dataclass
class ListAddColumn(Node):
    label: str
    target: str
    width: Optional[Node] = None


@dataclass
class ListSetColumnWidth(Node):
    target: str
    label: str
    width: Node


@dataclass
class ListAddRow(Node):
    values: Node
    target: str


@dataclass
class TreeAddBranch(Node):
    name: Optional[str]
    label: Node
    target: str


@dataclass
class TreeAddLeaf(Node):
    label: Node
    target: str


@dataclass
class SetWidgetFont(Node):
    widget: str
    font_name: str
    size: Optional[Any]
    bold: bool
    italic: bool


@dataclass
class SetWidgetColour(Node):
    widget: str
    prop: str
    colour: Node


@dataclass
class MenuItemDef(Node):
    menu: str
    label: Any
    body: List[Node]
    shortcut: Optional[str] = None
    name: str = ""
    checkable: bool = False
    radio: bool = False


@dataclass
class MenuSeparator(Node):
    menu: str


@dataclass
class AddSubmenu(Node):
    menu: str
    name: str
    label: str


@dataclass
class MenuClear(Node):
    menu: str


@dataclass
class MenuLabelText(Node):
    pass


@dataclass
class MsgBox(Node):
    kind: str
    message: Node


@dataclass
class FileOpenDialog(Node):
    pass


@dataclass
class FileSaveDialog(Node):
    pass


@dataclass
class FolderDialog(Node):
    pass


@dataclass
class ColorDialog(Node):
    pass


@dataclass
class InputDialog(Node):
    prompt: Node
    typed: Optional[str] = None


@dataclass
class QuestionDialog(Node):
    prompt: Node


@dataclass
class OkCancelDialog(Node):
    prompt: Node


@dataclass
class YesNoCancelDialog(Node):
    prompt: Node

@dataclass
class StyledMessageBox(Node):
    kind: str
    prompt: Node

@dataclass
class RetryCancelDialog(Node):
    prompt: Node


@dataclass
class PasswordDialog(Node):
    prompt: Node


@dataclass
class MultiLineDialog(Node):
    prompt: Node


@dataclass
class ChoiceDialog(Node):
    choices: Node
    prompt: Node


@dataclass
class RunEventLoop(Node):
    name: Optional[str] = None


@dataclass
class WhenEntered(Node):
    control: str
    body: List[Node]


@dataclass
class OpenDatabase(Node):
    path: Node
    var_name: str


@dataclass
class CreateTable(Node):
    name: str
    database: str
    columns: List[Tuple[str, str]]
    primary_key: Optional[str] = None


@dataclass
class InsertRow(Node):
    table: str
    database: str
    values: List[Tuple[str, Node]]


@dataclass
class FindAll(Node):
    table: str
    database: str


@dataclass
class FindOne(Node):
    table: str
    database: str
    field: str
    value: Node


@dataclass
class UpdateRow(Node):
    table: str
    database: str
    field: str
    value: Node


@dataclass
class ParameterisedQuery(Node):
    database: str
    sql: Node
    params: List[Node]


@dataclass
class SafeInsert(Node):
    table: str
    database: str
    fields: List[str]
    values: List[Node]


@dataclass
class FindRecords(Node):
    table: str
    database: str
    cond: Optional[Node] = None


@dataclass
class UpdateRecords(Node):
    table: str
    database: str
    sets: List[Tuple[str, Node, Optional[Node]]]
    all_records: bool = False


@dataclass
class DeleteRecords(Node):
    table: str
    database: str
    cond: Optional[Node] = None
    all_records: bool = False


@dataclass
class AddColumn(Node):
    table: str
    database: str
    coltype: str
    name: str


@dataclass
class CloseDatabase(Node):
    name: str


DB_COLUMN_TYPES = {
    "number": "INTEGER",
    "integer": "INTEGER",
    "decimal": "REAL",
    "boolean": "INTEGER",
    "text": "TEXT",
    "date": "TEXT",
}


# ============================================================================
# PARSER
# ============================================================================

class Parser:
    def __init__(self, tokens: List[Token]):
        self.tokens = tokens
        self.pos = 0

    def peek(self, offset: int = 0) -> Token:
        idx = self.pos + offset
        tokens = self.tokens
        if idx >= len(tokens):
            return tokens[-1]
        return tokens[idx]

    def advance(self) -> Token:
        tokens = self.tokens
        pos = self.pos
        tok = tokens[pos]
        self.pos = pos + 1
        return tok

    def expect(self, type_: str, value: Any = None) -> Token:
        tok = self.peek()
        if tok.type != type_ or (value is not None and tok.value != value):
            raise SEPLParseError(
                f"Expected {type_} {value or ''}, got {tok.type} {tok.value!r}",
                tok.line,
                correction=f"Expected '{value}'" if value else f"Expected {type_}"
            )
        return self.advance()

    def expect_name(self) -> Token:
        tok = self.peek()
        if tok.type not in ("IDENT", "KEYWORD"):
            raise SEPLParseError(
                f"Expected a name, got {tok.type} {tok.value!r}",
                tok.line,
                correction="Expected an identifier"
            )
        return self.advance()

    def match_keyword(self, *words: str) -> bool:
        tokens = self.tokens
        pos = self.pos
        n = len(tokens)
        for i, w in enumerate(words):
            idx = pos + i
            tok = tokens[idx] if idx < n else tokens[-1]
            ttype = tok.type
            if ttype != "KEYWORD" and ttype != "IDENT":
                return False
            if str(tok.value).lower() != w.lower():
                return False
        return True

    def consume_keyword(self, *words: str) -> None:
        if not self.match_keyword(*words):
            raise SEPLParseError(
                f"Expected keywords {' '.join(words)}",
                self.peek().line,
                correction=f"Expected '{' '.join(words)}'"
            )
        for _ in words:
            self.advance()

    def parse(self) -> List[Node]:
        stmts = []
        stmts_append = stmts.append
        tokens = self.tokens
        while True:
            tok = tokens[self.pos] if self.pos < len(tokens) else tokens[-1]
            ttype = tok.type
            if ttype == "EOF":
                break
            if ttype == "INDENT" or ttype == "DEDENT":
                self.advance()
                continue
            stmt = self.parse_statement()
            if stmt is not None:
                stmts_append(stmt)
        return stmts

    def parse_block(self) -> List[Node]:
        self.expect("OP", ":")
        if self.peek().type == "EOF":
            raise SEPLParseError("Expected indented block after ':'", self.peek().line)
        if self.peek().type != "INDENT":
            raise SEPLParseError(
                "Expected an indented instruction after ':'",
                self.peek().line,
                correction="Indent the block by 4 spaces"
            )
        self.advance()
        stmts = []
        stmts_append = stmts.append
        tokens = self.tokens
        while True:
            tok = tokens[self.pos] if self.pos < len(tokens) else tokens[-1]
            ttype = tok.type
            if ttype == "DEDENT" or ttype == "EOF":
                break
            stmt = self.parse_statement()
            if stmt is not None:
                stmts_append(stmt)
        tok = tokens[self.pos] if self.pos < len(tokens) else tokens[-1]
        if tok.type == "DEDENT":
            self.advance()
        return stmts

    def parse_statement(self) -> Optional[Node]:
        tok = self.peek()
        line = tok.line
        if tok.type == "KEYWORD":
            kw = tok.value
            if kw == "create" and self.match_keyword("create", "a", "program", "called"):
                self.consume_keyword("create", "a", "program", "called")
                name = self.expect("IDENT").value
                return Program(line, name, [])
            if kw == "create" and self.match_keyword("create", "a", "module", "called"):
                self.consume_keyword("create", "a", "module", "called")
                name = self.expect("IDENT").value
                return ModuleDef(line, name, [])
            if kw == "define":
                return self.parse_define()
            if kw == "say":
                self.advance()
                expr = self.parse_expression()
                color = None
                color_expr = None
                if self.match_keyword("in"):
                    nxt = self.peek(1)
                    if (nxt.type == "KEYWORD"
                            and str(nxt.value).lower() in ANSI_COLORS):
                        self.advance()
                        color = self.advance().value
                    elif (nxt.type in ("IDENT", "STRING", "NUMBER")
                            or (nxt.type == "OP" and nxt.value == "(")):
                        self.advance()
                        color_expr = self.parse_expression()
                ending = None
                if (self.match_keyword("end")
                        and self.peek(1).type == "KEYWORD"
                        and str(self.peek(1).value).lower() == "with"):
                    self.advance()
                    self.advance()
                    ending = self.parse_expression()
                return Say(line, expr, color, ending, color_expr)
            if kw == "import":
                return self.parse_import()
            if kw == "from":
                return self.parse_from_import()
            if kw == "cls":
                self.advance()
                return Cls(line)
            if kw == "close":
                self.advance()
                if self.match_keyword("the", "database"):
                    self.consume_keyword("the", "database")
                    name = self.expect_name().value
                    return CloseDatabase(line, name)
                self.consume_keyword("the", "window")
                name = self.expect("IDENT").value
                return CloseWindow(line, name)
            if kw == "open":
                self.advance()
                self.consume_keyword("the", "database")
                path = self.parse_expression()
                var = ""
                if self.match_keyword("as"):
                    self.consume_keyword("as")
                    var = self.expect_name().value
                return OpenDatabase(line, path, var)
            if kw == "ask":
                return self.parse_ask()
            if kw == "if":
                return self.parse_if()
            if kw == "repeat":
                return self.parse_repeat()
            if kw == "for":
                return self.parse_foreach()
            if kw == "skip":
                self.advance()
                if self.match_keyword("this", "repetition"):
                    self.consume_keyword("this", "repetition")
                return Skip(line)
            if kw == "stop":
                self.advance()
                if self.match_keyword("the", "timer"):
                    self.consume_keyword("the", "timer")
                    name = self.expect_name().value
                    return StopTimer(line, name)
                if self.match_keyword("repeating"):
                    self.consume_keyword("repeating")
                return StopLoop(line)
            if kw == "return":
                self.advance()
                if self.peek().type in ("DEDENT", "EOF") or self.peek().line != line:
                    return Return(line, None)
                expr = self.parse_expression()
                return Return(line, expr)
            if kw == "call":
                self.advance()
                call = self.parse_call_expr()
                return CallStatement(line, call)
            if kw == "create":
                return self.parse_create()
            if kw == "add":
                return self.parse_add()
            if kw == "remove":
                return self.parse_remove()
            if kw == "set":
                return self.parse_set()
            if kw == "clear" and self.match_keyword("clear", "the", "menu"):
                self.consume_keyword("clear", "the", "menu")
                mname = self.expect_name().value
                return MenuClear(line, mname)
            if kw == "clear" and self.match_keyword("clear", "the", "canvas"):
                self.consume_keyword("clear", "the", "canvas")
                cname = self.expect_name().value
                return DrawOn(line, cname, "clear", {})
            if kw == "draw":
                return self.parse_draw()
            if kw == "clear":
                self.advance()
                var = self.expect("IDENT").value
                return ListClear(line, var)
            if kw == "sort":
                self.advance()
                var = self.expect("IDENT").value
                if self.match_keyword("by", "column"):
                    self.consume_keyword("by", "column")
                    col = self.parse_expression()
                    return ListSortColumn(line, var, col)
                return ListSort(line, var)
            if kw == "reverse":
                self.advance()
                var = self.expect("IDENT").value
                return ListSort(line, var, reverse=True)
            if kw == "center":
                self.advance()
                if self.match_keyword("the", "window"):
                    self.consume_keyword("the", "window")
                wname = self.expect_name().value
                return CenterWindow(line, wname)
            if kw == "copy" and not self.match_keyword("copy", "in") \
                    and not self.match_keyword("copy", "on"):
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("to", "the", "clipboard")
                return CopyToClipboard(line, value)
            if kw in ("undo", "redo", "cut", "copy", "paste"):
                self.advance()
                self.consume_keyword("in")
                wname = self.expect_name().value
                return EditorEditOp(line, wname, kw)
            if kw == "select" and self.match_keyword("select", "all", "in"):
                self.consume_keyword("select", "all", "in")
                wname = self.expect_name().value
                return EditorEditOp(line, wname, "selectall")
            if kw == "select" and self.match_keyword("select", "from"):
                self.consume_keyword("select", "from")
                start_expr = self.parse_expression()
                self.consume_keyword("to")
                end_expr = self.parse_expression()
                self.consume_keyword("in")
                wname = self.expect_name().value
                return EditorSelectRange(line, wname, start_expr, end_expr)
            if kw == "try":
                return self.parse_try()
            if kw == "raise":
                return self.parse_raise()
            if kw == "use":
                self.advance()
                self.consume_keyword("the")
                name = self.expect("IDENT").value
                self.consume_keyword("module")
                return UseModule(line, name)
            if kw == "bind":
                self.advance()
                widget = self.expect_name().value
                self.consume_keyword("to")
                event = self.expect_name().value
                body = self.parse_block()
                return BindEvent(line, widget, event, body)
            if kw == "when":
                return self.parse_when()
            if kw == "find":
                return self.parse_find()
            if kw == "write":
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("to", "the", "file")
                path = self.parse_expression()
                return FileWrite(line, value, path)
            if kw == "append":
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("to", "the", "file")
                path = self.parse_expression()
                return FileAppend(line, value, path)
            if kw == "change":
                return self.parse_change()
            if kw == "give":
                return self.parse_give_property()
            if kw == "constructor":
                return self.parse_constructor()
            if kw == "query":
                return self.parse_query_statement()
            if kw == "write":
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("to", "the", "file")
                path = self.parse_expression()
                return FileWrite(line, value, path)
            if kw == "append":
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("to", "the", "file")
                path = self.parse_expression()
                return FileAppend(line, value, path)
            if kw == "show":
                self.advance()
                if self.match_keyword("an", "info", "saying"):
                    self.consume_keyword("an", "info", "saying")
                    msg = self.parse_expression()
                    return MsgBox(line, "info", msg)
                if self.match_keyword("a", "warning", "saying"):
                    self.consume_keyword("a", "warning", "saying")
                    msg = self.parse_expression()
                    return MsgBox(line, "warning", msg)
                if self.match_keyword("an", "error", "saying"):
                    self.consume_keyword("an", "error", "saying")
                    msg = self.parse_expression()
                    return MsgBox(line, "error", msg)
                if self.match_keyword("the", "busy", "cursor"):
                    self.consume_keyword("the", "busy", "cursor")
                    return BusyCursor(line, True)
                if self.match_keyword("the", "normal", "cursor"):
                    self.consume_keyword("the", "normal", "cursor")
                    return BusyCursor(line, False)
                if self.match_keyword("the", "menu"):
                    self.consume_keyword("the", "menu")
                    menu = self.expect_name().value
                    if self.match_keyword("at", "the", "mouse"):
                        self.consume_keyword("at", "the", "mouse")
                    return ShowMenuPopup(line, menu)
                # "show the <window>" (an optional "the"/"window" before
                # the name); the bare "show <window>" form still works
                if (self.peek().type == "KEYWORD"
                        and str(self.peek().value).lower() == "the"):
                    self.advance()
                    if (self.peek().type == "KEYWORD"
                            and str(self.peek().value).lower() == "window"
                            and self.peek(1).type in ("IDENT", "KEYWORD")):
                        self.advance()
                name = self.expect_name().value
                if self.match_keyword("as", "a", "dialog"):
                    self.consume_keyword("as", "a", "dialog")
                    return ShowWindow(line, name, modal=True)
                return ShowWindow(line, name)
            if kw == "run":
                self.advance()
                self.consume_keyword("the", "event", "loop")
                name = None
                if self.match_keyword("for"):
                    self.consume_keyword("for")
                    name = self.expect("IDENT").value
                return RunEventLoop(line, name)

            nxt = self.peek(1)
            if nxt.type == "OP" and nxt.value == "=":
                name = self.advance().value
                self.advance()
                value = self.parse_expression()
                return Assign(line, name, value)

        if tok.type == "IDENT":
            if (tok.value == "cancel" and self.peek(1).type == "KEYWORD"
                    and self.peek(1).value == "the"
                    and self.peek(2).type == "KEYWORD"
                    and self.peek(2).value == "close"):
                self.advance()
                self.advance()
                self.advance()
                return CancelClose(line)
            if (tok.value == "insert"
                    and self.peek(1).type in ("STRING", "NUMBER", "IDENT",
                                              "KEYWORD")):
                self.advance()
                value = self.parse_expression()
                self.consume_keyword("into")
                target = self.expect_name().value
                pos = None
                if self.match_keyword("at"):
                    self.consume_keyword("at")
                    pos = self.parse_expression()
                return ListInsertItem(line, target, value, pos)
            if (tok.value == "autofit"
                    and self.peek(1).type in ("KEYWORD", "IDENT")):
                self.advance()
                if self.match_keyword("the", "window"):
                    self.consume_keyword("the", "window")
                name = self.expect_name().value
                return AutofitWindow(line, name)
            if (tok.value in ("after", "every")
                    and self.peek(1).type in ("NUMBER", "IDENT", "KEYWORD")):
                self.advance()
                duration = self.parse_expression()
                unit_tok = self.expect_name()
                unit = str(unit_tok.value).lower()
                if unit in ("millisecond", "milliseconds"):
                    scale = 1
                elif unit in ("second", "seconds"):
                    scale = 1000
                elif unit in ("minute", "minutes"):
                    scale = 60000
                else:
                    raise SEPLParseError(
                        "Unknown time unit " + repr(unit), unit_tok.line,
                        correction="Use milliseconds, seconds or minutes")
                name = ""
                if self.match_keyword("called"):
                    self.consume_keyword("called")
                    name = self.expect_name().value
                body = self.parse_block()
                if tok.value == "after":
                    return TimerAfter(line, name,
                                      Literal(line, ("*", duration,
                                                     scale)), body)
                return TimerEvery(line, name,
                                  Literal(line, ("*", duration, scale)),
                                  body)
            if (tok.value == "stop" and self.match_keyword("stop", "the",
                                                           "timer")):
                self.consume_keyword("stop", "the", "timer")
                name = self.expect_name().value
                return StopTimer(line, name)
            if (tok.value == "scale" and self.match_keyword("scale", "the",
                                                            "image")):
                self.consume_keyword("scale", "the", "image")
                name = self.expect_name().value
                self.consume_keyword("to")
                w = self.parse_expression()
                self.consume_keyword("by")
                h = self.parse_expression()
                return ScaleImageWidget(line, name, w, h)
            if (tok.value == "move" and self.match_keyword("move", "to",
                                                           "the", "next",
                                                           "control")):
                self.consume_keyword("move", "to", "the", "next",
                                     "control", "in")
                win = self.expect_name().value
                return NavigateFocus(line, win, True)
            if (tok.value == "move" and self.match_keyword("move", "to",
                                                           "the",
                                                           "previous",
                                                           "control")):
                self.consume_keyword("move", "to", "the", "previous",
                                     "control", "in")
                win = self.expect_name().value
                return NavigateFocus(line, win, False)
            if (tok.value == "hide"
                    and self.peek(1).type in ("KEYWORD", "IDENT")):
                self.advance()
                if self.match_keyword("the", "window"):
                    self.consume_keyword("the", "window")
                name = self.expect_name().value
                return HideControl(line, name)
            if (tok.value == "focus"
                    and self.peek(1).type in ("KEYWORD", "IDENT")):
                self.advance()
                name = self.expect_name().value
                return FocusControl(line, name)
            if (tok.value == "destroy"
                    and self.peek(1).type in ("KEYWORD", "IDENT")):
                self.advance()
                if self.match_keyword("the", "window"):
                    self.consume_keyword("the", "window")
                name = self.expect_name().value
                return DestroyControl(line, name)
            if (tok.value in ("maximize", "minimize", "restore")
                    and self.peek(1).type in ("KEYWORD", "IDENT")):
                self.advance()
                if self.match_keyword("the", "window"):
                    self.consume_keyword("the", "window")
                name = self.expect_name().value
                return WindowState(line, name, tok.value)
            if (tok.value == "go" and self.peek(1).type == "KEYWORD"
                    and self.peek(1).value == "to"):
                self.advance()
                self.advance()
                self.consume_keyword("line")
                line_expr = self.parse_expression()
                self.consume_keyword("in")
                control = self.expect_name().value
                return GotoLine(line, control, line_expr)
            if self.peek(1).type == "OP" and self.peek(1).value == "=":
                name = self.advance().value
                self.advance()
                value = self.parse_expression()
                return Assign(line, name, value)
            if (self.peek(1).type == "PUNCT" and self.peek(1).value == "."
                    and self.peek(2).type == "IDENT"
                    and self.peek(3).type == "OP" and self.peek(3).value == "="):
                obj = self.advance().value
                self.advance()
                attr = self.advance().value
                self.advance()
                value = self.parse_expression()
                return AttributeAssign(line, Identifier(line, obj), attr, value)
            if (tok.value == "update"
                    and (self.peek(1).type == "IDENT"
                         or (self.peek(1).type == "KEYWORD" and self.peek(1).value == "all"))):
                return self.parse_update()
            if (tok.value == "delete"
                    and self.peek(1).type in ("IDENT", "KEYWORD")
                    and str(self.peek(1).value).lower() in ("records", "all")):
                return self.parse_delete_records()
            expr = self.parse_expression()
            return expr

        raise SEPLParseError(
            f"Unexpected token {tok.value!r}", line,
            correction="Start the statement with a keyword or assignment"
        )

    def parse_define(self) -> Node:
        line = self.peek().line
        self.consume_keyword("define")
        if self.match_keyword("a", "task", "called"):
            self.consume_keyword("a", "task", "called")
            name = self.expect("IDENT").value
            params = []
            self.expect("OP", ":")
            if self.peek().type == "INDENT":
                self.advance()
                while self.peek().type not in ("DEDENT", "EOF"):
                    if self.peek().type == "KEYWORD" and self.peek().value == "receive":
                        self.advance()
                        while True:
                            pname = self.expect_name().value
                            default = None
                            if self.match_keyword("with", "default", "value"):
                                self.consume_keyword("with", "default", "value")
                                default = self.parse_expression()
                            params.append((pname, default))
                            if self.peek().type == "PUNCT" and self.peek().value == ",":
                                self.advance()
                            else:
                                break
                    else:
                        break
                body = []
                while self.peek().type not in ("DEDENT", "EOF"):
                    body.append(self.parse_statement())
                if self.peek().type == "DEDENT":
                    self.advance()
                return TaskDef(line, name, params, body)
            else:
                return TaskDef(line, name, params, [])
        if self.match_keyword("a", "class", "called"):
            self.consume_keyword("a", "class", "called")
            name = self.expect("IDENT").value
            parent = None
            if self.match_keyword("extends"):
                self.consume_keyword("extends")
                parent = self.expect("IDENT").value
            self.expect("OP", ":")
            if self.peek().type == "INDENT":
                self.advance()
                properties = []
                methods = []
                constructor = None
                while self.peek().type not in ("DEDENT", "EOF"):
                    if self.match_keyword("give", "it", "a", "property", "called"):
                        self.consume_keyword("give", "it", "a", "property", "called")
                        properties.append(self.expect("IDENT").value)
                    elif self.match_keyword("define", "a", "task", "called"):
                        methods.append(self.parse_define())
                    elif self.match_keyword("constructor"):
                        constructor = self.parse_constructor()
                    else:
                        self.advance()
                if self.peek().type == "DEDENT":
                    self.advance()
                return ClassDef(line, name, properties, methods, parent, constructor)
        value = self.parse_expression()
        self.consume_keyword("as")
        name = self.expect("IDENT").value
        return ConstantDef(line, value, name)

    def parse_constructor(self) -> TaskDef:
        line = self.peek().line
        self.consume_keyword("constructor")
        params = []
        self.expect("OP", ":")
        if self.peek().type == "INDENT":
            self.advance()
            while self.peek().type not in ("DEDENT", "EOF"):
                if self.peek().type == "KEYWORD" and self.peek().value == "receive":
                    self.advance()
                    while True:
                        pname = self.expect_name().value
                        default = None
                        if self.match_keyword("with", "default", "value"):
                            self.consume_keyword("with", "default", "value")
                            default = self.parse_expression()
                        params.append((pname, default))
                        if self.peek().type == "PUNCT" and self.peek().value == ",":
                            self.advance()
                        else:
                            break
                else:
                    break
            body = []
            while self.peek().type not in ("DEDENT", "EOF"):
                body.append(self.parse_statement())
            if self.peek().type == "DEDENT":
                self.advance()
            return TaskDef(line, "__constructor__", params, body)
        return TaskDef(line, "__constructor__", params, [])

    def parse_ask(self) -> Node:
        line = self.peek().line
        self.consume_keyword("ask")
        if self.match_keyword("a", "question", "saying"):
            self.consume_keyword("a", "question", "saying")
            prompt = self.parse_expression()
            return QuestionDialog(line, prompt)
        if self.match_keyword("ok", "cancel", "saying"):
            self.consume_keyword("ok", "cancel", "saying")
            prompt = self.parse_expression()
            return OkCancelDialog(line, prompt)
        if self.match_keyword("yes", "no", "cancel", "saying"):
            self.consume_keyword("yes", "no", "cancel", "saying")
            prompt = self.parse_expression()
            return YesNoCancelDialog(line, prompt)
        if self.match_keyword("retry", "cancel", "saying"):
            self.consume_keyword("retry", "cancel", "saying")
            prompt = self.parse_expression()
            return RetryCancelDialog(line, prompt)
        if self.match_keyword("warning", "saying"):
            self.consume_keyword("warning", "saying")
            prompt = self.parse_expression()
            return StyledMessageBox(line, "warning", prompt)
        if self.match_keyword("error", "saying"):
            self.consume_keyword("error", "saying")
            prompt = self.parse_expression()
            return StyledMessageBox(line, "error", prompt)
        if self.match_keyword("information", "saying"):
            self.consume_keyword("information", "saying")
            prompt = self.parse_expression()
            return StyledMessageBox(line, "information", prompt)
        if self.match_keyword("for", "password", "saying"):
            self.consume_keyword("for", "password", "saying")
            prompt = self.parse_expression()
            return PasswordDialog(line, prompt)
        if self.match_keyword("for", "long", "text", "saying"):
            self.consume_keyword("for", "long", "text", "saying")
            prompt = self.parse_expression()
            return MultiLineDialog(line, prompt)
        if self.match_keyword("from", "choices"):
            self.consume_keyword("from", "choices")
            choices = self.parse_expression()
            prompt = Literal(line, "Choose one:")
            if self.match_keyword("saying"):
                self.consume_keyword("saying")
                prompt = self.parse_expression()
            return ChoiceDialog(line, choices, prompt)
        if self.match_keyword("for", "text", "saying"):
            self.consume_keyword("for", "text", "saying")
            prompt = self.parse_expression()
            return InputDialog(line, prompt, "text")
        if self.match_keyword("for", "a", "number", "saying"):
            self.consume_keyword("for", "a", "number", "saying")
            prompt = self.parse_expression()
            return InputDialog(line, prompt, "number")
        if self.match_keyword("for", "a", "number", "called"):
            self.consume_keyword("for", "a", "number", "called")
            name = self.expect("IDENT").value
            return Ask(line, Literal(line, ""), target_var=name, typed="number")
        if self.match_keyword("for", "text", "called"):
            self.consume_keyword("for", "text", "called")
            name = self.expect("IDENT").value
            return Ask(line, Literal(line, ""), target_var=name, typed="text")
        if self.match_keyword("for", "a", "boolean", "called"):
            self.consume_keyword("for", "a", "boolean", "called")
            name = self.expect("IDENT").value
            return Ask(line, Literal(line, ""), target_var=name, typed="boolean")
        prompt = self.parse_expression()
        return Ask(line, prompt, target_var=None, typed=None)

    def parse_if(self) -> Node:
        line = self.peek().line
        self.consume_keyword("if")
        cond = self.parse_expression()
        body = self.parse_block()
        branches = [(cond, body)]
        otherwise = None
        while self.match_keyword("otherwise", "if"):
            self.consume_keyword("otherwise", "if")
            c = self.parse_expression()
            b = self.parse_block()
            branches.append((c, b))
        if self.match_keyword("otherwise"):
            self.consume_keyword("otherwise")
            otherwise = self.parse_block()
        return If(line, branches, otherwise)

    def parse_repeat(self) -> Node:
        line = self.peek().line
        self.consume_keyword("repeat")
        if self.match_keyword("while"):
            self.consume_keyword("while")
            cond = self.parse_expression()
            body = self.parse_block()
            return RepeatWhile(line, cond, body)
        if self.match_keyword("until"):
            self.consume_keyword("until")
            cond = self.parse_expression()
            body = self.parse_block()
            return RepeatUntil(line, cond, body)
        count = self.parse_expression()
        self.consume_keyword("times")
        body = self.parse_block()
        return RepeatTimes(line, count, body)

    def parse_foreach(self) -> Node:
        line = self.peek().line
        self.consume_keyword("for", "each")
        var = self.expect_name().value
        self.consume_keyword("in")
        coll = self.parse_expression()
        body = self.parse_block()
        return ForEach(line, var, coll, body)

    def _parse_layout_parent(self) -> Optional[str]:
        # "on <parent>" is the documented form; "in" is accepted for
        # backward compatibility
        for conn in ("on", "in"):
            if self.match_keyword(conn) and self.peek(1).type in ("IDENT", "KEYWORD"):
                self.consume_keyword(conn)
                return self.expect_name().value
        return None

    def parse_create(self) -> Node:
        line = self.peek().line
        self.consume_keyword("create")
        if self.match_keyword("a", "list", "called"):
            self.consume_keyword("a", "list", "called")
            name = self.expect("IDENT").value
            return ListCreate(line, name)
        if self.match_keyword("a", "dictionary", "called"):
            self.consume_keyword("a", "dictionary", "called")
            name = self.expect("IDENT").value
            return DictCreate(line, name)
        if self.match_keyword("a", "dialog", "called"):
            self.consume_keyword("a", "dialog", "called")
            name = self.expect("IDENT").value
            return CreateWindow(line, name, is_dialog=True)
        if self.match_keyword("a", "window", "called"):
            self.consume_keyword("a", "window", "called")
            name = self.expect("IDENT").value
            if self.match_keyword("as", "a", "dialog"):
                self.consume_keyword("as", "a", "dialog")
                return CreateWindow(line, name, is_dialog=True)
            return CreateWindow(line, name)
        if self.match_keyword("a", "menu", "called"):
            self.consume_keyword("a", "menu", "called")
            name = self.expect_name().value
            label = None
            if self.match_keyword("saying"):
                self.consume_keyword("saying")
                label = self.expect("STRING").value
            win = None
            if self.match_keyword("on"):
                self.consume_keyword("on")
                win = self.expect("IDENT").value
            return MenuCreate(line, name, label, win)
        if self.match_keyword("a", "statusbar", "called"):
            self.consume_keyword("a", "statusbar", "called")
            name = self.expect_name().value
            win = None
            fields = 1
            if self.match_keyword("with"):
                self.consume_keyword("with")
                fields = int(self.expect("NUMBER").value)
                self.consume_keyword("fields")
            if self.match_keyword("on"):
                self.consume_keyword("on")
                win = self.expect("IDENT").value
            if self.match_keyword("with"):
                self.consume_keyword("with")
                fields = int(self.expect("NUMBER").value)
                self.consume_keyword("fields")
            return CreateStatusbar(line, name, win, fields)
        if self.match_keyword("a", "toolbar", "called"):
            self.consume_keyword("a", "toolbar", "called")
            name = self.expect_name().value
            win = None
            if self.match_keyword("on"):
                self.consume_keyword("on")
                win = self.expect("IDENT").value
            return CreateToolbar(line, name, win)
        if self.match_keyword("a", "vertical", "layout", "called"):
            self.consume_keyword("a", "vertical", "layout", "called")
            name = self.expect("IDENT").value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "vertical", name, parent)
        if self.match_keyword("a", "horizontal", "layout", "called"):
            self.consume_keyword("a", "horizontal", "layout", "called")
            name = self.expect("IDENT").value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "horizontal", name, parent)
        if self.match_keyword("a", "grid", "layout", "called"):
            self.consume_keyword("a", "grid", "layout", "called")
            name = self.expect("IDENT").value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "grid", name, parent)
        if self.match_keyword("a", "scrollable", "layout", "called"):
            self.consume_keyword("a", "scrollable", "layout", "called")
            name = self.expect("IDENT").value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "scrollable", name, parent)
        if self.match_keyword("a", "tab", "layout", "called"):
            self.consume_keyword("a", "tab", "layout", "called")
            name = self.expect("IDENT").value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "tab", name, parent)
        if self.match_keyword("a", "notebook", "called"):
            self.consume_keyword("a", "notebook", "called")
            name = self.expect_name().value
            parent = self._parse_layout_parent()
            return CreateLayout(line, "tab", name, parent)
        if self.match_keyword("a", "table", "called"):
            self.consume_keyword("a", "table", "called")
            tname = self.expect("IDENT").value
            self.consume_keyword("in")
            db = self.expect("IDENT").value
            self.expect("OP", ":")
            columns = []
            primary_key = None
            if self.peek().type == "INDENT":
                self.advance()
                while self.peek().type not in ("DEDENT", "EOF"):
                    if self.match_keyword("add", "a") or self.match_keyword("add", "an"):
                        self.consume_keyword("add")
                        self.advance()
                        coltype = self.advance().value
                        self.consume_keyword("column", "called")
                        cname = self.expect("IDENT").value
                        if self.match_keyword("as", "the", "primary", "key"):
                            self.consume_keyword("as", "the", "primary", "key")
                            primary_key = cname
                        columns.append((coltype, cname))
                    else:
                        self.advance()
                if self.peek().type == "DEDENT":
                    self.advance()
            return CreateTable(line, tname, db, columns, primary_key)
        save = self.pos
        if self.match_keyword("a") or self.match_keyword("an"):
            self.advance()
        if self.peek().type == "IDENT" and self.peek(1).type == "KEYWORD" and self.peek(1).value == "called":
            cls = self.advance().value
            self.consume_keyword("called")
            var = self.expect("IDENT").value
            args = []
            kwargs = {}
            if self.peek().type == "OP" and self.peek().value == "(":
                args, kwargs = self._parse_call_arguments()
            return CreateObject(line, cls, var, args, kwargs)
        self.pos = save
        raise SEPLParseError("Unknown 'create' form", line)

    def _with_align(self, node):
        if self.match_keyword("aligned"):
            self.consume_keyword("aligned")
            word = str(self.advance().value).lower()
            if word in ("centered", "centred", "centre"):
                word = "center"
            node.align = word
        return node

    def parse_add(self) -> Node:
        line = self.peek().line
        self.consume_keyword("add")
        # add key <k> with value <v> to <dict>
        if self.match_keyword("key"):
            self.consume_keyword("key")
            k = self.parse_expression()
            self.consume_keyword("with", "value")
            v = self.parse_expression()
            self.consume_keyword("to")
            dvar = self.expect("IDENT").value
            return DictAddEntry(line, k, v, dvar)
        if (self.match_keyword("an", "image", "called")
                or self.match_keyword("a", "picture", "called")):
            if self.match_keyword("an", "image", "called"):
                self.consume_keyword("an", "image", "called")
            else:
                self.consume_keyword("a", "picture", "called")
            name = self.expect("IDENT").value
            self.consume_keyword("to")
            win = self.expect("IDENT").value
            return self._with_align(AddControl(line, "image", name, win))
        if (self.match_keyword("an", "image", "saying")
                or self.match_keyword("a", "picture", "saying")):
            if self.match_keyword("an", "image", "saying"):
                self.consume_keyword("an", "image", "saying")
            else:
                self.consume_keyword("a", "picture", "saying")
            text = self.expect("STRING").value
            self.consume_keyword("to")
            win = self.expect("IDENT").value
            return self._with_align(AddControl(line, "image", "", win, text))
        if self.peek().type in ("STRING", "NUMBER", "IDENT"):
            save = self.pos
            try:
                val = self.parse_expression()
                if self.match_keyword("to"):
                    self.consume_keyword("to")
                    target = self.expect("IDENT").value
                    return ListAdd(line, val, target)
            except SEPLParseError:
                pass
            self.pos = save
            if self.match_keyword("a", "menu", "called"):
                self.consume_keyword("a", "menu", "called")
                name = self.expect_name().value
                label = None
                if self.match_keyword("saying"):
                    self.consume_keyword("saying")
                    label = self.expect("STRING").value
                win = None
                if self.match_keyword("on"):
                    self.consume_keyword("on")
                    win = self.expect("IDENT").value
                return MenuCreate(line, name, label, win)
            if self.match_keyword("a", "statusbar", "called"):
                self.consume_keyword("a", "statusbar", "called")
                name = self.expect_name().value
                win = None
                fields = 1
                if self.match_keyword("with"):
                    self.consume_keyword("with")
                    fields = int(self.expect("NUMBER").value)
                    self.consume_keyword("fields")
                if self.match_keyword("on"):
                    self.consume_keyword("on")
                    win = self.expect("IDENT").value
                if self.match_keyword("with"):
                    self.consume_keyword("with")
                    fields = int(self.expect("NUMBER").value)
                    self.consume_keyword("fields")
                return CreateStatusbar(line, name, win, fields)
            if self.match_keyword("a", "toolbar", "called"):
                self.consume_keyword("a", "toolbar", "called")
                name = self.expect_name().value
                win = None
                if self.match_keyword("on"):
                    self.consume_keyword("on")
                    win = self.expect("IDENT").value
                return CreateToolbar(line, name, win)
            if self.match_keyword("a", "heading", "saying"):
                self.consume_keyword("a", "heading", "saying")
                text = self.expect("STRING").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "heading", "", win, text))
            if self.match_keyword("a", "canvas", "called"):
                self.consume_keyword("a", "canvas", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                win = self.expect_name().value
                return self._with_align(AddControl(line, "canvas", name, win))
            if (self.match_keyword("a", "code", "editor", "called")
                    or self.match_keyword("a", "scintilla", "editor", "called")):
                self.consume_keyword("a", "code", "editor", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "codeeditor", name, win))
            if (self.match_keyword("a", "markdown", "viewer", "called")
                    or self.match_keyword("a", "markdown", "view", "called")):
                self.consume_keyword("a", "markdown", "viewer", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "markdownviewer", name, win))
            if (self.match_keyword("a", "web", "view", "called")
                    or self.match_keyword("a", "webview", "called")):
                self.consume_keyword("a", "web", "view", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "webview", name, win))
            if self.match_keyword("a", "text", "box", "called"):
                self.consume_keyword("a", "text", "box", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "textbox", name, win))
            if self.match_keyword("a", "button", "called"):
                self.consume_keyword("a", "button", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "button", name, win))
            if self.match_keyword("a", "label", "called"):
                self.consume_keyword("a", "label", "called")
                name = self.expect("IDENT").value
                self.consume_keyword("to")
                win = self.expect("IDENT").value
                return self._with_align(AddControl(line, "label", name, win))
            if self.match_keyword("a", "text", "area", "called"):
                self.consume_keyword("a", "text", "area", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "textarea", name, target))
            if self.match_keyword("a", "checkbox", "called"):
                self.consume_keyword("a", "checkbox", "called")
                name = self.expect_name().value
                text = None
                if self.match_keyword("saying"):
                    self.consume_keyword("saying")
                    text = self.expect("STRING").value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "checkbox", name, target, text))
            if self.match_keyword("a", "dropdown", "called"):
                self.consume_keyword("a", "dropdown", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "dropdown", name, target))
            if self.match_keyword("a", "list", "called"):
                self.consume_keyword("a", "list", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "listbox", name, target))
            if self.match_keyword("a", "slider", "called"):
                self.consume_keyword("a", "slider", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "slider", name, target))
            if self.match_keyword("a", "spinner", "called"):
                self.consume_keyword("a", "spinner", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "spinner", name, target))
            if self.match_keyword("a", "progress", "bar", "called"):
                self.consume_keyword("a", "progress", "bar", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "progressbar", name, target))
            if self.match_keyword("a", "radio", "button", "called"):
                self.consume_keyword("a", "radio", "button", "called")
                name = self.expect_name().value
                label = None
                if self.match_keyword("saying"):
                    self.consume_keyword("saying")
                    label = self.expect("STRING").value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "radiobutton", name,
                                                   target, label))
            if self.match_keyword("a", "three", "state", "checkbox", "called"):
                self.consume_keyword("a", "three", "state", "checkbox",
                                     "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "tristate", name,
                                                   target))
            if self.match_keyword("a", "date", "picker", "called"):
                self.consume_keyword("a", "date", "picker", "called")
                name = self.expect_name().value
                date_format = None
                if self.match_keyword("with", "format"):
                    self.consume_keyword("with", "format")
                    date_format = self.expect("STRING").value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "datepicker", name,
                                                   target,
                                                   date_format=date_format))
            if self.match_keyword("a", "time", "picker", "called"):
                self.consume_keyword("a", "time", "picker", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "timepicker", name,
                                                   target))
            if self.match_keyword("a", "calendar", "called"):
                self.consume_keyword("a", "calendar", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "calendar", name,
                                                   target))
            if self.match_keyword("a", "font", "picker", "called"):
                self.consume_keyword("a", "font", "picker", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "fontpicker", name,
                                                   target))
            if self.match_keyword("a", "color", "picker", "called"):
                self.consume_keyword("a", "color", "picker", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "colorpicker", name,
                                                   target))
            if self.match_keyword("a", "separator"):
                self.consume_keyword("a", "separator")
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "separator", "", target))
            if self.match_keyword("a", "tab", "called"):
                self.consume_keyword("a", "tab", "called")
                name = self.expect_name().value
                self.consume_keyword("saying")
                text = self.expect("STRING").value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "tab", name, target, text))
            if self.match_keyword("a", "checkable", "menu", "item") \
                    or self.match_keyword("a", "radio", "menu", "item") \
                    or self.match_keyword("a", "menu", "item"):
                checkable = False
                radio = False
                if self.match_keyword("a", "checkable", "menu", "item"):
                    self.consume_keyword("a", "checkable", "menu", "item")
                    checkable = True
                elif self.match_keyword("a", "radio", "menu", "item"):
                    self.consume_keyword("a", "radio", "menu", "item")
                    checkable = True
                    radio = True
                else:
                    self.consume_keyword("a", "menu", "item")
                name = ""
                if self.match_keyword("called"):
                    self.consume_keyword("called")
                    name = self.expect_name().value
                if not self.match_keyword("saying"):
                    if name:
                        # legacy short form: add a menu item called X to M
                        self.consume_keyword("to")
                        menu = self.expect_name().value
                        body = self.parse_block()
                        return MenuItemDef(line, menu, name, body,
                                           name=name, checkable=checkable,
                                           radio=radio)
                    raise SEPLParseError(
                        "Expected 'saying' after 'menu item'", line,
                        correction='add a menu item saying "Open" to fileMenu')
                self.consume_keyword("saying")
                if self.peek().type == "STRING":
                    text = self.expect("STRING").value
                else:
                    text = self.parse_expression()
                shortcut = None
                if self.match_keyword("with", "shortcut"):
                    self.consume_keyword("with", "shortcut")
                    shortcut = self.expect("STRING").value
                self.consume_keyword("to")
                menu = self.expect_name().value
                body = self.parse_block()
                return MenuItemDef(line, menu, text, body, shortcut,
                                   name=name, checkable=checkable,
                                   radio=radio)
            if self.match_keyword("a", "submenu", "called"):
                self.consume_keyword("a", "submenu", "called")
                name = self.expect_name().value
                label = None
                if self.match_keyword("saying"):
                    self.consume_keyword("saying")
                    label = self.expect("STRING").value
                self.consume_keyword("to")
                menu = self.expect_name().value
                return AddSubmenu(line, menu, name, label)
            if self.match_keyword("a", "menu", "separator"):
                self.consume_keyword("a", "menu", "separator")
                self.consume_keyword("to")
                menu = self.expect_name().value
                return MenuSeparator(line, menu)
            if self.match_keyword("a", "tool", "called"):
                self.consume_keyword("a", "tool", "called")
                name = self.expect_name().value
                label = None
                if self.match_keyword("saying"):
                    self.consume_keyword("saying")
                    label = self.expect("STRING").value
                icon = None
                if self.match_keyword("with", "icon"):
                    self.consume_keyword("with", "icon")
                    icon = self.expect("STRING").value
                shortcut = None
                if self.match_keyword("with", "shortcut"):
                    self.consume_keyword("with", "shortcut")
                    shortcut = self.expect("STRING").value
                self.consume_keyword("to")
                toolbar = self.expect_name().value
                body = self.parse_block()
                return AddTool(line, name, label, icon, shortcut, toolbar, body)
            if self.match_keyword("a", "list", "view", "called"):
                self.consume_keyword("a", "list", "view", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "listview", name, target))
            if self.match_keyword("a", "tree", "called"):
                self.consume_keyword("a", "tree", "called")
                name = self.expect_name().value
                self.consume_keyword("to")
                target = self.expect_name().value
                return self._with_align(AddControl(line, "tree", name, target))
            if self.match_keyword("a", "branch"):
                self.consume_keyword("a", "branch")
                name = None
                if self.match_keyword("called"):
                    self.consume_keyword("called")
                    name = self.expect_name().value
                self.consume_keyword("saying")
                label = self.parse_expression()
                self.consume_keyword("to")
                target = self.expect_name().value
                return TreeAddBranch(line, name, label, target)
            if self.match_keyword("a", "leaf", "saying"):
                self.consume_keyword("a", "leaf", "saying")
                label = self.parse_expression()
                self.consume_keyword("to")
                target = self.expect_name().value
                return TreeAddLeaf(line, label, target)
            if self.match_keyword("a", "column", "saying"):
                self.consume_keyword("a", "column", "saying")
                label = self.expect("STRING").value
                self.consume_keyword("to")
                target = self.expect_name().value
                width = None
                if self.match_keyword("with", "width"):
                    self.consume_keyword("with", "width")
                    width = self.parse_expression()
                return ListAddColumn(line, label, target, width)
            if self.match_keyword("a", "row", "with"):
                self.consume_keyword("a", "row", "with")
                values = self.parse_expression()
                self.consume_keyword("to")
                target = self.expect_name().value
                return ListAddRow(line, values, target)
            if (self.match_keyword("a") or self.match_keyword("an")) \
                    and self.peek(1).type in ("IDENT", "KEYWORD") \
                    and str(self.peek(1).value).lower() in DB_COLUMN_TYPES \
                    and self.peek(2).type in ("IDENT", "KEYWORD") \
                    and str(self.peek(2).value).lower() == "column" \
                    and self.peek(3).type in ("IDENT", "KEYWORD") \
                    and str(self.peek(3).value).lower() == "called":
                self.advance()
                coltype = self.advance().value
                self.consume_keyword("column", "called")
                cname = self.expect_name().value
                self.consume_keyword("to")
                table = self.expect_name().value
                self.consume_keyword("in")
                db = self.expect_name().value
                return AddColumn(line, table, db, coltype, cname)
            if self.match_keyword("a", "new"):
                self.consume_keyword("a", "new")
                record_form = False
                if (self.peek().type in ("IDENT", "KEYWORD")
                        and str(self.peek().value).lower() == "record"
                        and str(self.peek(1).value).lower() == "to"):
                    record_form = True
                    self.advance()
                if record_form:
                    self.consume_keyword("to")
                    table = self.expect_name().value
                    self.consume_keyword("in")
                    db = self.expect_name().value
                else:
                    table = self.advance().value
                    self.consume_keyword("to")
                    db = self.expect("IDENT").value
                if self.peek().type == "OP" and self.peek().value == ":":
                    self.advance()
                # Inline with-clause: add a new users to db with userName = "...", userAge = 25
                if self.match_keyword("with"):
                    self.consume_keyword("with")
                    fields = []
                    vals = []
                    while True:
                        f = self.expect("IDENT").value
                        self.expect("OP", "=")
                        v = self.parse_expression()
                        fields.append(f)
                        vals.append(v)
                        if self.peek().type == "PUNCT" and self.peek().value == ",":
                            self.advance()
                        else:
                            break
                    return SafeInsert(line, table, db, fields, vals)
                # Indented set-block: capture following indented `set field to expr` lines
                values = []
                if self.peek().type == "INDENT":
                    self.advance()
                    while self.peek().type not in ("DEDENT", "EOF"):
                        if self.match_keyword("set") and self.peek(1).type == "IDENT" \
                                and self.peek(2).type == "KEYWORD" and self.peek(2).value == "to":
                            self.advance()
                            fname = self.advance().value
                            self.consume_keyword("to")
                            val_expr = self.parse_expression()
                            values.append((fname, val_expr))
                        elif self.peek().type == "IDENT" \
                                and self.peek(1).type == "OP" and self.peek(1).value == "=":
                            fname = self.advance().value
                            self.advance()
                            val_expr = self.parse_expression()
                            values.append((fname, val_expr))
                        else:
                            while self.peek().type not in ("DEDENT", "EOF"):
                                self.advance()
                                if self.peek().type in ("DEDENT", "EOF"):
                                    break
                    if self.peek().type == "DEDENT":
                        self.advance()
                return InsertRow(line, table, db, values)
            if self.peek().type == "IDENT":
                name = self.advance().value
                self.consume_keyword("to")
                layout = self.expect("IDENT").value
                return AddToLayout(line, name, layout)
        raise SEPLParseError("Unknown 'add' form", line)

    def parse_remove(self) -> Node:
        line = self.peek().line
        self.consume_keyword("remove")
        # remove a tab called <name> from <notebook>
        if self.match_keyword("a"):
            save2 = self.pos
            try:
                self.consume_keyword("a", "tab", "called")
                tab_name = self.expect("IDENT").value
                self.consume_keyword("from")
                nb = self.expect("IDENT").value
                return RemoveTab(line, tab_name, nb)
            except SEPLParseError:
                self.pos = save2
        if self.match_keyword("row"):
            self.consume_keyword("row")
            row_expr = self.parse_expression()
            self.consume_keyword("from")
            target = self.expect_name().value
            return ListRemoveRow(line, target, row_expr)
        if self.match_keyword("the", "menu", "item"):
            self.consume_keyword("the", "menu", "item")
            name = self.expect_name().value
            return MenuRemoveItem(line, name)
        # remove key <k> from <dict>
        if self.match_keyword("key"):
            self.consume_keyword("key")
            # Consume STRING/NUMBER directly to avoid STRING+from dict-read ambiguity
            if self.peek().type in ("STRING", "NUMBER"):
                tok = self.advance()
                k = Literal(line, tok.value)
            else:
                k = self.parse_expression()
            self.consume_keyword("from")
            dvar = self.expect("IDENT").value
            return DictRemove(line, k, dvar)
        # remove "val" from <list>
        if self.peek().type in ("STRING", "NUMBER"):
            tok = self.advance()
            val = Literal(line, tok.value)
            self.consume_keyword("from")
            target = self.expect("IDENT").value
            return ListRemove(line, val, target)
        # remove var from <dict>
        if self.peek().type == "IDENT":
            val = self.parse_expression()
            if self.match_keyword("from"):
                self.consume_keyword("from")
                target = self.expect("IDENT").value
                return DictRemove(line, val, target)
        raise SEPLParseError("Unknown 'remove' form", line)

    def parse_set(self) -> Node:
        line = self.peek().line
        self.consume_keyword("set")
        if self.match_keyword("item"):
            save_pos = self.pos
            self.consume_keyword("item")
            try:
                idx_expr = self.parse_expression()
                self.consume_keyword("in")
                lst = self.expect("IDENT").value
                self.consume_keyword("to")
                val = self.parse_expression()
                return ListSetItem(line, lst, idx_expr, val)
            except SEPLParseError:
                self.pos = save_pos
        if self.peek().type in ("STRING", "NUMBER"):
            key = self.parse_expression()
            self.consume_keyword("in")
            dvar = self.expect("IDENT").value
            self.consume_keyword("to")
            val = self.parse_expression()
            return DictSet(line, key, dvar, val)
        if self.match_keyword("its"):
            self.consume_keyword("its")
            prop = self.advance().value
            if prop == "size":
                self.consume_keyword("to")
                w = self.parse_expression()
                self.consume_keyword("by")
                h = self.parse_expression()
                return SetWindowProperty(line, "__current__", "size", (w, h))
            if prop == "position":
                self.consume_keyword("to")
                w = self.parse_expression()
                self.consume_keyword("by")
                h = self.parse_expression()
                return SetWindowProperty(line, "__current__", "position", (w, h))
            if prop == "on" and self.match_keyword("top", "to"):
                self.consume_keyword("top", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, "__current__", "ontop", val)
            if prop in ("min", "max") and self.match_keyword("size", "to"):
                self.consume_keyword("size", "to")
                w = self.parse_expression()
                self.consume_keyword("by")
                h = self.parse_expression()
                return SetWindowProperty(line, "__current__",
                                         prop + "size", (w, h))
            self.consume_keyword("to")
            val = self.parse_expression()
            return SetWindowProperty(line, "__current__", prop, val)
        if self.peek().type == "IDENT" and str(self.peek().value).lower() \
                in ("fullscreen", "resizable", "ontop"):
            save_pos = self.pos
            prop = str(self.advance().value).lower()
            win = ""
            if self.match_keyword("of"):
                self.consume_keyword("of")
                win = self.expect_name().value
            if self.match_keyword("to") or prop == "fullscreen":
                try:
                    self.consume_keyword("to")
                    val = self.parse_expression()
                    if not win:
                        win = (self._current_window_name() or "mainWindow")
                    p = {"fullscreen": "fullscreen", "resizable": "resizable",
                         "ontop": "ontop"}[prop]
                    return SetWindowProperty(line, win, p, val)
                except SEPLParseError:
                    self.pos = save_pos
            self.pos = save_pos
        if self.match_keyword("the", "scroll", "of"):
            self.consume_keyword("the", "scroll", "of")
            name = self.expect_name().value
            self.consume_keyword("to")
            x = self.parse_expression()
            self.consume_keyword("by")
            y = self.parse_expression()
            return SetScrollPos(line, name, x, y)
        if self.match_keyword("the", "field"):
            save_pos = self.pos
            try:
                self.consume_keyword("the", "field")
                fnum = self.parse_expression()
                self.consume_keyword("of")
                name = self.expect_name().value
                self.consume_keyword("to")
                val = self.parse_expression()
                return SetStatusField(line, name, val, fnum)
            except SEPLParseError:
                self.pos = save_pos
        if ((self.match_keyword("height") or self.match_keyword("width"))
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "of"):
            prop = str(self.advance().value).lower()
            self.consume_keyword("of")
            wname = self.expect_name().value
            self.consume_keyword("to")
            val = self.parse_expression()
            return SetControlProperty(line, wname, prop, val)
        if self.peek().type == "IDENT":
            name = self.advance().value
            if (self.peek().type == "STRING"
                    and self.peek(1).type in ("KEYWORD", "IDENT")
                    and str(self.peek(1).value).lower() == "column"):
                label = self.advance().value
                self.consume_keyword("column", "width", "to")
                val = self.parse_expression()
                return ListSetColumnWidth(line, name, label, val)
            if self.match_keyword("icon", "to"):
                self.consume_keyword("icon", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, name, "icon", val)
            if self.match_keyword("opacity", "to"):
                self.consume_keyword("opacity", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, name, "opacity", val)
            if self.match_keyword("fullscreen", "to"):
                self.consume_keyword("fullscreen", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, name, "fullscreen", val)
            if self.match_keyword("resizable", "to"):
                self.consume_keyword("resizable", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, name, "resizable", val)
            if self.match_keyword("on", "top", "to"):
                self.consume_keyword("on", "top", "to")
                val = self.parse_expression()
                return SetWindowProperty(line, name, "ontop", val)
            if (self.match_keyword("min", "size", "to")
                    or self.match_keyword("max", "size", "to")):
                which = self.peek().value.lower()
                prop = "minsize" if which == "min" else "maxsize"
                self.consume_keyword(which, "size", "to")
                w = self.parse_expression()
                self.consume_keyword("by")
                h = self.parse_expression()
                return SetWindowProperty(line, name, prop, (w, h))
            if self.match_keyword("tooltip", "to"):
                self.consume_keyword("tooltip", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "tooltip", val)
            if self.match_keyword("row") and self.peek(1).type == "NUMBER":
                self.consume_keyword("row")
                row_expr = self.parse_expression()
                self.consume_keyword("to")
                val = self.parse_expression()
                return ListViewSetRow(line, name, row_expr, val)
            if self.match_keyword("field", "widths", "to"):
                self.consume_keyword("field", "widths", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "fieldwidths", val)
            if self.match_keyword("grid", "lines", "to"):
                self.consume_keyword("grid", "lines", "to")
                tok = self.peek()
                if (tok.type not in ("IDENT", "KEYWORD")
                        or str(tok.value).lower() not in ("on", "off",
                                                          "true", "false")):
                    raise SEPLParseError(
                        "Expected on or off after 'grid lines to'", tok.line,
                        correction='set priceList grid lines to on'
                    )
                self.advance()
                on = str(tok.value).lower() in ("on", "true")
                return SetControlProperty(line, name, "gridlines",
                                          Literal(line, on))
            if self.match_keyword("text"):
                self.consume_keyword("text")
                self.consume_keyword("to")
                align = ""
                val = None
                if self.match_keyword("aligned"):
                    self.consume_keyword("aligned")
                    align = str(self.advance().value).lower()
                    if align in ("centered", "centred", "centre"):
                        align = "center"
                else:
                    val = self.parse_expression()
                    if self.match_keyword("in") and self.peek(1).type == "IDENT" \
                            and str(self.peek(1).value).lower() == "field":
                        self.consume_keyword("in")
                        self.advance()
                        field = int(self.expect("NUMBER").value)
                        return SetStatusField(line, name, val, field)
                    if self.match_keyword("aligned"):
                        self.consume_keyword("aligned")
                        align = str(self.advance().value).lower()
                        if align in ("centered", "centred", "centre"):
                            align = "center"
                if align and val is None:
                    return SetControlProperty(line, name, "text-alignment",
                                              Literal(line, ""), align)
                if align:
                    return SetControlProperty(line, name, "text", val, align)
                return SetControlProperty(line, name, "text", val)
            if self.match_keyword("layout", "to"):
                self.consume_keyword("layout", "to")
                layout = self.expect("IDENT").value
                return SetWindowLayout(line, name, layout)
            if self.match_keyword("label", "to"):
                self.consume_keyword("label", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "label", val)
            if (self.match_keyword("image", "to")
                    or self.match_keyword("picture", "to")):
                if self.match_keyword("image", "to"):
                    self.consume_keyword("image", "to")
                else:
                    self.consume_keyword("picture", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "image", val)
            if self.match_keyword("value", "to"):
                self.consume_keyword("value", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "value", val)
            if self.match_keyword("checked", "to"):
                self.consume_keyword("checked", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "checked", val)
            if self.match_keyword("enabled", "to"):
                self.consume_keyword("enabled", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "enabled", val)
            if self.match_keyword("editable", "to"):
                self.consume_keyword("editable", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "editable", val)
            if self.match_keyword("items", "to"):
                self.consume_keyword("items", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "items", val)
            if self.match_keyword("font", "to"):
                self.consume_keyword("font", "to")
                font_name = self.expect("STRING").value
                font_size = None
                bold = False
                italic = False
                while True:
                    if self.match_keyword("size"):
                        self.consume_keyword("size")
                        tok = self.peek()
                        if tok.type != "NUMBER":
                            raise SEPLParseError(
                                "Expected a number after 'size'", tok.line,
                                correction="set myLabel font to \"Arial\" size 14 bold"
                            )
                        font_size = Literal(line, self.advance().value)
                    elif self.match_keyword("bold"):
                        self.consume_keyword("bold")
                        bold = True
                    elif self.match_keyword("italic"):
                        self.consume_keyword("italic")
                        italic = True
                    else:
                        break
                return SetWidgetFont(line, name, font_name, font_size, bold, italic)
            if self.match_keyword("title", "to"):
                self.consume_keyword("title", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "title", val)
            if self.match_keyword("position", "to"):
                self.consume_keyword("position", "to")
                x = self.parse_expression()
                self.consume_keyword("by")
                y = self.parse_expression()
                return SetWindowProperty(line, name, "position", (x, y))
            if self.match_keyword("width", "to"):
                self.consume_keyword("width", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "width", val)
            if self.match_keyword("height", "to"):
                self.consume_keyword("height", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "height", val)
            if self.match_keyword("theme", "to"):
                self.consume_keyword("theme", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "theme", val)
            if self.match_keyword("language", "to"):
                self.consume_keyword("language", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "language", val)
            if self.match_keyword("color", "to"):
                self.consume_keyword("color", "to")
                val = self.parse_expression()
                return SetWidgetColour(line, name, "color", val)
            if self.match_keyword("background", "to"):
                self.consume_keyword("background", "to")
                val = self.parse_expression()
                return SetWidgetColour(line, name, "background", val)
            if self.match_keyword("caption", "to"):
                self.consume_keyword("caption", "to")
                val = self.parse_expression()
                return SetControlProperty(line, name, "caption", val)
        if self.peek().type == "IDENT" and self.peek(1).type == "KEYWORD" and self.peek(1).value == "to":
            fname = self.advance().value
            self.consume_keyword("to")
            val = self.parse_expression()
            return Assign(line, fname, val)
        raise SEPLParseError("Unknown 'set' form", line)

    def parse_try(self) -> Node:
        line = self.peek().line
        self.consume_keyword("try")
        body = self.parse_block()
        handler_var = None
        handler = []
        if self.match_keyword("if", "an", "error", "occurs"):
            self.consume_keyword("if", "an", "error", "occurs")
            if self.match_keyword("as"):
                self.consume_keyword("as")
                handler_var = self.expect("IDENT").value
            handler = self.parse_block()
        return Try(line, body, handler_var, handler)

    def parse_raise(self) -> Node:
        line = self.peek().line
        self.consume_keyword("raise")
        self.consume_keyword("an", "error", "saying")
        msg = self.parse_expression()
        return Raise(line, msg)

    def parse_import(self) -> Node:
        line = self.peek().line
        self.consume_keyword("import")
        name = self.expect_name().value
        alias = None
        if self.match_keyword("as"):
            self.consume_keyword("as")
            alias = self.expect_name().value
        return ImportModule(line, name, alias)

    def parse_from_import(self) -> Node:
        line = self.peek().line
        self.consume_keyword("from")
        module = self.expect_name().value
        self.consume_keyword("import")
        if self.peek().type == "OP" and self.peek().value == "*":
            self.advance()
            return FromImport(line, module, [("*", None)])
        names = []
        while True:
            name = self.expect_name().value
            alias = None
            if self.match_keyword("as"):
                self.consume_keyword("as")
                alias = self.expect_name().value
            names.append((name, alias))
            if self.peek().type == "PUNCT" and self.peek().value == ",":
                self.advance()
            else:
                break
        return FromImport(line, module, names)

    def parse_draw(self) -> Node:
        """draw a rectangle/circle/line/text on a canvas control."""
        line = self.peek().line
        self.advance()  # draw
        if self.match_keyword("a", "rectangle"):
            kind = "rectangle"
            self.consume_keyword("a", "rectangle")
        elif self.match_keyword("a", "circle"):
            kind = "circle"
            self.consume_keyword("a", "circle")
        elif self.match_keyword("a", "line"):
            kind = "line"
            self.consume_keyword("a", "line")
        elif self.match_keyword("text"):
            kind = "text"
            self.consume_keyword("text")
        else:
            raise SEPLParseError(
                "Unknown 'draw' form",
                line,
                correction="draw a rectangle / a circle / a line / text "
                           "... on <canvas>")
        params = {}
        if kind == "text":
            params["text"] = self.parse_expression()
            self.consume_keyword("on")
            target = self.expect_name().value
            self.consume_keyword("at")
            params["x"] = self.parse_expression()
            params["y"] = self.parse_expression()
        else:
            self.consume_keyword("on")
            target = self.expect_name().value
            if kind == "line":
                self.consume_keyword("from")
                params["x"] = self.parse_expression()
                params["y"] = self.parse_expression()
                self.consume_keyword("to")
                params["x2"] = self.parse_expression()
                params["y2"] = self.parse_expression()
            else:
                self.consume_keyword("at")
                params["x"] = self.parse_expression()
                params["y"] = self.parse_expression()
                self.consume_keyword("with", "size")
                if kind == "rectangle":
                    params["w"] = self.parse_expression()
                    if self.match_keyword("by"):
                        self.consume_keyword("by")
                    params["h"] = self.parse_expression()
                else:
                    params["r"] = self.parse_expression()
        color = None
        filled = False
        while True:
            if color is None and self.match_keyword("color"):
                self.consume_keyword("color")
                color = self.parse_expression()
            elif not filled and self.match_keyword("filled"):
                self.advance()
                filled = True
            else:
                break
        return DrawOn(line, target, kind, params, color, filled)

    def parse_when(self) -> Node:
        line = self.peek().line
        self.consume_keyword("when")
        if self.match_keyword("the", "app", "is", "idle"):
            self.consume_keyword("the", "app", "is", "idle")
            body = self.parse_block()
            return BindEvent(line, "__app__", "idle", body)
        if self.match_keyword("files", "are", "dropped", "on"):
            self.consume_keyword("files", "are", "dropped", "on")
            widget = self.expect_name().value
            body = self.parse_block()
            return WhenDropped(line, widget, body)
        control = self.expect_name().value
        self.consume_keyword("is")
        evt_tok = self.expect_name()
        event_word = str(evt_tok.value).lower()
        body = self.parse_block()
        return BindEvent(line, control, event_word, body)

    def parse_find(self) -> Node:
        line = self.peek().line
        self.consume_keyword("find")
        if self.match_keyword("all"):
            self.consume_keyword("all")
            # Structured form: find all records in <table> in <db> [where <cond>]
            if (self.peek().type in ("IDENT", "KEYWORD")
                    and str(self.peek().value).lower() == "records"
                    and str(self.peek(1).value).lower() == "in"):
                self.advance()
                self.consume_keyword("in")
                table = self.expect_name().value
                self.consume_keyword("in")
                db = self.expect_name().value
                cond = None
                if self.match_keyword("where"):
                    self.consume_keyword("where")
                    cond = self.parse_expression()
                return FindRecords(line, table, db, cond)
            table = self.advance().value
            self.consume_keyword("in")
            db = self.expect("IDENT").value
            return FindAll(line, table, db)
        if self.match_keyword("the"):
            self.consume_keyword("the")
            table = self.advance().value
            self.consume_keyword("whose")
            fld = self.expect("IDENT").value
            self.consume_keyword("is")
            val = self.parse_expression()
            return FindOne(line, table, "__current_db__", fld, val)
        raise SEPLParseError("Unknown 'find' form", line)

    def parse_change(self) -> Node:
        line = self.peek().line
        self.consume_keyword("change")
        self.consume_keyword("the")
        table = self.advance().value
        if self.peek().type == "PUNCT" and self.peek().value == ".":
            self.advance()
        fld = self.expect("IDENT").value
        self.consume_keyword("to")
        val = self.parse_expression()
        return UpdateRow(line, table, "__current_db__", fld, val)

    def parse_update(self) -> Node:
        line = self.peek().line
        self.advance()
        all_records = False
        if self.match_keyword("all"):
            self.consume_keyword("all")
            self.consume_keyword("records")
            all_records = True
        if self.match_keyword("in"):
            self.consume_keyword("in")
        table = self.expect_name().value
        self.consume_keyword("in")
        db = self.expect_name().value
        self.expect("OP", ":")
        sets = []
        if self.peek().type == "INDENT":
            self.advance()
            while self.peek().type not in ("DEDENT", "EOF"):
                self.consume_keyword("set")
                fname = self.expect_name().value
                self.expect("OP", "=")
                val = self.parse_expression()
                cond = None
                if self.match_keyword("where"):
                    self.consume_keyword("where")
                    cond = self.parse_expression()
                sets.append((fname, val, cond))
            if self.peek().type == "DEDENT":
                self.advance()
        if not all_records and not any(c is not None for _, _, c in sets):
            raise SEPLParseError(
                "'update' without a where condition would change every record",
                line, correction="Add a where condition, or say 'update all records'"
            )
        return UpdateRecords(line, table, db, sets, all_records)

    def parse_delete_records(self) -> Node:
        line = self.peek().line
        self.advance()
        all_records = False
        if self.match_keyword("all"):
            self.consume_keyword("all")
            self.consume_keyword("records")
            all_records = True
        else:
            self.consume_keyword("records")
        self.consume_keyword("from")
        table = self.expect_name().value
        self.consume_keyword("in")
        db = self.expect_name().value
        cond = None
        if self.match_keyword("where"):
            self.consume_keyword("where")
            cond = self.parse_expression()
        if not all_records and cond is None:
            raise SEPLParseError(
                "'delete' without a where condition would remove every record",
                line,
                correction="Add a where condition, or say 'delete all records'"
            )
        return DeleteRecords(line, table, db, cond, all_records)

    def parse_give_property(self) -> Node:
        line = self.peek().line
        self.consume_keyword("give", "it", "a", "property", "called")
        name = self.expect("IDENT").value
        return Assign(line, "__property__", Literal(line, name))

    def parse_query_statement(self) -> Node:
        line = self.peek().line
        self.consume_keyword("query")
        db = self.expect("IDENT").value
        self.consume_keyword("with")
        sql = self.parse_expression()
        params = []
        if self.match_keyword("parameters"):
            self.consume_keyword("parameters")
            self.expect("PUNCT", "[")
            if not (self.peek().type == "PUNCT" and self.peek().value == "]"):
                while True:
                    params.append(self.parse_expression())
                    if self.peek().type == "PUNCT" and self.peek().value == ",":
                        self.advance()
                    else:
                        break
            self.expect("PUNCT", "]")
        return ParameterisedQuery(line, db, sql, params)

    def _parse_call_arguments(self) -> Tuple[List[Node], Dict[str, Node]]:
        """Parse `(expr, ..., name = expr, ...)` returning (args, kwargs)."""
        self.expect("OP", "(")
        args: List[Node] = []
        kwargs: Dict[str, Node] = {}
        if not (self.peek().type == "OP" and self.peek().value == ")"):
            while True:
                if (self.peek().type == "IDENT"
                        and self.peek(1).type == "OP" and self.peek(1).value == "="):
                    kname = self.advance().value
                    self.advance()
                    kwargs[kname] = self.parse_expression()
                else:
                    args.append(self.parse_expression())
                if self.peek().type == "PUNCT" and self.peek().value == ",":
                    self.advance()
                else:
                    break
        self.expect("OP", ")")
        return args, kwargs

    def parse_call_expr(self) -> Node:
        line = self.peek().line
        tok = self.peek()
        if tok.type != "IDENT":
            raise SEPLParseError("Expected function name", line)
        name = self.advance().value
        if self.peek().type == "PUNCT" and self.peek().value == ".":
            self.advance()
            member = self.expect("IDENT").value
            args, kwargs = self._parse_call_arguments()
            return CallExpr(line, member, args, module=name, kwargs=kwargs)
        args, kwargs = self._parse_call_arguments()
        return CallExpr(line, name, args, kwargs=kwargs)

    # --- expressions ---

    def parse_expression(self) -> Node:
        return self.parse_or()

    def parse_or(self) -> Node:
        left = self.parse_and()
        while self.match_keyword("or"):
            line = self.peek().line
            self.advance()
            right = self.parse_and()
            left = BinOp(line, "or", left, right)
        return left

    def parse_and(self) -> Node:
        left = self.parse_not()
        while self.match_keyword("and"):
            line = self.peek().line
            self.advance()
            right = self.parse_not()
            left = BinOp(line, "and", left, right)
        return left

    def parse_not(self) -> Node:
        if self.match_keyword("not"):
            line = self.peek().line
            self.advance()
            operand = self.parse_not()
            return UnaryOp(line, "not", operand)
        return self.parse_comparison()

    def parse_comparison(self) -> Node:
        left = self.parse_additive()
        while True:
            tok = self.peek()
            if tok.type == "OP" and tok.value in ("==", "!=", ">", "<", ">=", "<="):
                self.advance()
                right = self.parse_additive()
                left = BinOp(tok.line, tok.value, left, right)
            elif tok.type == "KEYWORD" and tok.value == "contains":
                self.advance()
                right = self.parse_additive()
                if isinstance(left, Identifier):
                    left = DictContains(tok.line, right, left.name)
                else:
                    left = BinOp(tok.line, "contains", left, right)
            elif (tok.type == "KEYWORD" and tok.value == "has"
                  and self.peek(1).type == "KEYWORD" and self.peek(1).value == "key"):
                self.advance()
                self.advance()
                right = self.parse_additive()
                if isinstance(left, Identifier):
                    left = DictHasKey(tok.line, right, left.name)
                else:
                    left = BinOp(tok.line, "hasKey", left, right)
            else:
                break
        return left

    def parse_additive(self) -> Node:
        left = self.parse_multiplicative()
        while self.peek().type == "OP" and self.peek().value in ("+", "-"):
            tok = self.advance()
            right = self.parse_multiplicative()
            left = BinOp(tok.line, tok.value, left, right)
        return left

    def parse_multiplicative(self) -> Node:
        left = self.parse_power()
        while self.peek().type == "OP" and self.peek().value in ("*", "/", "%"):
            tok = self.advance()
            right = self.parse_power()
            left = BinOp(tok.line, tok.value, left, right)
        return left

    def parse_power(self) -> Node:
        left = self.parse_unary()
        if self.peek().type == "OP" and self.peek().value == "^":
            tok = self.advance()
            right = self.parse_power()
            return BinOp(tok.line, "^", left, right)
        return left

    def parse_unary(self) -> Node:
        if self.peek().type == "OP" and self.peek().value == "-":
            tok = self.advance()
            operand = self.parse_unary()
            return UnaryOp(tok.line, "-", operand)
        return self.parse_postfix()

    def parse_postfix(self) -> Node:
        expr = self.parse_primary()
        while True:
            if self.peek().type == "PUNCT" and self.peek().value == ".":
                self.advance()
                attr = self.expect_name().value
                if self.peek().type == "OP" and self.peek().value == "(":
                    args, kwargs = self._parse_call_arguments()
                    expr = MethodCall(expr.line, expr, attr, args,
                                      kwargs=kwargs)
                else:
                    expr = AttributeAccess(expr.line, expr, attr)
            elif self.peek().type == "PUNCT" and self.peek().value == "[":
                self.advance()
                index = self.parse_expression()
                self.expect("PUNCT", "]")
                expr = IndexGet(expr.line, expr, index)
            else:
                break
        return expr

    def parse_primary(self) -> Node:
        tok = self.peek()
        line = tok.line
        # Allow keyword-named stdlib functions: contains(...), first(...), last(...)
        # Only treat as a call if the keyword is immediately followed by `(`.
        if (tok.type == "KEYWORD"
                and self.peek(1).type == "OP" and self.peek(1).value == "("):
            name = self.advance().value
            args, kwargs = self._parse_call_arguments()
            return CallExpr(line, name, args, kwargs=kwargs)
        if tok.type == "NUMBER":
            self.advance()
            return Literal(line, tok.value)
        if tok.type == "STRING":
            # `"key" from dictName` is dict access — check before bare literal
            if self.peek(1).type in ("KEYWORD", "IDENT") and str(self.peek(1).value).lower() == "from":
                key = self.advance().value
                self.consume_keyword("from")
                dvar = self.expect("IDENT").value
                return DictGet(line, Literal(line, key), dvar)
            self.advance()
            return Literal(line, tok.value)
        if tok.type == "KEYWORD" and tok.value in ("true", "false", "nothing"):
            self.advance()
            val = True if tok.value == "true" else (False if tok.value == "false" else None)
            return Literal(line, val)
        if tok.type == "PUNCT" and tok.value == "[":
            self.advance()
            items = []
            if not (self.peek().type == "PUNCT" and self.peek().value == "]"):
                while True:
                    items.append(self.parse_expression())
                    if self.peek().type == "PUNCT" and self.peek().value == ",":
                        self.advance()
                    else:
                        break
            self.expect("PUNCT", "]")
            return ListLiteral(line, items)
        if tok.type == "PUNCT" and tok.value == "{":
            self.advance()
            items = []
            if not (self.peek().type == "PUNCT" and self.peek().value == "}"):
                while True:
                    k = self.parse_expression()
                    self.expect("OP", ":")
                    v = self.parse_expression()
                    items.append((k, v))
                    if self.peek().type == "PUNCT" and self.peek().value == ",":
                        self.advance()
                    else:
                        break
            self.expect("PUNCT", "}")
            return DictLiteral(line, items)
        if tok.type == "OP" and tok.value == "(":
            self.advance()
            expr = self.parse_expression()
            self.expect("OP", ")")
            return expr
        if tok.type == "KEYWORD" and tok.value == "convert":
            self.advance()
            val = self.parse_primary()
            self.consume_keyword("to")
            ttype = self.advance().value
            return Convert(line, val, ttype)
        if tok.type == "KEYWORD" and tok.value == "read":
            self.advance()
            self.consume_keyword("the", "file")
            path = self.parse_expression()
            return FileRead(line, path)
        if tok.type == "KEYWORD" and tok.value == "ask":
            if self.match_keyword("a", "question", "saying"):
                self.consume_keyword("a", "question", "saying")
                prompt = self.parse_expression()
                return QuestionDialog(line, prompt)
            if self.match_keyword("for", "text", "saying"):
                self.consume_keyword("for", "text", "saying")
                prompt = self.parse_expression()
                return InputDialog(line, prompt, "text")
            if self.match_keyword("for", "a", "number", "saying"):
                self.consume_keyword("for", "a", "number", "saying")
                prompt = self.parse_expression()
                return InputDialog(line, prompt, "number")
            return self.parse_ask()
        if tok.type == "KEYWORD" and tok.value == "the" \
                and self.peek(1).type in ("KEYWORD", "IDENT") \
                and str(self.peek(1).value).lower() in ("file", "folder", "color") \
                and self.peek(2).type == "KEYWORD" and self.peek(2).value == "to" \
                and self.peek(3).type in ("KEYWORD", "IDENT") \
                and str(self.peek(3).value).lower() in ("open", "save", "choose"):
            second = str(self.peek(1).value).lower()
            fourth = str(self.peek(3).value).lower()
            self.advance()
            self.advance()
            self.advance()
            self.advance()
            if second == "file" and fourth == "open":
                return FileOpenDialog(line)
            if second == "file" and fourth == "save":
                return FileSaveDialog(line)
            if second == "folder":
                return FolderDialog(line)
            return ColorDialog(line)
        if (tok.type == "KEYWORD" and tok.value == "the"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "menu"
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() == "item"
                and self.peek(3).type in ("KEYWORD", "IDENT")
                and str(self.peek(3).value).lower() == "text"):
            self.advance()
            self.advance()
            self.advance()
            self.advance()
            return MenuLabelText(line)
        if (tok.type == "KEYWORD" and tok.value == "the"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "file"):
            self.advance()
            self.advance()
            path = self.parse_expression()
            self.consume_keyword("exists")
            return FileExists(line, path)
        if tok.type in ("IDENT", "KEYWORD") and tok.value == "caret" \
                and self.peek(1).type in ("KEYWORD", "IDENT") \
                and str(self.peek(1).value).lower() in ("line", "column", "col"):
            self.advance()
            part = str(self.advance().value).lower()
            part = "column" if part in ("column", "col") else "line"
            self.consume_keyword("in")
            cname = self.expect_name().value
            return ReadCaret(line, cname, part)
        if (tok.type == "KEYWORD" and tok.value == "text"
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "in"
                and not (self.peek(2).type == "IDENT"
                         and str(self.peek(2).value).lower() in ANSI_COLORS)):
            self.advance()
            self.consume_keyword("in")
            cname = self.expect("IDENT").value
            return ReadControlText(line, cname)
        if tok.type == "KEYWORD" and tok.value == "value" \
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "in":
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadControlValue(line, cname)
        if (tok.type == "KEYWORD" and tok.value == "the"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "canvas"
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() == "mouse"
                and self.peek(3).type in ("KEYWORD", "IDENT")
                and str(self.peek(3).value).lower() == "in"):
            self.advance()
            self.advance()
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadCanvasMouse(line, cname)
        key_what = ""
        if (tok.type == "KEYWORD" and tok.value == "the"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "canvas"
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() in ("key", "shift")
                and self.peek(3).type in ("KEYWORD", "IDENT")
                and str(self.peek(3).value).lower() == "in"):
            key_what = str(self.peek(2).value).lower()
            self.advance()
            self.advance()
            self.advance()
            self.advance()
        elif (tok.type in ("IDENT", "KEYWORD")
                and str(tok.value).lower() == "canvas"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() in ("key", "shift")
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() == "in"):
            key_what = str(self.peek(1).value).lower()
            self.advance()
            self.advance()
            self.advance()
        if key_what:
            cname = self.expect_name().value
            return ReadCanvasKey(line, cname, key_what)
        if (tok.type in ("IDENT", "KEYWORD")
                and str(tok.value).lower() == "canvas"
                and str(self.peek(1).value).lower() == "mouse"
                and str(self.peek(2).value).lower() == "in"):
            self.advance()
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadCanvasMouse(line, cname)
        if tok.type in ("IDENT", "KEYWORD") and str(tok.value).lower() \
                in ("position", "size", "scroll") \
                and self.peek(1).type in ("KEYWORD", "IDENT") \
                and str(self.peek(1).value).lower() == "in":
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadWindowInfo(line, str(tok.value).lower(), cname)
        if tok.type in ("IDENT", "KEYWORD") and str(tok.value).lower() \
                in ("maximized", "minimized") \
                and self.peek(1).type in ("KEYWORD", "IDENT") \
                and str(self.peek(1).value).lower() == "in":
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadWindowState(line, str(tok.value).lower(), cname)
        if tok.type in ("IDENT", "KEYWORD") and str(tok.value).lower() == "item" \
                and self.peek(1).type in ("IDENT", "KEYWORD") \
                and str(self.peek(1).value).lower() == "count" \
                and self.peek(2).type in ("KEYWORD", "IDENT") \
                and str(self.peek(2).value).lower() == "in":
            self.advance()
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadItemCount(line, cname)
        if tok.type in ("IDENT", "KEYWORD") and str(tok.value).lower() == "selected" \
                and self.peek(1).type in ("IDENT", "KEYWORD") \
                and str(self.peek(1).value).lower() in ("row", "number") \
                and self.peek(2).type in ("KEYWORD", "IDENT") \
                and str(self.peek(2).value).lower() == "in":
            which = str(self.peek(1).value).lower()
            self.advance()
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadSelectedRow(line, cname, which)
        if tok.type in ("IDENT", "KEYWORD") \
                and str(tok.value).lower() == "field" \
                and self.peek(1).type == "NUMBER" \
                and self.peek(2).type in ("IDENT", "KEYWORD") \
                and str(self.peek(2).value).lower() == "of":
            self.advance()
            fnum = self.parse_expression()
            self.consume_keyword("of")
            cname = self.expect_name().value
            return ReadStatusField(line, cname, fnum)
        if tok.type in ("IDENT", "KEYWORD") \
                and str(tok.value).lower() == "the":
            nxt = str(self.peek(1).value).lower() \
                if self.peek(1).type in ("KEYWORD", "IDENT") else ""
            if nxt == "clipboard":
                self.advance()
                self.advance()
                return ReadClipboard(line)
            if nxt == "mouse" and str(self.peek(2).value).lower() == "position":
                self.advance()
                self.advance()
                self.advance()
                return ReadMousePosition(line)
            if nxt == "dropped" and str(self.peek(2).value).lower() == "files":
                self.advance()
                self.advance()
                self.advance()
                return ReadDroppedFiles(line)
            if nxt == "dialog" and str(self.peek(2).value).lower() == "result":
                self.advance()
                self.advance()
                self.advance()
                return ReadDialogResult(line)
        if tok.type == "IDENT" and tok.value == "selection" \
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "in":
            self.advance()
            self.advance()
            cname = self.expect_name().value
            return ReadSelection(line, cname)
        if (tok.type == "KEYWORD" and tok.value == "first"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "item"
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() == "in"):
            self.advance()
            self.consume_keyword("item", "in")
            target = self.parse_primary()
            return ListFirst(line, target)
        if (tok.type == "KEYWORD" and tok.value == "last"
                and self.peek(1).type in ("KEYWORD", "IDENT")
                and str(self.peek(1).value).lower() == "item"
                and self.peek(2).type in ("KEYWORD", "IDENT")
                and str(self.peek(2).value).lower() == "in"):
            self.advance()
            self.consume_keyword("item", "in")
            target = self.parse_primary()
            return ListLast(line, target)
        if tok.type == "IDENT" and str(tok.value).lower() == "item":
            # Contextual: try to parse `item <expr> in <ident>` as list access.
            # If that fails, treat `item` as an ordinary identifier reference.
            save = self.pos
            self.advance()  # consume `item`
            try:
                idx = self.parse_expression()
                if self.match_keyword("in"):
                    self.consume_keyword("in")
                    var = self.expect_name().value
                    return ListAccess(line, Identifier(line, var), idx)
            except SEPLParseError:
                pass
            self.pos = save
            self.advance()  # consume `item`
            return Identifier(line, "item")
        if (tok.type == "KEYWORD" and tok.value == "number"
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "of"):
            self.advance()
            self.consume_keyword("of")
            if (self.peek().type in ("IDENT", "KEYWORD")
                    and str(self.peek().value).lower() in ("items", "records")):
                self.advance()
            self.consume_keyword("in")
            target = self.parse_primary()
            return ListCount(line, target)
        if tok.type == "KEYWORD" and tok.value == "open":
            self.advance()
            self.consume_keyword("the", "database")
            path = self.parse_expression()
            var = ""
            if self.match_keyword("as"):
                self.consume_keyword("as")
                var = self.expect_name().value
            return OpenDatabase(line, path, var)
        if tok.type == "KEYWORD" and tok.value == "find":
            return self.parse_find()
        if tok.type == "KEYWORD" and tok.value == "query":
            return self.parse_query_statement()
        if (tok.type == "KEYWORD" and tok.value == "keys"
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "of"):
            self.advance()
            self.consume_keyword("of")
            var = self.expect("IDENT").value
            return DictKeys(line, var)
        if (tok.type == "KEYWORD" and tok.value == "values"
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "of"):
            self.advance()
            self.consume_keyword("of")
            var = self.expect("IDENT").value
            return DictValues(line, var)
        if tok.type == "KEYWORD" and tok.value == "current" \
                and self.peek(1).type == "KEYWORD" and self.peek(1).value == "directory":
            self.advance()
            self.advance()
            if self.peek().type == "OP" and self.peek().value == "(":
                self.advance()
                self.expect("OP", ")")
            return CallExpr(line, "currentDirectory", [])
        if tok.type == "IDENT":
            name = self.advance().value
            if self.peek().type == "OP" and self.peek().value == "(":
                args, kwargs = self._parse_call_arguments()
                return CallExpr(line, name, args, kwargs=kwargs)
            return Identifier(line, name, col=tok.col)
        if tok.type == "KEYWORD":
            self.advance()
            return Identifier(line, tok.value, col=tok.col)
        raise SEPLParseError(
            f"Unexpected token in expression: {tok.type} {tok.value!r}",
            line,
            correction="Expected a literal, identifier, or expression"
        )


# ============================================================================
# INTERPRETER
# ============================================================================

class ReturnSignal(Exception):
    def __init__(self, value):
        self.value = value


class SkipSignal(Exception):
    pass


class StopLoopSignal(Exception):
    pass


_IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


def _safe_ident(name: str, line: int) -> str:
    # C-level check; faster than the compiled regex on the hot path.
    if name.isidentifier():
        return name
    raise SEPLRuntimeError(
        f"Unsafe SQL identifier '{name}'", line,
        correction="Use only letters, digits and underscores"
    )


class SEPLObject:
    def __init__(self, class_def: ClassDef):
        self.class_def = class_def
        self.properties: Dict[str, Any] = {p: None for p in class_def.properties}
        self.methods = {m.name: m for m in class_def.methods}

    def get_method(self, name: str) -> Optional[TaskDef]:
        return self.methods.get(name)


def _wrap_py_value(value: Any) -> Any:
    if callable(value) and not isinstance(value, type):
        return PyCallable(value, getattr(value, "__name__", "callable"))
    return value


class PyCallable:
    def __init__(self, fn: Any, name: str):
        self.fn = fn
        self.name = name

    def call(self, args: List[Any], kwargs: Dict[str, Any]) -> Any:
        try:
            result = self.fn(*args, **kwargs)
        except (TypeError, ValueError, ZeroDivisionError, OverflowError) as e:
            raise SEPLRuntimeError(
                f"Error calling Python function '{self.name}': {e}"
            )
        return _wrap_py_value(result)

    def __call__(self, *args: Any, **kwargs: Any) -> Any:
        return self.call(list(args), kwargs)


class PyModule:
    def __init__(self, module: Any, name: str):
        self.module = module
        self.name = name

    def get_attr(self, attr: str) -> Any:
        if not hasattr(self.module, attr):
            raise SEPLRuntimeError(
                f"Python module '{self.name}' has no attribute '{attr}'"
            )
        return _wrap_py_value(getattr(self.module, attr))


class Interpreter:
    def __init__(self):
        self.globals: Dict[str, Any] = {}
        self.constants: set = set()
        self.tasks: Dict[str, TaskDef] = {}
        self.classes: Dict[str, ClassDef] = {}
        self.modules: Dict[str, 'SEPLModule'] = {}
        self.stdin_fn = input
        self.stdout_fn = print
        self.debug = "--debug" in sys.argv
        self.windows: Dict[str, Any] = {}
        self.widgets: Dict[str, Any] = {}
        self.widget_types: Dict[str, str] = {}
        self.widget_paths: Dict[str, str] = {}
        self.editor_state: Dict[str, Dict[str, Any]] = {}
        self.layouts: Dict[str, Any] = {}
        self.menus: Dict[str, Any] = {}
        self.menu_items: Dict[str, Any] = {}
        self.menu_item_menu: Dict[str, str] = {}
        self.tree_items: Dict[str, Any] = {}
        self.wx_app: Optional[Any] = None
        self.event_records: Dict[int, list] = {}
        self.timers: Dict[str, Any] = {}
        self.menu_item_radio: Dict[str, bool] = {}
        self.dropped_files: List[str] = []
        self.modal_result: Any = None
        self.databases: Dict[str, sqlite3.Connection] = {}
        self.last_database: Optional[str] = None
        self.current_window_name: Optional[str] = None
        self._last_shown_window: Optional[str] = None
        self._evloop_window = None
        self._task_stack: List[str] = []
        self.source_path: Optional[str] = None
        self.source_lines: Optional[List[str]] = None
        self._source_cache: Dict[str, Optional[List[str]]] = {}
        self._close_vetoed = False
        self._close_was_vetoed = False
        self._closed_windows = []
        self._sepl_force_close = False
        self._suppress_tab_events = False

    def _source_lines_for(self, path: Optional[str]) -> Optional[List[str]]:
        if not path:
            return None
        if path not in self._source_cache:
            try:
                with open(path, "r", encoding="utf-8", errors="replace") as f:
                    self._source_cache[path] = f.read().splitlines()
            except OSError:
                self._source_cache[path] = None
        return self._source_cache[path]

    def format_error(self, err: SEPLError) -> str:
        lines = getattr(err, "source_lines", None)
        if lines is None:
            lines = self.source_lines
        if lines is None:
            lines = self._source_lines_for(self.source_path)
        return err.format(lines, color=False)
        self.last_menu_label: str = ""

    def run(self, nodes: List[Node]):
        for node in nodes:
            self.execute(node, self.globals)

    def execute(self, node: Node, env: Dict[str, Any]):
        exec_ = self.execute
        t = type(node)
        if t is Assign:
            target = node.target
            if isinstance(target, str):
                if target in self.constants:
                    raise SEPLRuntimeError(
                        f"Cannot reassign constant '{target}'", node.line
                    )
                val = self.eval(node.value, env)
                if target not in env and target in self.globals:
                    self.globals[target] = val
                else:
                    env[target] = val
                if isinstance(val, sqlite3.Connection):
                    self.databases[target] = val
                    self.last_database = target
            else:
                val = self.eval(node.value, env)
                self.assign_target(target, val, env)
            return
        if t is Say:
            val = self.eval(node.value, env)
            text = self._to_text(val)
            color = node.color
            if color is None and node.color_expr is not None:
                raw = self._to_text(self.eval(node.color_expr, env))
                color = raw.strip().lower()
                if color not in ANSI_COLORS:
                    raise SEPLRuntimeError(
                        f"Unknown color '{raw}'", node.line,
                        correction='Use a color name like "red" or "blue"')
            if color:
                code = ANSI_COLORS.get(node.color if node.color else color)
                if code is not None:
                    text = f"\033[{code}m{text}\033[0m"
            if node.ending is not None:
                self.stdout_fn(text, end=self._to_text(self.eval(node.ending, env)),
                               flush=True)
            else:
                self.stdout_fn(text)
            return
        if t is Return:
            val = self.eval(node.value, env) if node.value else None
            raise ReturnSignal(val)
        if t is Skip:
            raise SkipSignal()
        if t is StopLoop:
            raise StopLoopSignal()
        if t is CancelClose:
            self._close_vetoed = True
            return
        if t is ListAdd:
            val = self.eval(node.value, env)
            lst = self._resolve_container(node.list_var, env, node.line)
            if not isinstance(lst, list):
                raise SEPLRuntimeError(f"'{node.list_var}' is not a list", node.line)
            lst.append(val)
            return
        if t is DictSet:
            key = self.eval(node.key, env)
            val = self.eval(node.value, env)
            d = self._resolve_container(node.dict_var, env, node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(f"'{node.dict_var}' is not a dictionary", node.line)
            d[key] = val
            return
        if t is If:
            truthy = self._truthy
            ev = self.eval
            for cond, body in node.branches:
                if truthy(ev(cond, env)):
                    for n in body:
                        exec_(n, env)
                    return
            if node.otherwise:
                for n in node.otherwise:
                    exec_(n, env)
            return
        if t is RepeatWhile:
            ev = self.eval
            truthy = self._truthy
            cond = node.condition
            body = node.body
            while truthy(ev(cond, env)):
                try:
                    for n in body:
                        exec_(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
            return
        if t is RepeatTimes:
            count = int(self.eval(node.count, env))
            body = node.body
            for _ in range(count):
                try:
                    for n in body:
                        exec_(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
            return
        if t is RepeatUntil:
            ev = self.eval
            truthy = self._truthy
            cond = node.condition
            body = node.body
            while not truthy(ev(cond, env)):
                try:
                    for n in body:
                        exec_(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
            return
        if t is ForEach:
            coll = self.eval(node.collection, env)
            items = list(coll.keys()) if isinstance(coll, dict) else list(coll)
            var = node.var
            body = node.body
            for item in items:
                env[var] = item
                try:
                    for n in body:
                        exec_(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
            return
        if isinstance(node, Program):
            for n in node.body:
                exec_(n, env)
        elif isinstance(node, ModuleDef):
            mod = SEPLModule(node.name, self)
            self.modules[node.name] = mod
            for n in node.body:
                mod.execute_node(n)
        elif isinstance(node, UseModule):
            if node.name not in self.modules:
                path = node.name + ".se"
                if os.path.exists(path):
                    with open(path, "r", encoding="utf-8") as f:
                        src = f.read()
                    lexer = Lexer(src)
                    tokens = lexer.tokenize()
                    parser = Parser(tokens)
                    ast = parser.parse()
                    before = set(self.tasks.keys())
                    self.run(ast)
                    mod = SEPLModule(node.name, self)
                    for tname, tdef in self.tasks.items():
                        if tname not in before:
                            mod.tasks[tname] = tdef
                    self.modules[node.name] = mod
                else:
                    raise SEPLRuntimeError(
                        f"Module '{node.name}' not found", node.line,
                        correction="Create a file named " + node.name + ".se"
                    )
        elif isinstance(node, Assign):
            if node.target == "__property__":
                return
            if isinstance(node.target, str):
                if node.target in self.constants:
                    raise SEPLRuntimeError(
                        f"Cannot reassign constant '{node.target}'", node.line
                    )
                val = self.eval(node.value, env)
                if node.target in self.globals and node.target not in env:
                    self.globals[node.target] = val
                else:
                    env[node.target] = val
                # Track database aliases
                if isinstance(val, sqlite3.Connection):
                    self.databases[node.target] = val
                    self.last_database = node.target
            else:
                val = self.eval(node.value, env)
                self.assign_target(node.target, val, env)
        elif isinstance(node, ConstantDef):
            val = self.eval(node.value, env)
            env[node.name] = val
            self.constants.add(node.name)
        elif isinstance(node, Say):
            val = self.eval(node.value, env)
            text = self._to_text(val)
            color = node.color
            if color is None and node.color_expr is not None:
                raw = self._to_text(self.eval(node.color_expr, env))
                color = raw.strip().lower()
                if color not in ANSI_COLORS:
                    raise SEPLRuntimeError(
                        f"Unknown color '{raw}'", node.line,
                        correction='Use a color name like "red" or "blue"')
            if color:
                code = ANSI_COLORS.get(node.color if node.color else color)
                if code is not None:
                    text = f"\033[{code}m{text}\033[0m"
            if node.ending is not None:
                self.stdout_fn(text, end=self._to_text(self.eval(node.ending, env)),
                               flush=True)
            else:
                self.stdout_fn(text)
        elif isinstance(node, Cls):
            self.stdout_fn("\033[2J\033[H", end="", flush=True)
        elif isinstance(node, CloseWindow):
            if node.name not in self.windows:
                raise SEPLRuntimeError(f"Window '{node.name}' not found", node.line)
            win = self.windows[node.name]
            self._sepl_force_close = True
            win.Close()
            self._sepl_force_close = False
            close_vetoed = bool(getattr(self, "_close_was_vetoed", False))
            self._close_was_vetoed = False
            try:
                being_deleted = bool(win.IsBeingDeleted())
            except Exception:
                being_deleted = True
            if close_vetoed:
                being_deleted = False
            elif not being_deleted:
                being_deleted = True
            if being_deleted:
                self._closed_windows.append(win)
                del self.windows[node.name]
                if self.current_window_name == node.name:
                    self.current_window_name = None
                if getattr(self, "_evloop_window", None) is win:
                    state = _SEPL_EVLOOP_STATE
                    if state["loops"] and state["loops"][-1] is win:
                        outermost = (len(state["loops"]) == 1
                                     and state["owner"] is self)
                        self._destroy_other_windows(
                            win, own_only=not outermost,
                            keep=None if outermost else list(state["loops"]))
                    elif not state["loops"]:
                        self._destroy_other_windows(win)
        elif isinstance(node, ImportModule):
            try:
                mod = importlib.import_module(node.name)
            except ImportError as e:
                raise SEPLRuntimeError(
                    f"Cannot import Python module '{node.name}': {e}", node.line,
                    correction="Check the module name or install it first"
                )
            env[node.alias or node.name] = PyModule(mod, node.name)
        elif isinstance(node, FromImport):
            try:
                mod = importlib.import_module(node.module)
            except ImportError as e:
                raise SEPLRuntimeError(
                    f"Cannot import Python module '{node.module}': {e}", node.line,
                    correction="Check the module name or install it first"
                )
            if node.names and node.names[0][0] == "*":
                for attr in dir(mod):
                    if not attr.startswith("_"):
                        env[attr] = _wrap_py_value(getattr(mod, attr))
            else:
                for name, alias in node.names:
                    if not hasattr(mod, name):
                        raise SEPLRuntimeError(
                            f"Python module '{node.module}' has no attribute '{name}'",
                            node.line
                        )
                    env[alias or name] = _wrap_py_value(getattr(mod, name))
        elif isinstance(node, FileWrite):
            path = self.eval(node.path, env)
            value = self.eval(node.value, env)
            try:
                with open(path, "w", encoding="utf-8", newline="") as f:
                    f.write(self._to_text(value))
            except OSError as e:
                raise SEPLRuntimeError(str(e), node.line)
        elif isinstance(node, FileAppend):
            path = self.eval(node.path, env)
            value = self.eval(node.value, env)
            try:
                with open(path, "a", encoding="utf-8", newline="") as f:
                    f.write(self._to_text(value))
            except OSError as e:
                raise SEPLRuntimeError(str(e), node.line)
        elif isinstance(node, Ask):
            self._perform_ask(node, env)
        elif isinstance(node, If):
            for cond, body in node.branches:
                if self._truthy(self.eval(cond, env)):
                    for n in body:
                        self.execute(n, env)
                    return
            if node.otherwise:
                for n in node.otherwise:
                    self.execute(n, env)
        elif isinstance(node, RepeatTimes):
            count = int(self.eval(node.count, env))
            for _ in range(count):
                try:
                    for n in node.body:
                        self.execute(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
        elif isinstance(node, RepeatWhile):
            while self._truthy(self.eval(node.condition, env)):
                try:
                    for n in node.body:
                        self.execute(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
        elif isinstance(node, RepeatUntil):
            while not self._truthy(self.eval(node.condition, env)):
                try:
                    for n in node.body:
                        self.execute(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
        elif isinstance(node, ForEach):
            coll = self.eval(node.collection, env)
            if isinstance(coll, dict):
                items = list(coll.keys())
            else:
                items = list(coll)
            for item in items:
                env[node.var] = item
                try:
                    for n in node.body:
                        self.execute(n, env)
                except SkipSignal:
                    continue
                except StopLoopSignal:
                    break
        elif isinstance(node, Skip):
            raise SkipSignal()
        elif isinstance(node, StopLoop):
            raise StopLoopSignal()
        elif isinstance(node, TaskDef):
            self.tasks[node.name] = node
        elif isinstance(node, Return):
            val = self.eval(node.value, env) if node.value else None
            raise ReturnSignal(val)
        elif isinstance(node, CallStatement):
            self.eval(node.call, env)
        elif isinstance(node, ListCreate):
            env[node.name] = []
        elif isinstance(node, DictCreate):
            env[node.name] = {}
        elif isinstance(node, ListAdd):
            val = self.eval(node.value, env)
            lst = self._resolve_container(node.list_var, env, node.line)
            if not isinstance(lst, list):
                raise SEPLRuntimeError(f"'{node.list_var}' is not a list", node.line)
            lst.append(val)
        elif isinstance(node, ListSetItem):
            lst = self._resolve_container(node.list_var, env, node.line)
            if not isinstance(lst, list):
                raise SEPLRuntimeError(f"'{node.list_var}' is not a list", node.line)
            pos = int(self.eval(node.index, env))
            if pos < 1 or pos > len(lst):
                raise SEPLRuntimeError(
                    f"Item {pos} does not exist in this list.", node.line
                )
            lst[pos - 1] = self.eval(node.value, env)
        elif isinstance(node, ListRemove):
            val = self.eval(node.value, env)
            lst = self._resolve_container(node.list_var, env, node.line)
            if val in lst:
                lst.remove(val)
        elif isinstance(node, ListClear):
            self._resolve_container(node.list_var, env, node.line).clear()
        elif isinstance(node, ListSort):
            lst = self._resolve_container(node.list_var, env, node.line)
            if isinstance(lst, list):
                try:
                    lst.sort(reverse=node.reverse)
                except TypeError:
                    lst.sort(key=str, reverse=node.reverse)
        elif isinstance(node, DictSet):
            key = self.eval(node.key, env)
            val = self.eval(node.value, env)
            d = self._resolve_container(node.dict_var, env, node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(f"'{node.dict_var}' is not a dictionary", node.line)
            d[key] = val
        elif isinstance(node, DictRemove):
            key = self.eval(node.key, env)
            d = self._resolve_container(node.dict_var, env, node.line)
            if isinstance(d, dict) and key in d:
                del d[key]
        elif isinstance(node, DictAddEntry):
            d = self._resolve_container(node.dict_var, env, node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(f"'{node.dict_var}' is not a dictionary", node.line)
            d[self.eval(node.key, env)] = self.eval(node.value, env)
        elif isinstance(node, Try):
            try:
                for n in node.body:
                    self.execute(n, env)
            except SEPLError as e:
                if node.handler_var:
                    env[node.handler_var] = str(e)
                for n in node.handler:
                    self.execute(n, env)
        elif isinstance(node, Raise):
            msg = self._to_text(self.eval(node.message, env))
            raise SEPLRaisedError(msg, node.line)
        elif isinstance(node, ClassDef):
            self.classes[node.name] = node
        elif isinstance(node, CreateObject):
            if node.class_name not in self.classes:
                raise SEPLRuntimeError(f"Class '{node.class_name}' not defined", node.line)
            cdef = self.classes[node.class_name]
            # FIX: inherit from parent if present
            if cdef.parent:
                self._resolve_inheritance(cdef)
            obj = SEPLObject(cdef)
            env[node.var_name] = obj
            if cdef.constructor and (node.args or node.kwargs):
                self._call_constructor(obj, node.args, node.kwargs, env, node.line)
        elif isinstance(node, AttributeAssign):
            obj = self.eval(node.obj, env)
            val = self.eval(node.value, env)
            if isinstance(obj, SEPLObject):
                obj.properties[node.attr] = val
            else:
                raise SEPLRuntimeError("Cannot set attribute on non-object", node.line)
        # GUI (wxPython backend, DPI aware)
        elif isinstance(node, CreateWindow):
            self._ensure_app(node.line)
            if node.is_dialog:
                frame = wx.Dialog(
                    None, title="SEPL",
                    style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER
                    | wx.TAB_TRAVERSAL
                )
            else:
                frame = wx.Frame(None, title="SEPL",
                                 style=wx.DEFAULT_FRAME_STYLE | wx.TAB_TRAVERSAL)
            frame.SetBackgroundColour(wx.Colour(240, 240, 240))
            frame.SetSizer(wx.BoxSizer(wx.VERTICAL))
            frame.Show(False)
            self.windows[node.name] = frame
            self.current_window_name = node.name

            def _tab_navigate(event, frame=frame):
                handled = False
                try:
                    if (event.GetKeyCode() == wx.WXK_TAB
                            and not event.ControlDown()
                            and not event.AltDown()):
                        focus = wx.Window.FindFocus()
                        is_editor = False
                        if focus is not None:
                            try:
                                import wx.stc as _stc
                                is_editor = isinstance(focus, _stc.StyledTextCtrl)
                            except Exception:
                                is_editor = False
                        if not is_editor:
                            handled = self._tab_move(
                                frame, focus, back=bool(event.ShiftDown()))
                except Exception:
                    handled = False
                if not handled:
                    try:
                        event.Skip()
                    except Exception:
                        pass

            frame.Bind(wx.EVT_CHAR_HOOK, _tab_navigate)

            def _on_user_close(event, frame=frame, interp=self):
                if getattr(interp, "_sepl_force_close", False):
                    interp._sepl_force_close = False
                    try:
                        event.Skip()
                    except Exception:
                        pass
                    return
                in_loop = False
                try:
                    state = _SEPL_EVLOOP_STATE
                    in_loop = frame in state["loops"] or (
                        getattr(interp, "_evloop_window", None) is frame)
                except Exception:
                    in_loop = False
                if in_loop:
                    try:
                        event.Skip()
                    except Exception:
                        pass
                    return
                try:
                    frame.Hide()
                    event.Veto()
                except Exception:
                    pass
            frame.Bind(wx.EVT_CLOSE, _on_user_close)
        elif isinstance(node, CloseWindow):
            if node.name not in self.windows:
                raise SEPLRuntimeError(f"Window '{node.name}' not found", node.line)
            win = self.windows[node.name]
            self._sepl_force_close = True
            if self._window_alive(win):
                self.windows[node.name].Close()
            self._sepl_force_close = False
            del self.windows[node.name]
            if self.current_window_name == node.name:
                self.current_window_name = None
            if getattr(self, "_evloop_window", None) is win:
                state = _SEPL_EVLOOP_STATE
                if state["loops"] and state["loops"][-1] is win:
                    outermost = (len(state["loops"]) == 1
                                 and state["owner"] is self)
                    self._destroy_other_windows(
                        win, own_only=not outermost,
                        keep=None if outermost else list(state["loops"]))
                elif not state["loops"]:
                    self._destroy_other_windows(win)
        elif isinstance(node, SetWindowProperty):
            win_name = node.window
            if win_name == "__current__":
                win_name = (self._current_window_name() or "mainWindow")
            win = self._find_window(win_name)
            if node.prop == "title":
                win.SetTitle(str(self.eval(node.value, env)))
            elif node.prop == "size":
                w, h = node.value
                wv = int(self.eval(w, env))
                hv = int(self.eval(h, env))
                win.SetClientSize(wv, hv)
            elif node.prop == "position":
                w, h = node.value
                wv = int(self.eval(w, env))
                hv = int(self.eval(h, env))
                win.Move(wv, hv)
            elif node.prop == "icon":
                path = str(self.eval(node.value, env))
                icon = wx.Icon()
                if os.path.exists(path):
                    icon = wx.Icon(path, wx.BITMAP_TYPE_ANY)
                try:
                    win.SetIcon(icon, "SEPL")
                except TypeError:
                    win.SetIcon(icon)
            elif node.prop == "fullscreen":
                win.ShowFullScreen(bool(self.eval(node.value, env)))
            elif node.prop == "resizable":
                on = bool(self.eval(node.value, env))
                style = win.GetWindowStyleFlag()
                bits = (wx.RESIZE_BORDER | wx.MAXIMIZE_BOX)
                if on:
                    win.SetWindowStyleFlag(style | bits)
                else:
                    win.SetWindowStyleFlag(style & ~bits)
            elif node.prop == "ontop":
                on = bool(self.eval(node.value, env))
                style = win.GetWindowStyleFlag()
                if on:
                    win.SetWindowStyleFlag(style | wx.STAY_ON_TOP)
                else:
                    win.SetWindowStyleFlag(style & ~wx.STAY_ON_TOP)
            elif node.prop == "opacity":
                pct = max(0, min(100, int(self.eval(node.value, env))))
                win.SetTransparent(int(255 * pct / 100))
            elif node.prop in ("minsize", "maxsize"):
                w, h = node.value
                wv = int(self.eval(w, env))
                hv = int(self.eval(h, env))
                if node.prop == "minsize":
                    cur_max = win.GetMaxSize()
                    win.SetSizeHints(wx.Size(wv, hv),
                                     wx.Size(cur_max.x, cur_max.y))
                else:
                    cur_min = win.GetMinSize()
                    win.SetSizeHints(wx.Size(cur_min.x, cur_min.y),
                                     wx.Size(wv, hv))
        elif isinstance(node, CenterWindow):
            self._find_window(node.name).Centre()
        elif isinstance(node, ShowWindow):
            wname = self._resolve_widget_name(node.name, env)
            if wname in self.windows and self._window_alive(self.windows[wname]):
                win = self.windows[wname]
                self._last_shown_window = wname
                if node.modal:
                    if not isinstance(win, wx.Dialog):
                        raise SEPLRuntimeError(
                            f"'{wname}' is not a dialog; create it with "
                            "'create a dialog called ...' to show it modally",
                            node.line
                        )
                    code = win.ShowModal()
                    codes = {int(wx.ID_OK): "ok",
                             int(wx.ID_CANCEL): "cancel",
                             int(wx.ID_YES): "yes",
                             int(wx.ID_NO): "no"}
                    self.modal_result = codes.get(int(code), "cancel")
                    if self._window_alive(win) \
                            and not win.IsBeingDeleted() \
                            and not getattr(self, "_close_was_vetoed", False):
                        if wname in self.windows:
                            del self.windows[wname]
                        if self.current_window_name == wname:
                            self.current_window_name = None
                        win.Destroy()
                else:
                    win.Show(True)
            elif wname in self.widgets:
                self._check_widget_window_alive(self.widgets[wname], wname,
                                                node.line)
                self.widgets[wname].Show(True)
                self._relayout_top(self.widgets[wname])
            else:
                lay = self.layouts.get(wname)
                if lay is None:
                    self._find_window(node.name).Show(True)
                else:
                    lay["container"].Show(True)
                    self._relayout_top(lay["container"])
        elif isinstance(node, HideControl):
            wname = self._resolve_widget_name(node.name, env)
            if wname in self.windows and self._window_alive(self.windows[wname]):
                self.windows[wname].Hide()
            elif wname in self.widgets:
                self._check_widget_window_alive(self.widgets[wname], wname,
                                                node.line)
                self.widgets[wname].Hide()
                self._relayout_top(self.widgets[wname])
            else:
                lay = self.layouts.get(wname)
                if lay is None:
                    raise SEPLRuntimeError(
                        f"Nothing called '{node.name}' to hide", node.line
                    )
                lay["container"].Hide()
                self._relayout_top(lay["container"])
        elif isinstance(node, FocusControl):
            wname = self._resolve_widget_name(node.name, env)
            if wname in self.windows and self._window_alive(self.windows[wname]):
                win = self.windows[wname]
                win.Raise()
                win.SetFocus()
            elif wname in self.widgets:
                self._check_widget_window_alive(self.widgets[wname], wname,
                                                node.line)
                self.widgets[wname].SetFocus()
            else:
                raise SEPLRuntimeError(
                    f"Nothing called '{node.name}' to focus", node.line
                )
        elif isinstance(node, DestroyControl):
            wname = self._resolve_widget_name(node.name, env)
            if wname in self.windows:
                raise SEPLRuntimeError(
                    f"'{wname}' is a window; use 'close the window {wname}'",
                    node.line
                )
            widget = self.widgets.get(wname)
            if widget is None:
                lay = self.layouts.get(wname)
                if lay is not None:
                    widget = lay.get("container")
                    self.layouts.pop(wname, None)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Nothing called '{node.name}' to destroy", node.line
                )
            self._check_widget_window_alive(widget, wname, node.line)
            self.widget_types.pop(wname, None)
            self.widgets.pop(wname, None)
            if isinstance(getattr(self, "editor_state", None), dict):
                self.editor_state.pop(wname, None)
            parent = widget.GetParent()
            widget.Destroy()
            if parent is not None:
                self._relayout_top(parent)
        elif isinstance(node, TimerAfter):
            self._ensure_app(node.line)
            dur = node.duration.value
            ms = int(self.eval(dur[1], env)) * int(dur[2])
            body, envc = node.body, env

            def _fire_after():
                try:
                    for n in body:
                        self.execute(n, envc)
                except Exception as exc:
                    self._handle_event_exception(exc)
            wx.CallLater(ms, _fire_after)
        elif isinstance(node, TimerEvery):
            app = self._ensure_app(node.line)
            dur = node.duration.value
            ms = int(self.eval(dur[1], env)) * int(dur[2])
            body, envc, name = node.body, env, node.name
            timer = wx.Timer(app)

            def _tick(event, body=body, envc=envc):
                try:
                    for n in body:
                        self.execute(n, envc)
                except Exception as exc:
                    self._handle_event_exception(exc)
            app.Bind(wx.EVT_TIMER, _tick, timer)
            timer.Start(ms, wx.TIMER_CONTINUOUS)
            if name:
                self.timers[name] = timer
        elif isinstance(node, StopTimer):
            timer = self.timers.pop(node.name, None)
            if timer is None:
                raise SEPLRuntimeError(
                    f"No timer called {node.name!r}", node.line)
            timer.Stop()
        elif isinstance(node, ShowMenuPopup):
            self._ensure_app(node.line)
            menu = self.menus.get(node.menu)
            if menu is None:
                raise SEPLRuntimeError(
                    f"No menu called {node.menu!r}", node.line)
            win = self._find_window(
                self._current_window_name() or "mainWindow")
            pos = wx.GetMousePosition()
            win.PopupMenu(menu, win.ScreenToClient(pos))
        elif isinstance(node, BusyCursor):
            self._ensure_app(node.line)
            if node.busy:
                wx.BeginBusyCursor()
            else:
                try:
                    if wx.IsBusy():
                        wx.EndBusyCursor()
                except Exception:
                    pass
        elif isinstance(node, CopyToClipboard):
            self._ensure_app(node.line)
            text_obj = wx.TextDataObject(str(self.eval(node.value, env)))
            clip = wx.Clipboard.Get()
            if clip.Open():
                clip.SetData(text_obj)
                clip.Close()
        elif isinstance(node, ListViewSetRow):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            row = int(self.eval(node.row, env)) - 1
            values = self.eval(node.values, env)
            if not isinstance(values, list):
                values = [values]
            if row < 0 or row >= widget.GetItemCount():
                raise SEPLRuntimeError(
                    f"Row {row + 1} does not exist in {node.target!r} "
                    f"({widget.GetItemCount()} rows)", node.line)
            for col, v in enumerate(values):
                widget.SetItem(row, col, self._to_text(v))
        elif isinstance(node, ListRemoveRow):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            row = int(self.eval(node.row, env)) - 1
            wtype = self.widget_types.get(cname)
            if wtype == "listview":
                if row < 0 or row >= widget.GetItemCount():
                    raise SEPLRuntimeError(
                        f"Row {row + 1} does not exist in {node.target!r}",
                        node.line)
                widget.DeleteItem(row)
            elif wtype in ("listbox", "dropdown"):
                if row < 0 or row >= widget.GetCount():
                    raise SEPLRuntimeError(
                        f"Row {row + 1} does not exist in {node.target!r}",
                        node.line)
                widget.Delete(row)
            else:
                raise SEPLRuntimeError(
                    f"{node.target!r} has no rows to remove", node.line)
        elif isinstance(node, ListInsertItem):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            val = self._to_text(self.eval(node.value, env))
            if self.widget_types.get(cname) in ("dropdown", "listbox"):
                pos = (int(self.eval(node.pos, env)) - 1
                       if node.pos is not None else widget.GetCount())
                widget.Insert(val, pos)
            else:
                raise SEPLRuntimeError(
                    f"{node.target!r} does not take single items",
                    node.line)
        elif isinstance(node, ListSortColumn):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None \
                    or self.widget_types.get(cname) != "listview":
                raise SEPLRuntimeError(
                    f"{node.target!r} is not a list view", node.line)
            col = int(self.eval(node.column, env)) - 1
            if col < 0 or col >= widget.GetColumnCount():
                raise SEPLRuntimeError(
                    f"No column {col + 1} in {node.target!r}", node.line)
            rows = []
            for i in range(widget.GetItemCount()):
                rows.append([widget.GetItemText(i, c)
                             for c in range(widget.GetColumnCount())])
            rows.sort(key=lambda r: r[col])
            widget.DeleteAllItems()
            for r in rows:
                widget.InsertItem(widget.GetItemCount(), r[0])
                for c in range(1, len(r)):
                    widget.SetItem(widget.GetItemCount() - 1, c, r[c])
        elif isinstance(node, MenuRemoveItem):
            if node.name not in self.menu_items:
                raise SEPLRuntimeError(
                    f"No menu item called {node.name!r}", node.line)
            item = self.menu_items.pop(node.name)
            menu_name = self.menu_item_menu.pop(node.name, None)
            self.menu_item_radio.pop(node.name, None)
            menu = self.menus.get(menu_name) if menu_name else None
            if menu is not None:
                menu.Remove(item)
        elif isinstance(node, SetScrollPos):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None and cname in self.layouts:
                widget = self.layouts[cname].get("container")
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            x = int(self.eval(node.x, env))
            y = int(self.eval(node.y, env))
            widget.Scroll(x, y)
        elif isinstance(node, ScaleImageWidget):
            cname = self._resolve_widget_name(node.name, env)
            widget = self.widgets.get(cname)
            if widget is None \
                    or self.widget_types.get(cname) != "image":
                raise SEPLRuntimeError(
                    f"{node.name!r} is not an image control", node.line)
            w = int(self.eval(node.w, env))
            h = int(self.eval(node.h, env))
            bmp = widget.GetBitmap()
            if not bmp.IsOk():
                raise SEPLRuntimeError(
                    f"'{node.name}' has no image to scale", node.line)
            img = bmp.ConvertToImage()
            widget.SetBitmap(wx.Bitmap(img.Scale(w, h,
                                                 wx.IMAGE_QUALITY_HIGH)))
            self._relayout_top(widget)
        elif isinstance(node, NavigateFocus):
            win = self._find_window(node.window)
            forward = getattr(wx.NavigationKeyEvent, "IsForward", True)
            if not node.forward:
                forward = getattr(wx.NavigationKeyEvent, "IsBackward", False)
            win.Navigate(forward)
        elif isinstance(node, WindowState):
            win = self._find_window(node.name)
            if node.action == "maximize":
                win.Maximize(True)
            elif node.action == "minimize":
                win.Iconize(True)
            else:
                win.Maximize(False)
                win.Iconize(False)
                win.Show(True)
        elif isinstance(node, RemoveTab):
            tab_name = self._resolve_new_name(node.name, env)
            nb_name = self._resolve_target_name(node.notebook, env)
            nb_entry = self.layouts.get(nb_name)
            nb = nb_entry["container"] if nb_entry else None
            if not isinstance(nb, wx.Notebook):
                raise SEPLRuntimeError(
                    f"'{nb_name}' is not a tab layout", node.line
                )
            page = self.layouts.get(tab_name, {}).get("container")
            idx = None
            for i in range(nb.GetPageCount()):
                if nb.GetPage(i) is page:
                    idx = i
                    break
            if idx is None:
                raise SEPLRuntimeError(
                    f"No tab called '{tab_name}' in '{nb_name}'", node.line
                )
            self._purge_dead_widgets()
            for wname, w in list(self.widgets.items()):
                if isinstance(w, wx.Window):
                    try:
                        p = w.GetParent()
                    except RuntimeError:
                        continue
                    while p is not None:
                        if p is page:
                            self.widgets.pop(wname, None)
                            self.widget_types.pop(wname, None)
                            self.editor_state.pop(wname, None)
                            break
                        try:
                            p = p.GetParent()
                        except RuntimeError:
                            break
            self.layouts.pop(tab_name, None)
            self._suppress_tab_events = True
            try:
                nb.DeletePage(idx)
            finally:
                self._suppress_tab_events = False
        elif isinstance(node, AddControl):
            new_name = self._resolve_new_name(node.name, env)
            target = self._resolve_target_name(node.window_or_layout, env)
            if target in self.layouts:
                container = self.layouts[target]["container"]
            elif target in self.windows:
                container = self.windows[target]
            elif target in self.widgets and self.widget_types.get(target) == "toolbar":
                container = self.widgets[target]
            else:
                raise SEPLRuntimeError(
                    f"No window or layout named '{target}'", node.line,
                    correction="Add the control to a created window or layout"
                )
            if self.widget_types.get(target) == "toolbar":
                if node.control_type == "separator":
                    container.AddSeparator()
                    container.Realize()
                else:
                    raise SEPLRuntimeError(
                        f"Use 'add a tool' to add items to toolbar '{target}'",
                        node.line
                    )
                return
            sizer = container.GetSizer()
            if sizer is None and node.control_type != "tab":
                raise SEPLRuntimeError(
                    f"Cannot add controls to '{target}'", node.line
                )
            plain = wx.LEFT | wx.RIGHT | wx.TOP | wx.BOTTOM
            expand = wx.EXPAND | plain
            if node.control_type == "heading":
                w = wx.StaticText(container, label=node.text)
                f = w.GetFont()
                f.MakeBold()
                w.SetFont(f)
                sizer.Add(w, 0, plain, 6)
            elif node.control_type == "textbox":
                w = wx.TextCtrl(container, style=wx.TE_PROCESS_ENTER)
                if not isinstance(sizer, wx.BoxSizer):
                    sizer.Add(w, 0, expand, 4)
                elif isinstance(sizer, wx.BoxSizer) and sizer.GetOrientation() == wx.VERTICAL:
                    sizer.Add(w, 0, expand, 4)
                else:
                    w.SetMinSize((120, -1))
                    sizer.Add(w, 1, expand, 4)
                    try:
                        best_h = w.GetBestSize().GetHeight()
                        text_h = w.GetTextExtent("Ag").GetHeight() + 10
                        line_h = max(20, int(min(v for v in (best_h, text_h)
                                                 if v and v > 0)))
                        w.SetMaxSize((-1, line_h))
                    except Exception:
                        pass
                self.widgets[new_name] = w
            elif node.control_type == "button":
                btn_id = wx.ID_ANY
                try:
                    top = container.GetTopLevelParent()
                    nl = (new_name or "").lower()
                    if isinstance(top, wx.Dialog):
                        if "cancel" in nl:
                            btn_id = wx.ID_CANCEL
                        elif "yes" in nl:
                            btn_id = wx.ID_YES
                        elif nl in ("no", "nobtn") or nl.endswith("nobtn"):
                            btn_id = wx.ID_NO
                        elif "ok" in nl or "apply" in nl:
                            btn_id = wx.ID_OK
                except Exception:
                    btn_id = wx.ID_ANY
                w = wx.Button(container, btn_id, label=new_name)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "label":
                w = wx.StaticText(container, label="")
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "image":
                if node.text:
                    bmp = self._load_image_bitmap(node.text, node.line)
                else:
                    bmp = wx.NullBitmap
                w = wx.StaticBitmap(container, bitmap=bmp)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
                self.widget_types[new_name] = "image"
                if node.text:
                    self.widget_paths[new_name] = node.text
            elif node.control_type == "textarea":
                w = wx.TextCtrl(container, style=wx.TE_MULTILINE, size=(-1, 120))
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "checkbox":
                w = wx.CheckBox(container, label=node.text or new_name)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "tristate":
                w = wx.CheckBox(container,
                                style=wx.CHK_3STATE
                                | wx.CHK_ALLOW_3RD_STATE_FOR_USER,
                                label=node.text or new_name)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "radiobutton":
                w = wx.RadioButton(container,
                                   label=node.text or new_name)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "datepicker":
                dp_cls = _find_wx_class("DatePickerCtrl")
                if dp_cls is not None:
                    w = dp_cls(container,
                               style=getattr(wx, "DP_DROPDOWN", 0)
                               | getattr(wx, "DP_SHOWCENTURY", 0))
                    date_fmt = _wx_date_format(
                        getattr(node, "date_format", None) or "YYYY-MM-DD")
                    w._sepl_date_format = date_fmt
                    try:
                        w.SetFormat(date_fmt)
                    except Exception:
                        pass
                    try:
                        w.SetValue(wx.DateTime.Now())
                    except Exception:
                        pass
                else:
                    # no DatePickerCtrl on this wx build: show a real
                    # calendar instead of falling back to an edit box
                    cal_cls = _find_wx_class("CalendarCtrl")
                    if cal_cls is not None:
                        adv = getattr(wx, "adv", None)
                        style = getattr(adv, "CAL_SHOW_HOLIDAYS", 0) if adv else 0
                        w = cal_cls(container, -1, wx.DateTime.Today(),
                                    style=style)
                        w._sepl_date_format = _wx_date_format(
                            getattr(node, "date_format", None) or "YYYY-MM-DD")
                        try:
                            _date_widget_set(w, wx.DateTime.Today())
                        except Exception:
                            pass
                    else:
                        w = wx.TextCtrl(container)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "timepicker":
                tp_cls = _find_wx_class("TimePickerCtrl")
                if tp_cls is not None:
                    w = tp_cls(container)
                    try:
                        w.SetValue(wx.DateTime.Now())
                    except Exception:
                        pass
                else:
                    w = wx.TextCtrl(container)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "calendar":
                cal_cls = _find_wx_class("CalendarCtrl")
                if cal_cls is None:
                    raise SEPLRuntimeError(
                        "The calendar widget needs wx.adv.CalendarCtrl, "
                        "which this wx build does not have", node.line)
                adv = getattr(wx, "adv", None)
                style = getattr(adv, "CAL_SHOW_HOLIDAYS", 0) if adv else 0
                w = cal_cls(container, -1, wx.DateTime.Today(), style=style)
                w._sepl_date_format = "%Y-%m-%d"
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "fontpicker":
                w = wx.FontPickerCtrl(container)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "colorpicker":
                w = wx.ColourPickerCtrl(container)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "dropdown":
                w = wx.ComboBox(container, style=wx.CB_READONLY)
                if not isinstance(sizer, wx.BoxSizer):
                    sizer.Add(w, 0, expand, 4)
                else:
                    sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "listbox":
                w = wx.ListBox(container, size=(220, 110))
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "slider":
                w = wx.Slider(container, value=0, minValue=0, maxValue=100,
                              style=wx.SL_HORIZONTAL)
                sizer.Add(w, 0, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "spinner":
                w = wx.SpinCtrl(container, -1, "", min=0, max=10, initial=0)
                sizer.Add(w, 0, plain, 4)
                self.widgets[new_name] = w
            elif node.control_type == "progressbar":
                w = wx.Gauge(container, range=100)
                sizer.Add(w, 0, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "listview":
                w = wx.ListCtrl(container, style=wx.LC_REPORT, size=(-1, 130))
                # autofit: on resize, scale every column relative to its
                # previous size so the columns always fill the control
                def _autofit_cols(event, w=w):
                    old = getattr(w, "_sepl_last_w", None)
                    new = w.GetClientSize().GetWidth()
                    w._sepl_last_w = new
                    if old and new and old != new:
                        scale = new / float(old)
                        for c in range(w.GetColumnCount()):
                            cw = w.GetColumnWidth(c)
                            w.SetColumnWidth(c, max(1, int(round(cw * scale))))
                    event.Skip()
                w.Bind(wx.EVT_SIZE, _autofit_cols)
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "codeeditor":
                try:
                    import wx.stc as stc
                except ImportError:
                    raise SEPLRuntimeError("wx.stc is not available", node.line)
                w = stc.StyledTextCtrl(container)
                w.SetWrapMode(0)
                w.SetTabWidth(4)
                w.SetUseTabs(False)
                self.editor_state[new_name] = {"theme": "light", "language": "sepl"}
                self._apply_editor_theme(w, "light", "sepl")
                w.SetMarginType(1, stc.STC_MARGIN_TEXT)
                w.SetMarginWidth(1, w.TextWidth(stc.STC_STYLE_LINENUMBER, "00000") + 12)
                import re as _re_mod
                _re_def = _re_mod.compile(
                    r"^([ \t]*)([a-zA-Z_][a-zA-Z0-9_]*)\s*=(?!=)")
                _re_call = _re_mod.compile(
                    r"\b([a-zA-Z_][a-zA-Z0-9_]*)\s*(?=\()")

                def _syntax_pass_range(first_line, last_line, w=w,
                                       re_def=_re_def, re_call=_re_call):
                    if last_line < first_line:
                        return
                    last_line = min(last_line, w.GetLineCount() - 1)
                    seg_start = w.PositionFromLine(first_line)
                    seg_end = w.GetLineEndPosition(last_line)
                    w.SetIndicatorCurrent(0)
                    w.IndicatorClearRange(seg_start, seg_end - seg_start)
                    w.SetIndicatorCurrent(1)
                    w.IndicatorClearRange(seg_start, seg_end - seg_start)
                    for ln in range(first_line, last_line + 1):
                        line_start = w.PositionFromLine(ln)
                        text = w.GetLine(ln)
                        for m in re_def.finditer(text):
                            w.SetIndicatorCurrent(0)
                            w.IndicatorFillRange(line_start + m.start(2),
                                                 len(m.group(2)))
                        for m in re_call.finditer(text):
                            w.SetIndicatorCurrent(1)
                            w.IndicatorFillRange(line_start + m.start(1),
                                                 len(m.group(1)))

                def _syntax_pass(w=w):
                    _syntax_pass_range(0, w.GetLineCount() - 1, w)

                gutter_cache = {}

                def _update_gutter(event, w=w, cache=gutter_cache):
                    first = w.GetFirstVisibleLine()
                    count = w.LinesOnScreen() + 1
                    for i in range(first, min(first + count, w.GetLineCount())):
                        s = "%05d" % (i + 1)
                        if cache.get(i) != s:
                            w.MarginSetText(i, s)
                            cache[i] = s
                    event.Skip()
                w.Bind(stc.EVT_STC_UPDATEUI, _update_gutter)
                w.IndicatorSetStyle(0, stc.STC_INDIC_TEXTFORE)
                w.IndicatorSetForeground(0, wx.Colour("#9CDCFE"))
                w.IndicatorSetStyle(1, stc.STC_INDIC_TEXTFORE)
                w.IndicatorSetForeground(1, wx.Colour("#a6e22e"))
                _syntax_pass()

                dirty_lines = {"first": -1, "last": -1}
                syntax_timer = wx.Timer(w)

                def _run_syntax_timer(event, d=dirty_lines):
                    f, l = d["first"], d["last"]
                    d["first"] = d["last"] = -1
                    if f >= 0:
                        _syntax_pass_range(f, l)

                w.Bind(wx.EVT_TIMER, _run_syntax_timer, syntax_timer)
                text_bits = (getattr(stc, 'STC_MOD_INSERTTEXT', 1)
                             | getattr(stc, 'SC_MOD_INSERTTEXT', 0)
                             | getattr(stc, 'STC_MOD_DELETETEXT', 2)
                             | getattr(stc, 'STC_MOD_INSERTCHECK', 65536)
                             | getattr(stc, 'STC_PERFORMED_UNDO', 32)
                             | getattr(stc, 'STC_PERFORMED_REDO', 64))

                def _syntax_watch(event, w=w, timer=syntax_timer,
                                  dirty=dirty_lines,
                                  cache=gutter_cache):
                    try:
                        mt = event.GetModificationType()
                    except Exception:
                        mt = 0
                    if mt & text_bits:
                        cache.clear()
                        fl = w.LineFromPosition(event.GetPosition())
                        ll = fl + max(0, event.GetLinesAdded())
                        if dirty["first"] < 0 or fl < dirty["first"]:
                            dirty["first"] = fl
                        if ll > dirty["last"]:
                            dirty["last"] = ll
                        timer.Stop()
                        timer.Start(300, wx.TIMER_ONE_SHOT)
                    event.Skip()
                w.Bind(stc.EVT_STC_MODIFIED, _syntax_watch)
                w.SetProperty("fold", "1")
                w.SetProperty("fold.compact", "0")
                w.SetMarginType(2, stc.STC_MARGIN_SYMBOL)
                w.SetMarginMask(2, stc.STC_MASK_FOLDERS)
                w.SetMarginWidth(2, 16)
                w.SetFoldFlags(16)
                w.MarkerDefine(stc.STC_MARKNUM_FOLDEROPEN, stc.STC_MARK_BOXMINUS,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDER, stc.STC_MARK_BOXPLUS,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDERSUB, stc.STC_MARK_VLINE,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDERTAIL, stc.STC_MARK_LCORNER,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDEREND, stc.STC_MARK_BOXPLUSCONNECTED,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDEROPENMID, stc.STC_MARK_BOXMINUSCONNECTED,
                               "white", "#808080")
                w.MarkerDefine(stc.STC_MARKNUM_FOLDERMIDTAIL, stc.STC_MARK_TCORNER,
                               "white", "#808080")
                def _on_fold_margin(event, w=w):
                    line = w.LineFromPosition(event.GetPosition())
                    if w.GetFoldLevel(line) & stc.STC_FOLDLEVELHEADERFLAG:
                        w.ToggleFold(line)
                    event.Skip()
                w.Bind(stc.EVT_STC_MARGINCLICK, _on_fold_margin)
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
                self.widget_types[new_name] = node.control_type
                parent_nb = container.GetParent()
                if isinstance(container, wx.Panel) and isinstance(parent_nb, wx.Notebook):
                    container.SetSize(parent_nb.GetClientSize())
                    container.Layout()
                self._relayout_top(container)
                return
            elif node.control_type == "markdownviewer":
                if not hasattr(wx, "html2") or not hasattr(wx.html2, "WebView"):
                    raise SEPLRuntimeError(
                        "Markdown viewer needs webkit2gtk on Linux "
                        "(apt install libwebkit2gtk); it is built in on Windows/macOS",
                        node.line
                    )
                w = wx.html2.WebView.New(container)
                w.SetPage("<html><body></body></html>", "")
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
                self.widget_types[new_name] = node.control_type
                parent_nb = container.GetParent()
                if isinstance(container, wx.Panel) and isinstance(parent_nb, wx.Notebook):
                    container.SetSize(parent_nb.GetClientSize())
                    container.Layout()
                self._relayout_top(container)
                return
            elif node.control_type == "webview":
                if not hasattr(wx, "html2") or not hasattr(wx.html2, "WebView"):
                    raise SEPLRuntimeError(
                        "WebView is not available in this environment", node.line,
                        correction="WebView needs webkit2gtk on Linux (apt install libwebkit2gtk)"
                    )
                w = wx.html2.WebView.New(container)
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
                self.widget_types[new_name] = node.control_type
                parent_nb = container.GetParent()
                if isinstance(container, wx.Panel) and isinstance(parent_nb, wx.Notebook):
                    container.SetSize(parent_nb.GetClientSize())
                    container.Layout()
                self._relayout_top(container)
                return
            elif node.control_type == "tree":
                w = wx.TreeCtrl(container,
                                style=wx.TR_HIDE_ROOT | wx.TR_HAS_BUTTONS | wx.TR_LINES_AT_ROOT,
                                size=(-1, 130))
                w.AddRoot("root")
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
            elif node.control_type == "canvas":
                w = wx.Panel(container, size=(400, 300),
                             style=wx.FULL_REPAINT_ON_RESIZE)
                w.SetBackgroundColour(wx.Colour(255, 255, 255))
                try:
                    w.SetBackgroundStyle(wx.BG_STYLE_PAINT)
                except Exception:
                    pass
                w._sepl_ops = []
                w._sepl_mouse = (0, 0)
                w.Bind(wx.EVT_PAINT,
                       lambda evt, p=w: _paint_canvas(p, evt))
                w.Bind(wx.EVT_ERASE_BACKGROUND, lambda evt: None)
                def _track_canvas_mouse(ev, p=w):
                    try:
                        pos = ev.GetPosition()
                        p._sepl_mouse = (pos.x, pos.y)
                    except Exception:
                        pass
                w.Bind(wx.EVT_MOTION, _track_canvas_mouse)
                def _track_canvas_down(ev, p=w):
                    _track_canvas_mouse(ev, p)
                    p.SetFocus()

                w.Bind(wx.EVT_LEFT_DOWN, _track_canvas_down)
                w.Bind(wx.EVT_LEFT_UP, _track_canvas_mouse)

                def _track_canvas_key(ev, p=w):
                    try:
                        p._sepl_key = int(ev.GetKeyCode())
                        p._sepl_shift = bool(ev.ShiftDown())
                    except Exception:
                        pass
                w.Bind(wx.EVT_KEY_DOWN, _track_canvas_key)
                sizer.Add(w, 1, expand, 4)
                self.widgets[new_name] = w
                self.widget_types[new_name] = "canvas"
            elif node.control_type == "separator":
                w = wx.StaticLine(container)
                sizer.Add(w, 0, expand, 8)
            elif node.control_type == "tab":
                if not isinstance(container, wx.Notebook):
                    raise SEPLRuntimeError(
                        f"'{target}' is not a tab layout", node.line
                    )
                if new_name in self.layouts:
                    raise SEPLRuntimeError(
                        f"A tab called '{new_name}' already exists "
                        f"in '{target}'. Use a new name.", node.line
                    )
                page = wx.Panel(container)
                page.SetSizer(wx.BoxSizer(wx.VERTICAL))
                container.AddPage(page, node.text or new_name)
                self.layouts[new_name] = {"container": page, "sizer": page.GetSizer()}
            else:
                raise SEPLRuntimeError(
                    f"Unknown control type '{node.control_type}'", node.line
                )
            if new_name and node.control_type != "tab":
                self.widget_types[new_name] = node.control_type
            if node.align and sizer is not None and sizer.GetChildren():
                sitem = sizer.GetItem(len(sizer.GetChildren()) - 1)
                a = node.align
                vertical = (isinstance(sizer, wx.BoxSizer)
                            and sizer.GetOrientation() == wx.VERTICAL)
                hflags = {"left": wx.ALIGN_LEFT,
                          "right": wx.ALIGN_RIGHT,
                          "center": wx.ALIGN_CENTER_HORIZONTAL}
                vflags = {"top": wx.ALIGN_TOP,
                          "bottom": wx.ALIGN_BOTTOM}
                if a in hflags:
                    if not vertical:
                        sitem.SetProportion(1)
                    sitem.SetFlag((sitem.GetFlag()
                                   & ~(wx.ALIGN_MASK | wx.EXPAND))
                                  | hflags[a])
                elif a in vflags:
                    if vertical:
                        sitem.SetProportion(1)
                    sitem.SetFlag((sitem.GetFlag()
                                   & ~(wx.ALIGN_MASK | wx.EXPAND))
                                  | vflags[a])
            if isinstance(container, wx.Panel) and container.GetSizer() is not None:
                parent_nb = container.GetParent()
                if isinstance(parent_nb, wx.Notebook):
                    container.SetSize(parent_nb.GetClientSize())
                container.Layout()
            self._relayout_top(container)
        elif isinstance(node, SetControlProperty):
            if node.prop in ("checked", "enabled", "text", "caption",
                             "label", "tooltip", "icon", "value"):
                mname = node.control
                if mname not in self.menu_items and mname in env:
                    cand = env.get(mname)
                    if isinstance(cand, str) and cand in self.menu_items:
                        mname = cand
                if mname in self.menu_items:
                    item = self.menu_items[mname]
                    val = self.eval(node.value, env)
                    if node.prop in ("checked", "value"):
                        item.Check(bool(val))
                    elif node.prop == "enabled":
                        item.Enable(bool(val))
                    elif node.prop in ("text", "caption", "label"):
                        item.SetItemLabel(str(val))
                    elif node.prop == "tooltip":
                        try:
                            item.SetToolTip(str(val))
                        except Exception:
                            pass
                    elif node.prop == "icon":
                        path = str(val)
                        if os.path.exists(path):
                            item.SetBitmap(wx.Bitmap(path,
                                                     wx.BITMAP_TYPE_ANY))
                    else:
                        raise SEPLRuntimeError(
                            f"Unknown menu item property: {node.prop}",
                            node.line)
                    return
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                lay = self.layouts.get(node.control) or self.layouts.get(cname)
                if lay is not None:
                    widget = lay["container"]
            if widget is None and node.prop == "title":
                try:
                    win = self._find_window(cname)
                except Exception:
                    win = None
                if win is not None:
                    win.SetTitle(str(self.eval(node.value, env)))
                    return
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.control}' not found", node.line)
            self._check_widget_window_alive(widget, node.control, node.line)
            wtype = self.widget_types.get(cname, "")
            val = self.eval(node.value, env)
            if node.prop in ("text", "caption", "label"):
                if wtype == "markdownviewer":
                    html = self._markdown_to_html(str(val))
                    widget.SetPage(html, "")
                    return
                if wtype == "webview":
                    page_val = str(val)
                    if page_val.startswith("http://") or page_val.startswith("https://"):
                        widget.LoadURL(page_val)
                    else:
                        widget.SetPage(page_val, "")
                    return
                if wtype in ("textbox", "textarea", "dropdown",
                             "codeeditor", "markdowneditor"):
                    widget.SetValue(str(val))
                    if node.align:
                        self._apply_text_alignment(widget, wtype,
                                                   node.align, node.line)
                elif wtype == "statusbar":
                    if node.align:
                        raise SEPLRuntimeError(
                            f"Cannot align text on '{node.control}'",
                            node.line)
                    widget.SetStatusText(str(val))
                elif wtype in ("label", "button"):
                    if node.align:
                        raise SEPLRuntimeError(
                            f"Cannot align text on '{node.control}'",
                            node.line)
                    widget.SetLabel(str(val))
                elif wtype in ("checkbox", "tristate", "radiobutton"):
                    if node.align:
                        raise SEPLRuntimeError(
                            f"Cannot align text on '{node.control}'",
                            node.line)
                    widget.SetLabel(str(val))
                else:
                    raise SEPLRuntimeError(
                        f"Cannot set text on '{node.control}'", node.line
                    )
            elif node.prop == "text-alignment":
                if wtype not in ("textbox", "textarea"):
                    raise SEPLRuntimeError(
                        f"Cannot align text on '{node.control}'",
                        node.line,
                        correction="Alignment works on text boxes and "
                                   "text areas")
                self._apply_text_alignment(widget, wtype,
                                           node.align or str(val).lower(),
                                           node.line)
            elif node.prop == "image":
                if wtype != "image":
                    raise SEPLRuntimeError(
                        f"'{node.control}' is not an image control", node.line
                    )
                path = self._to_text(val)
                bmp = self._load_image_bitmap(path, node.line)
                widget.SetBitmap(bmp)
                self.widget_paths[cname] = path
                self._relayout_top(widget)
            elif node.prop == "value":
                if wtype == "tristate":
                    txt = str(val).lower()
                    if txt in ("unknown", "undetermined", "maybe"):
                        widget.Set3StateValue(wx.CHK_UNDETERMINED)
                    else:
                        widget.SetValue(bool(val))
                elif wtype == "radiobutton":
                    widget.SetValue(bool(val))
                elif wtype == "datepicker":
                    txt = str(val)
                    if isinstance(widget, wx.TextCtrl):
                        widget.SetValue(txt)
                    else:
                        fmt = getattr(widget, "_sepl_date_format",
                                      "%Y-%m-%d")
                        d = wx.DateTime()
                        parsed = False
                        if txt:
                            parsed = bool(d.ParseFormat(txt, fmt))
                            if not parsed and fmt != "%Y-%m-%d":
                                d = wx.DateTime()
                                parsed = bool(d.ParseFormat(txt, "%Y-%m-%d"))
                        if parsed:
                            _date_widget_set(widget, d)
                        else:
                            _date_widget_set(widget, wx.DateTime.Today())
                elif wtype == "timepicker":
                    txt = str(val)
                    if isinstance(widget, wx.TextCtrl):
                        widget.SetValue(txt)
                    else:
                        d = wx.DateTime()
                        parsed = bool(d.ParseFormat(txt, "%H:%M")) if txt else False
                        if not parsed and txt:
                            d = wx.DateTime()
                            parsed = bool(d.ParseFormat(txt, "%H:%M:%S"))
                        if parsed:
                            widget.SetValue(d)
                        else:
                            widget.SetValue(wx.DateTime.Now())
                elif wtype == "calendar":
                    txt = str(val)
                    d = wx.DateTime()
                    if txt and d.ParseFormat(txt, "%Y-%m-%d"):
                        _date_widget_set(widget, d)
                    else:
                        _date_widget_set(widget, wx.DateTime.Today())
                elif wtype == "fontpicker":
                    f = wx.Font(int(val)) if str(val).isdigit() \
                        else wx.FFont(int(val) if val else 12,
                                      wx.FONTFAMILY_DEFAULT)
                    widget.SetSelectedFont(f)
                elif wtype == "colorpicker":
                    txt = str(val).lstrip("#")
                    if len(txt) == 6:
                        widget.SetColour(wx.Colour(int(txt[0:2], 16),
                                                   int(txt[2:4], 16),
                                                   int(txt[4:6], 16)))
                    else:
                        widget.SetColour(wx.Colour(txt))
                elif wtype == "checkbox":
                    widget.SetValue(bool(val))
                elif wtype in ("slider", "spinner", "progressbar"):
                    widget.SetValue(int(val))
                elif wtype == "dropdown":
                    widget.SetValue(str(val))
                elif wtype == "notebook":
                    widget.SetSelection(int(val) - 1)
                    page_now = widget.GetCurrentPage()
                    if page_now is not None:
                        page_now.Layout()
                elif wtype == "listbox":
                    wanted = self._to_text(val)
                    items = widget.GetItems()
                    if wanted in items:
                        widget.SetSelection(items.index(wanted))
                    else:
                        widget.SetSelection(wx.NOT_FOUND)
                elif wtype == "listview":
                    row = int(val) - 1
                    if row < 0 or row >= widget.GetItemCount():
                        raise SEPLRuntimeError(
                            f"Row {row + 1} does not exist in "
                            f"'{node.control}' "
                            f"({widget.GetItemCount()} rows)", node.line)
                    widget.SetItemState(row, wx.LIST_STATE_SELECTED,
                                        wx.LIST_STATE_SELECTED)
                else:
                    raise SEPLRuntimeError(
                        f"Cannot set a value on '{node.control}'", node.line
                    )
            elif node.prop == "tooltip":
                if wtype == "tool":
                    tb = widget.GetToolBar()
                    if tb is not None:
                        tb.SetToolLongHelp(widget.GetId(), str(val))
                        tb.SetToolShortHelp(widget.GetId(), str(val))
                else:
                    widget.SetToolTip(str(val))
            elif node.prop == "fieldwidths":
                if wtype != "statusbar":
                    raise SEPLRuntimeError(
                        f"{node.control} is not a statusbar", node.line)
                widths = [int(x) for x in (val if isinstance(val, list)
                                           else [])]
                if len(widths) == widget.GetFieldsCount():
                    widget.SetStatusWidths(widths)
                else:
                    raise SEPLRuntimeError(
                        f"The statusbar has {widget.GetFieldsCount()} "
                        f"fields, got {len(widths)} widths", node.line)
            elif node.prop == "enabled":
                widget.Enable(bool(val))
            elif node.prop == "editable":
                widget.SetEditable(bool(val))
            elif node.prop == "theme":
                tname = self._resolve_widget_name(node.control, env)
                name_l = str(val).lower()
                if name_l not in EDITOR_THEMES:
                    raise SEPLRuntimeError(
                        f"Unknown theme '{val}'", node.line,
                        correction="Use light, dark, monokai or qbasic"
                    )
                state = self.editor_state.setdefault(tname, {})
                state["theme"] = name_l
                self._apply_editor_theme(widget, name_l,
                                         state.get("language"),
                                         state.get("font_name"),
                                         state.get("font_size"))
            elif node.prop == "language":
                lname = self._resolve_widget_name(node.control, env)
                import wx.stc as stc
                lexers = {
                    "plaintext": stc.STC_LEX_NULL,
                    "text": stc.STC_LEX_NULL,
                    "none": stc.STC_LEX_NULL,
                    "python": stc.STC_LEX_PYTHON,
                    "sepl": stc.STC_LEX_PYTHON,
                    "markdown": stc.STC_LEX_MARKDOWN,
                    "md": stc.STC_LEX_MARKDOWN,
                }
                lang_l = str(val).lower()
                if lang_l not in lexers:
                    raise SEPLRuntimeError(
                        f"Unknown language '{val}'", node.line,
                        correction="Use plaintext, python, sepl or markdown"
                    )
                state = self.editor_state.setdefault(lname, {})
                state["language"] = lang_l
                widget.SetProperty("fold", "1")
                widget.SetProperty("fold.compact", "0")
                self._apply_editor_theme(widget, state.get("theme", "light"), lang_l,
                                         state.get("font_name"),
                                         state.get("font_size"))
            elif node.prop == "title" and wtype == "notebook":
                widget.SetPageText(widget.GetSelection(), str(val))
            elif node.prop == "items":
                if isinstance(val, list):
                    items = [self._to_text(v) for v in val]
                else:
                    items = [self._to_text(val)]
                if wtype in ("dropdown", "listbox"):
                    widget.Set(items)
                else:
                    raise SEPLRuntimeError(
                        f"Cannot set items on '{node.control}'", node.line
                    )
            elif node.prop == "gridlines":
                if wtype != "listview":
                    raise SEPLRuntimeError(
                        f"'{node.control}' is not a list view", node.line,
                        correction="Grid lines can only be set on a list view"
                    )
                flags = wx.LC_HRULES | wx.LC_VRULES
                style = widget.GetWindowStyleFlag()
                if bool(val):
                    widget.SetWindowStyleFlag(style | flags)
                else:
                    widget.SetWindowStyleFlag(style & ~flags)
                widget.Refresh()
            elif node.prop == "width":
                wid = int(val)
                mn = widget.GetMinSize()
                mx = widget.GetMaxSize()
                widget.SetMinSize((wid, mn.y))
                widget.SetMaxSize((wid, mx.y))
                self._relayout_top(widget)
            elif node.prop == "height":
                hid = int(val)
                mn = widget.GetMinSize()
                mx = widget.GetMaxSize()
                widget.SetMinSize((mn.x, hid))
                widget.SetMaxSize((mx.x, hid))
                self._relayout_top(widget)
            else:
                raise SEPLRuntimeError(
                    f"Unknown property '{node.prop}'", node.line
                )
        elif isinstance(node, DrawOn):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None or self.widget_types.get(cname) != "canvas":
                raise SEPLRuntimeError(
                    f"Canvas {node.target!r} not found — "
                    f"add a canvas called {node.target} first",
                    node.line)
            if node.kind == "clear":
                widget._sepl_ops = []
                widget.Refresh()
                return
            params = {k: self.eval(v, env)
                      for k, v in node.params.items()}
            params["kind"] = node.kind
            if node.color is not None:
                params["color"] = self.eval(node.color, env)
            else:
                params["color"] = "black"
            params["filled"] = bool(node.filled)
            widget._sepl_ops.append(params)
            widget.Refresh()

        elif isinstance(node, SetStatusField):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None or self.widget_types.get(cname) != "statusbar":
                raise SEPLRuntimeError(
                    f"Statusbar '{node.control}' not found", node.line)
            field = int(node.field) - 1
            count = widget.GetFieldsCount()
            if count < 1:
                # a statusbar with no fields yet: give it one
                widget.SetFieldsCount(1)
                count = 1
            if field < 0:
                raise SEPLRuntimeError(
                    f"Field {node.field} does not exist on '{node.control}'",
                    node.line,
                    correction="Fields start at 1")
            if field >= count:
                # grow the statusbar to fit the field that was named
                widget.SetFieldsCount(field + 1)
                widget.SetStatusWidths(
                    [-1] + [170] * (field))
            widget.SetStatusText(str(self.eval(node.value, env)), field)
        elif isinstance(node, EditorEditOp):
            wname = self._resolve_widget_name(node.widget, env)
            widget = self.widgets.get(wname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control '{node.widget}' not found", node.line)
            op = node.op
            if op == "selectall":
                widget.SelectAll()
            else:
                method = getattr(widget, op[0].upper() + op[1:], None)
                if method is None:
                    raise SEPLRuntimeError(
                        f"'{node.widget}' does not support {op}",
                        node.line)
                method()
        elif isinstance(node, EditorSelectRange):
            wname = self._resolve_widget_name(node.widget, env)
            widget = self.widgets.get(wname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control '{node.widget}' not found", node.line)
            start = int(self.eval(node.start, env))
            end = int(self.eval(node.end, env))
            lo = max(0, min(start, end) - 1)
            hi = max(start, end)
            try:
                widget.SetFocus()
                widget.SetSelection(lo, hi)
                if hasattr(widget, "EnsureCaretVisible"):
                    widget.EnsureCaretVisible()
            except Exception:
                raise SEPLRuntimeError(
                    f"'{node.widget}' cannot select text ranges", node.line)
        elif isinstance(node, WhenClicked):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.control}' not found", node.line)
            self._bind_control_event(widget, self.widget_types.get(cname, ""),
                                     "clicked", node, env, node.line, node.control)
        elif isinstance(node, WhenEntered):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.control}' not found", node.line)
            self._bind_control_event(widget, self.widget_types.get(cname, ""),
                                     "entered", node, env, node.line, node.control)
        elif isinstance(node, WhenChanged):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.control}' not found", node.line)
            self._bind_control_event(widget, self.widget_types.get(cname, ""),
                                     "changed", node, env, node.line, node.control)
        elif isinstance(node, WhenDropped):
            self._ensure_app(node.line)
            wname = self._resolve_widget_name(node.widget, env)
            target = self.widgets.get(wname)
            if target is None:
                target = self.windows.get(wname)
            if target is None:
                raise SEPLRuntimeError(
                    f"Control {node.widget!r} not found", node.line)

            class _FileDrop(wx.FileDropTarget):
                def __init__(self, interp, body, envc):
                    wx.FileDropTarget.__init__(self)
                    self.interp, self.body, self.envc = interp, body, envc

                def OnDropFiles(self, x, y, filenames):
                    self.interp.dropped_files = list(filenames)
                    try:
                        for n in self.body:
                            self.interp.execute(n, self.envc)
                    except Exception as exc:
                        self.interp._handle_event_exception(exc)
                    return True
            target.SetDropTarget(_FileDrop(self, node.body, env))
        elif isinstance(node, BindEvent) and node.event == "idle":
            win = self._find_window(
                self._current_window_name() or "mainWindow")

            def idle_handler(event, node=node, env=env):
                try:
                    for n in node.body:
                        self.execute(n, env)
                except Exception as exc:
                    self._handle_event_exception(exc)
                try:
                    event.Skip()
                except Exception:
                    pass
            win.Bind(wx.EVT_IDLE, idle_handler)
        elif isinstance(node, BindEvent):
            wname = self._resolve_widget_name(node.widget, env)
            widget = self.widgets.get(wname)
            wtype = self.widget_types.get(wname, "")
            if widget is None and (node.widget in self.windows or wname in self.windows):
                widget = self.windows.get(wname) or self.windows[node.widget]
                wtype = "window"
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.widget}' not found", node.line)
            self._bind_control_event(widget, wtype, node.event, node, env, node.line,
                                     node.widget)
        elif isinstance(node, CreateLayout):
            if node.parent and node.parent in self.layouts:
                parent_entry = self.layouts[node.parent]
                if parent_entry["sizer"] is None:
                    raise SEPLRuntimeError(
                        f"Cannot nest a layout in tab layout '{node.parent}'; add a tab first",
                        node.line
                    )
                owner = parent_entry["container"]
                base = parent_entry["sizer"]
            else:
                owner = self._find_window((self._current_window_name() or "mainWindow"))
                base = owner.GetSizer()
                if base is None:
                    base = wx.BoxSizer(wx.VERTICAL)
                    owner.SetSizer(base)
            if node.layout_type == "tab":
                container = wx.Notebook(owner)
                container.SetBackgroundColour(wx.Colour(240, 240, 240))
                self.widgets[node.name] = container
                self.widget_types[node.name] = "notebook"
                self.layouts[node.name] = {"container": container, "sizer": None}
            else:
                if node.layout_type == "scrollable":
                    container = wx.ScrolledWindow(owner)
                    container.SetScrollRate(10, 10)
                else:
                    container = wx.Panel(owner)
                container.SetBackgroundColour(wx.Colour(240, 240, 240))
                if node.layout_type in ("vertical", "scrollable"):
                    sizer = wx.BoxSizer(wx.VERTICAL)
                elif node.layout_type == "horizontal":
                    sizer = wx.BoxSizer(wx.HORIZONTAL)
                else:
                    sizer = wx.FlexGridSizer(0, 2, 4, 4)
                    sizer.AddGrowableCol(1)
                container.SetSizer(sizer)
                self.layouts[node.name] = {"container": container, "sizer": sizer}
                if node.layout_type == "tab" or not node.parent:
                    base.Add(container, 1, wx.EXPAND | wx.ALL, 4)
                else:
                    proportion = 1
                    if node.layout_type == "horizontal":
                        proportion = 0
                    if node.parent in self.layouts:
                        pcont = self.layouts[node.parent]["container"]
                        if (isinstance(pcont, wx.Panel)
                                and isinstance(pcont.GetParent(), wx.Notebook)):
                            proportion = 1 if node.layout_type != "horizontal" else 0
                    else:
                        proportion = 1 if node.layout_type != "horizontal" else 0
                    base.Add(container, proportion, wx.EXPAND | wx.ALL, 4)
            if node.layout_type == "tab":
                base.Add(container, 1, wx.EXPAND | wx.ALL, 4)
            self._relayout_top(container)
        elif isinstance(node, AddToLayout):
            entry = self.layouts.get(node.layout)
            widget = self.widgets.get(node.item)
            if entry is None or widget is None:
                raise SEPLRuntimeError(
                    f"Cannot add '{node.item}' to layout '{node.layout}'", node.line
                )
            widget.Reparent(entry["container"])
            entry["sizer"].Add(widget, 0, wx.LEFT | wx.RIGHT | wx.TOP | wx.BOTTOM, 4)
            self._relayout_top(widget)
        elif isinstance(node, SetWindowLayout):
            win = self._find_window(node.window)
            entry = self.layouts.get(node.layout)
            if entry is not None:
                container = entry["container"]
                if container.GetParent() is not win:
                    container.Reparent(win)
                win.GetSizer().Add(container, 1, wx.EXPAND | wx.ALL, 4)
                self._relayout_top(container)
        elif isinstance(node, RunEventLoop):
            app = self._ensure_app(node.line)
            win_name = (node.name or getattr(self, "_last_shown_window", None)
                        or (self._current_window_name() or "mainWindow"))
            win = self._find_window(win_name)
            win.Show(True)
            state_owner = _SEPL_EVLOOP_STATE["owner"]
            if state_owner is not None:
                # An event loop is already running (this or another
                # interpreter). This window is serviced by that loop; on
                # close, clean up only this loop's own windows and never
                # touch the windows of the outer program or other loops.
                # Phoenix often fails to deliver EVT_WINDOW_DESTROY for a
                # window bound on itself, so this path must not rely on the
                # destroy event alone: a watchdog timer (timers always fire)
                # checks liveness via GetHandle(), which raises once the
                # underlying C++ window is gone.
                keep = list(_SEPL_EVLOOP_STATE["loops"])
                main_win_id = win.GetId()
                wname = win.GetName() or win_name

                def _on_child_destroy(event, main_win=win, interp=self,
                                      keep=keep, main_win_id=main_win_id,
                                      wname=wname):
                    try:
                        eobj = event.GetEventObject()
                        mine = (eobj is main_win
                                or (eobj is not None
                                    and eobj.GetId() == main_win_id))
                    except Exception:
                        mine = True
                    if mine:
                        self._dbg_teardown(f"sub window '{wname}' destroyed; cleaning up its own windows")
                        try:
                            wx.CallAfter(interp._destroy_other_windows,
                                         main_win, own_only=True, keep=keep)
                        except Exception:
                            interp._destroy_other_windows(main_win,
                                                          own_only=True,
                                                          keep=keep)
                    try:
                        event.Skip()
                    except Exception:
                        pass

                child_watchdog = wx.Timer(app)

                def _on_child_watchdog_tick(event, main_win=win, interp=self,
                                            keep=keep, wname=wname,
                                            timer=child_watchdog):
                    try:
                        if not interp._window_alive(main_win):
                            try:
                                timer.Stop()
                            except Exception:
                                pass
                            interp._dbg_teardown(f"sub window '{wname}' gone (watchdog); cleaning up its own windows")
                            try:
                                wx.CallAfter(interp._destroy_other_windows,
                                             main_win, own_only=True,
                                             keep=keep)
                            except Exception:
                                interp._destroy_other_windows(main_win,
                                                              own_only=True,
                                                              keep=keep)
                    except Exception:
                        pass

                win.Bind(wx.EVT_WINDOW_DESTROY, _on_child_destroy)
                app.Bind(wx.EVT_TIMER, _on_child_watchdog_tick, child_watchdog)
                child_watchdog.Start(400, wx.TIMER_CONTINUOUS)
                self._dbg_teardown(f"nested event loop for '{win.GetName() or win_name}' shares the running loop (non-blocking)")
                return
            self._evloop_window = win
            _SEPL_EVLOOP_STATE["owner"] = self
            _SEPL_EVLOOP_STATE["loops"].append(win)
            wname = win.GetName() or win_name
            self._dbg_teardown(f"event loop for '{wname}' owns the loop (blocking)")
            try:
                main_win_id = win.GetId()

                def _on_evloop_destroy(event, main_win=win, interp=self,
                                       app=app, main_win_id=main_win_id):
                    try:
                        eobj = event.GetEventObject()
                        mine = (eobj is main_win
                                or (eobj is not None
                                    and eobj.GetId() == main_win_id))
                    except Exception:
                        mine = True
                    if mine:
                        self._dbg_teardown("main window of the event loop destroyed; exiting loop")
                        try:
                            wx.CallAfter(interp._destroy_other_windows, main_win)
                        except Exception:
                            interp._destroy_other_windows(main_win)
                        try:
                            wx.CallAfter(app.ExitMainLoop)
                        except Exception:
                            app.ExitMainLoop()
                    try:
                        event.Skip()
                    except Exception:
                        pass

                win.Bind(wx.EVT_WINDOW_DESTROY, _on_evloop_destroy)
                watchdog = wx.Timer(app)

                def _watchdog_tick(event, main_win=win, app=app,
                                   timer=watchdog, interp=self):
                    try:
                        if not interp._window_alive(main_win):
                            try:
                                timer.Stop()
                            except Exception:
                                pass
                            interp._dbg_teardown("main window of the event loop gone (watchdog); exiting loop")
                            interp._destroy_other_windows(main_win)
                            app.ExitMainLoop()
                    except Exception:
                        pass

                app.Bind(wx.EVT_TIMER, _watchdog_tick, watchdog)
                watchdog.Start(400, wx.TIMER_CONTINUOUS)
                app.MainLoop()
                try:
                    watchdog.Stop()
                except Exception:
                    pass
                try:
                    loop_wins = set(_SEPL_EVLOOP_STATE["loops"])
                    pending = [w for w in wx.GetTopLevelWindows()
                               if w is not win and w not in loop_wins]
                    for w in pending:
                        try:
                            w.Destroy()
                        except Exception:
                            pass
                except Exception:
                    pass
            finally:
                if win in _SEPL_EVLOOP_STATE["loops"]:
                    _SEPL_EVLOOP_STATE["loops"].remove(win)
                if (not _SEPL_EVLOOP_STATE["loops"]
                        and _SEPL_EVLOOP_STATE["owner"] is self):
                    _SEPL_EVLOOP_STATE["owner"] = None
        elif isinstance(node, CreateStatusbar):
            self._ensure_app(node.line)
            win_name = node.window or (self._current_window_name() or "mainWindow")
            win = self._find_window(win_name)
            fields = max(1, int(getattr(node, "fields", 1) or 1))
            statusbar = win.CreateStatusBar(fields)
            if fields > 1:
                statusbar.SetStatusWidths([-1] + [170] * (fields - 1))
            self.widgets[node.name] = statusbar
            self.widget_types[node.name] = "statusbar"
        elif isinstance(node, CreateToolbar):
            self._ensure_app(node.line)
            win_name = node.window or (self._current_window_name() or "mainWindow")
            win = self._find_window(win_name)
            toolbar = win.CreateToolBar(wx.TB_HORIZONTAL | wx.TB_FLAT | wx.TB_TEXT)
            self.widgets[node.name] = toolbar
            self.widget_types[node.name] = "toolbar"
        elif isinstance(node, AddTool):
            self._ensure_app(node.line)
            tbname = self._resolve_widget_name(node.toolbar, env)
            toolbar = self.widgets.get(tbname)
            if toolbar is None or self.widget_types.get(tbname) != "toolbar":
                raise SEPLRuntimeError(f"Toolbar '{node.toolbar}' not found", node.line)
            label = node.label or node.name
            tooltip = label + (" [" + node.shortcut + "]" if node.shortcut else "")
            bitmap = self._resolve_bitmap(node.icon, node.line)
            tool_item = toolbar.AddTool(-1, label, bitmap, tooltip)
            def tool_handler(event, node=node, env=env):
                try:
                    for n in node.body:
                        self.execute(n, env)
                except Exception as exc:
                    self._handle_event_exception(exc)
            toolbar.Bind(wx.EVT_TOOL, tool_handler, tool_item)
            self.widgets[node.name] = tool_item
            self.widget_types[node.name] = "tool"
            toolbar.Realize()
        elif isinstance(node, ListAddColumn):
            tname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(tname)
            if widget is None or self.widget_types.get(tname) != "listview":
                raise SEPLRuntimeError(f"List view '{node.target}' not found", node.line)
            width = 140
            if node.width is not None:
                width = int(self.eval(node.width, env))
            widget.InsertColumn(widget.GetColumnCount(), node.label, width=width)
        elif isinstance(node, ListSetColumnWidth):
            tname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(tname)
            if widget is None or self.widget_types.get(tname) != "listview":
                raise SEPLRuntimeError(f"List view '{node.target}' not found", node.line)
            want = str(node.label).lower()
            idx = None
            for i in range(widget.GetColumnCount()):
                try:
                    text = widget.GetColumn(i).GetText()
                except Exception:
                    text = ""
                if str(text).lower() == want:
                    idx = i
                    break
            if idx is None:
                raise SEPLRuntimeError(
                    f"No column called '{node.label}' in '{node.target}'",
                    node.line,
                    correction="Use the exact caption given when the column was added"
                )
            widget.SetColumnWidth(idx, int(self.eval(node.width, env)))
        elif isinstance(node, ListAddRow):
            tname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(tname)
            wtype = self.widget_types.get(tname, "")
            values = self.eval(node.values, env)
            if not isinstance(values, list):
                values = [values]
            texts = [self._to_text(v) for v in values]
            if wtype == "listview":
                if widget.GetColumnCount() == 0:
                    widget.AppendColumn("Items")
                ncols = widget.GetColumnCount()
                if len(texts) > ncols:
                    texts = texts[:ncols]
                row = widget.InsertItem(widget.GetItemCount(), texts[0])
                for col in range(1, len(texts)):
                    widget.SetItem(row, col, texts[col])
            elif wtype == "listbox":
                widget.Append(texts[0])
            elif wtype == "tree":
                widget.AppendItem(widget.GetRootItem(), texts[0])
            else:
                raise SEPLRuntimeError(
                    f"Cannot add a row to '{node.target}'", node.line
                )
        elif isinstance(node, TreeAddBranch):
            tree, parent_item = self._tree_target(
                self._resolve_widget_name(node.target, env), node.line)
            item = tree.AppendItem(parent_item, self._to_text(self.eval(node.label, env)))
            if node.name:
                self.tree_items[self._resolve_new_name(node.name, env)] = (
                    tree, item)
        elif isinstance(node, TreeAddLeaf):
            tree, parent_item = self._tree_target(
                self._resolve_widget_name(node.target, env), node.line)
            tree.AppendItem(parent_item, self._to_text(self.eval(node.label, env)))
        elif isinstance(node, SetWidgetFont):
            wname = self._resolve_widget_name(node.widget, env)
            widget = self.widgets.get(wname)
            if widget is None:
                widget = self.windows.get(wname) or self.windows.get(node.widget)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.widget}' not found", node.line)
            wtype = self.widget_types.get(wname, "")
            if wtype in ("codeeditor", "markdowneditor"):
                state = self.editor_state.setdefault(wname, {})
                if node.font_name:
                    state["font_name"] = node.font_name
                if node.size is not None:
                    state["font_size"] = int(self.eval(node.size, env))
                self._apply_editor_theme(widget,
                                         state.get("theme", "light"),
                                         state.get("language", "sepl"),
                                         state.get("font_name"),
                                         state.get("font_size"))
                return
            if node.size is not None:
                font = wx.Font(
                    int(self.eval(node.size, env)),
                    wx.FONTFAMILY_DEFAULT,
                    wx.FONTSTYLE_ITALIC if node.italic else wx.FONTSTYLE_NORMAL,
                    wx.FONTWEIGHT_BOLD if node.bold else wx.FONTWEIGHT_NORMAL,
                    faceName=node.font_name
                )
                widget.SetFont(font)
            else:
                font = widget.GetFont()
                font.SetFaceName(node.font_name)
                if node.bold:
                    font.SetWeight(wx.FONTWEIGHT_BOLD)
                if node.italic:
                    font.SetStyle(wx.FONTSTYLE_ITALIC)
                widget.SetFont(font)
        elif isinstance(node, SetWidgetColour):
            wname = self._resolve_widget_name(node.widget, env)
            widget = self.widgets.get(wname)
            if widget is None:
                widget = self.windows.get(node.widget)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.widget}' not found", node.line)
            colour_text = str(self.eval(node.colour, env))
            colour = self._parse_colour(colour_text)
            if colour is None:
                raise SEPLRuntimeError(
                    f"Unknown color '{colour_text}'", node.line,
                    correction='Use a color name like "red" or a #rrggbb value'
                )
            if node.prop == "background":
                widget.SetBackgroundColour(colour)
            else:
                widget.SetForegroundColour(colour)
        elif isinstance(node, MenuCreate):
            self._ensure_app(node.line)
            if node.win is not None:
                win = self._find_window(node.win)
            else:
                win = self._find_window(
                    (self._current_window_name() or "mainWindow"))
            menubar = win.GetMenuBar()
            if menubar is None:
                menubar = wx.MenuBar()
                win.SetMenuBar(menubar)
            menu = wx.Menu()
            menubar.Append(menu, node.label or node.name)
            self.menus[node.name] = menu
        elif isinstance(node, MenuItemDef):
            menu = self.menus.get(node.menu)
            if menu is None:
                raise SEPLRuntimeError(f"Menu '{node.menu}' not found", node.line)
            label = node.label if isinstance(node.label, str) \
                else self._to_text(self.eval(node.label, env))
            if node.shortcut:
                label = label + "\t" + node.shortcut
            if node.radio:
                item = wx.MenuItem(menu, -1, label, kind=wx.ITEM_RADIO)
                menu.Append(item)
            elif node.checkable:
                item = wx.MenuItem(menu, -1, label, kind=wx.ITEM_CHECK)
                menu.Append(item)
            else:
                item = menu.Append(-1, label)
            if node.name:
                self.menu_items[node.name] = item
                self.menu_item_menu[node.name] = node.menu
                self.menu_item_radio[node.name] = node.radio
            def menu_handler(event, node=node, env=env):
                try:
                    obj = event.GetEventObject()
                    if hasattr(obj, "FindItemById"):
                        itm = obj.FindItemById(event.GetId())
                        self.last_menu_label = (
                            itm.GetItemLabelText() if itm is not None
                            else (event.GetString() or ""))
                    else:
                        self.last_menu_label = event.GetString() or ""
                except Exception:
                    pass
                try:
                    for n in node.body:
                        self.execute(n, env)
                except Exception as exc:
                    self._handle_event_exception(exc)
            menu.Bind(wx.EVT_MENU, menu_handler, item)
        elif isinstance(node, MenuSeparator):
            menu = self.menus.get(node.menu)
            if menu is None:
                raise SEPLRuntimeError(f"Menu '{node.menu}' not found", node.line)
            menu.AppendSeparator()
        elif isinstance(node, AddSubmenu):
            parent = self.menus.get(node.menu)
            if parent is None:
                raise SEPLRuntimeError(f"Menu '{node.menu}' not found", node.line)
            sub = wx.Menu()
            parent.AppendSubMenu(sub, node.label or node.name)
            self.menus[node.name] = sub
        elif isinstance(node, MenuClear):
            menu = self.menus.get(node.menu)
            if menu is None:
                raise SEPLRuntimeError(f"Menu '{node.menu}' not found", node.line)
            for itm in list(menu.GetMenuItems()):
                menu.Remove(itm)
            for nm in [n for n, m in self.menu_item_menu.items()
                       if m == node.menu]:
                self.menu_items.pop(nm, None)
                self.menu_item_menu.pop(nm, None)
                self.menu_item_radio.pop(nm, None)
        elif isinstance(node, MsgBox):
            self._ensure_app(node.line)
            msg = self._to_text(self.eval(node.message, env))
            parent = self._dialog_parent()
            if node.kind == "info":
                style = wx.OK | wx.ICON_INFORMATION
            elif node.kind == "warning":
                style = wx.OK | wx.ICON_WARNING
            else:
                style = wx.OK | wx.ICON_ERROR
            wx.MessageDialog(parent, msg, "SEPL", style).ShowModal()
        # Database
        elif isinstance(node, CreateTable):
            conn = self._get_db(node.database, env)
            tname = _safe_ident(node.name, node.line)
            cols_sql = ", ".join(
                f"{_safe_ident(cname, node.line)} {DB_COLUMN_TYPES.get(str(ctype).lower(), 'TEXT')}"
                + (" PRIMARY KEY" if node.primary_key == cname else "")
                for ctype, cname in node.columns
            )
            conn.execute(f"CREATE TABLE IF NOT EXISTS {tname} ({cols_sql})")
            conn.commit()
        elif isinstance(node, AddColumn):
            conn = self._get_db(node.database, env)
            sql_type = DB_COLUMN_TYPES.get(str(node.coltype).lower(), "TEXT")
            try:
                conn.execute(
                    f"ALTER TABLE {_safe_ident(node.table, node.line)} "
                    f"ADD COLUMN {_safe_ident(node.name, node.line)} {sql_type}"
                )
                conn.commit()
            except sqlite3.Error as e:
                raise SEPLRuntimeError(f"Database error: {e}", node.line)
        elif isinstance(node, FindRecords):
            env["queryResult"] = self._find_records(node, env)
        elif isinstance(node, UpdateRecords):
            conn = self._get_db(node.database, env)
            tname = _safe_ident(node.table, node.line)
            try:
                for fname, vexpr, cond in node.sets:
                    fsafe = _safe_ident(fname, node.line)
                    if cond is None:
                        val = self.eval(vexpr, env)
                        conn.execute(f"UPDATE {tname} SET {fsafe} = ?", (val,))
                    else:
                        cur = conn.execute(f"SELECT rowid, * FROM {tname}")
                        cols = [d[0] for d in cur.description][1:]
                        for rowid, *vals in cur.fetchall():
                            row = dict(zip(cols, vals))
                            row_env = dict(env)
                            row_env.update(row)
                            if not self._truthy(self.eval(cond, row_env)):
                                continue
                            val = self.eval(vexpr, row_env)
                            conn.execute(
                                f"UPDATE {tname} SET {fsafe} = ? WHERE rowid = ?",
                                (val, rowid)
                            )
                conn.commit()
            except sqlite3.Error as e:
                raise SEPLRuntimeError(f"Database error: {e}", node.line)
        elif isinstance(node, DeleteRecords):
            conn = self._get_db(node.database, env)
            tname = _safe_ident(node.table, node.line)
            try:
                if node.cond is None:
                    conn.execute(f"DELETE FROM {tname}")
                else:
                    cur = conn.execute(f"SELECT rowid, * FROM {tname}")
                    cols = [d[0] for d in cur.description][1:]
                    for rowid, *vals in cur.fetchall():
                        row = dict(zip(cols, vals))
                        row_env = dict(env)
                        row_env.update(row)
                        if self._truthy(self.eval(node.cond, row_env)):
                            conn.execute(f"DELETE FROM {tname} WHERE rowid = ?", (rowid,))
                conn.commit()
            except sqlite3.Error as e:
                raise SEPLRuntimeError(f"Database error: {e}", node.line)
        elif isinstance(node, CloseDatabase):
            conn = self._get_db(node.name, env)
            conn.close()
            for key in [k for k, v in self.databases.items() if v is conn]:
                del self.databases[key]
            if env.get(node.name) is conn:
                del env[node.name]
            if self.last_database not in self.databases:
                self.last_database = next(iter(self.databases), None)
        elif isinstance(node, InsertRow):
            conn = self._get_db(node.database, env)
            tname = _safe_ident(node.table, node.line)
            fields = [_safe_ident(f, node.line) for f, _ in node.values]
            vals = [self.eval(v, env) for _, v in node.values]
            placeholders = ", ".join("?" for _ in vals)
            conn.execute(
                f"INSERT INTO {tname} ({', '.join(fields)}) VALUES ({placeholders})",
                vals
            )
            conn.commit()
        elif isinstance(node, SafeInsert):
            conn = self._get_db(node.database, env)
            tname = _safe_ident(node.table, node.line)
            fields = [_safe_ident(f, node.line) for f in node.fields]
            vals = [self.eval(v, env) for v in node.values]
            placeholders = ", ".join("?" for _ in vals)
            conn.execute(
                f"INSERT INTO {tname} ({', '.join(fields)}) VALUES ({placeholders})",
                vals
            )
            conn.commit()
        elif isinstance(node, ParameterisedQuery):
            rows = self._run_parameterised_query(node, env)
            env["queryResult"] = rows
        elif isinstance(node, FindAll):
            conn = self._get_db(node.database, env)
            cur = conn.execute(f"SELECT * FROM {_safe_ident(node.table, node.line)}")
            cols = [d[0] for d in cur.description]
            env["queryResult"] = [dict(zip(cols, r)) for r in cur.fetchall()]
        elif isinstance(node, FindOne):
            conn = self._get_db(node.database, env)
            val = self.eval(node.value, env)
            cur = conn.execute(
                f"SELECT * FROM {_safe_ident(node.table, node.line)} WHERE {_safe_ident(node.field, node.line)} = ?",
                (val,)
            )
            row = cur.fetchone()
            if row:
                cols = [d[0] for d in cur.description]
                env["__last_find_one__"] = dict(zip(cols, row))
        elif isinstance(node, UpdateRow):
            conn = self._get_db(node.database, env)
            val = self.eval(node.value, env)
            row = env.get("__last_find_one__")
            if row:
                pk_field = list(row.keys())[0]
                pk_val = row[pk_field]
                conn.execute(
                    f"UPDATE {_safe_ident(node.table, node.line)} SET {_safe_ident(node.field, node.line)} = ? WHERE {_safe_ident(pk_field, node.line)} = ?",
                    (val, pk_val)
                )
                conn.commit()
        elif isinstance(node, FileWrite):
            path = self.eval(node.path, env)
            value = self.eval(node.value, env)
            try:
                with open(path, "w", encoding="utf-8", newline="") as f:
                    f.write(self._to_text(value))
            except OSError as e:
                raise SEPLRuntimeError(str(e), node.line)
        elif isinstance(node, FileAppend):
            path = self.eval(node.path, env)
            value = self.eval(node.value, env)
            try:
                with open(path, "a", encoding="utf-8", newline="") as f:
                    f.write(self._to_text(value))
            except OSError as e:
                raise SEPLRuntimeError(str(e), node.line)
        else:
            self.eval(node, env)

    def _resolve_inheritance(self, cdef: ClassDef):
        if not cdef.parent or cdef.parent not in self.classes:
            return
        parent = self.classes[cdef.parent]
        # Merge parent's properties and methods if not already present
        for p in parent.properties:
            if p not in cdef.properties:
                cdef.properties.append(p)
        existing = {m.name for m in cdef.methods}
        for m in parent.methods:
            if m.name not in existing:
                cdef.methods.append(m)
        if cdef.constructor is None and parent.constructor is not None:
            cdef.constructor = parent.constructor

    def _get_db(self, name: str, env: Dict[str, Any]) -> sqlite3.Connection:
        if name == "__current_db__":
            if self.last_database and self.last_database in self.databases:
                return self.databases[self.last_database]
            if self.databases:
                return next(iter(self.databases.values()))
            raise SEPLRuntimeError("No database is open")
        if name in self.databases:
            return self.databases[name]
        if name in env and isinstance(env[name], sqlite3.Connection):
            return env[name]
        raise SEPLRuntimeError(f"Database '{name}' is not open")

    def _run_parameterised_query(self, node: ParameterisedQuery,
                                 env: Dict[str, Any]) -> List[Dict[str, Any]]:
        conn = self._get_db(node.database, env)
        sql = self._to_text(self.eval(node.sql, env))
        params = [self.eval(p, env) for p in node.params]
        try:
            cur = conn.execute(sql, params)
            conn.commit()
            if cur.description:
                cols = [d[0] for d in cur.description]
                return [dict(zip(cols, r)) for r in cur.fetchall()]
            return []
        except sqlite3.Error as e:
            raise SEPLRuntimeError(f"Database error: {e}", node.line)

    def _find_records(self, node: FindRecords, env: Dict[str, Any]) -> List[Dict[str, Any]]:
        conn = self._get_db(node.database, env)
        cur = conn.execute(f"SELECT * FROM {_safe_ident(node.table, node.line)}")
        cols = [d[0] for d in cur.description]
        rows = [dict(zip(cols, r)) for r in cur.fetchall()]
        if node.cond is not None:
            matched = []
            for row in rows:
                row_env = dict(env)
                row_env.update(row)
                if self._truthy(self.eval(node.cond, row_env)):
                    matched.append(row)
            rows = matched
        return rows

    def _find_window(self, name: str):
        if name in self.windows and self._window_alive(self.windows[name]):
            return self.windows[name]
        if ("mainWindow" in self.windows
                and self._window_alive(self.windows["mainWindow"])):
            return self.windows["mainWindow"]
        for win in self.windows.values():
            if self._window_alive(win):
                return win
        if name in self.windows:
            return self.windows[name]
        raise SEPLRuntimeError(f"Window '{name}' not found")

    def _new_list(self, items):
        return list(items)

    def _relayout_top(self, widget) -> None:
        try:
            chain = []
            w = widget
            while w is not None:
                chain.append(w)
                w = w.GetParent()
            # nested panels (rows inside tab pages) cache their best size
            # at creation; without invalidating, MSW keeps the stale
            # zero/min size and the row never shows
            for win in chain:
                win.InvalidateBestSize()
            # lay out every level explicitly, top down: Layout() only
            # sizes this window's own sizer, it does not recursively
            # re-layout children on all platforms
            for win in reversed(chain):
                win.Layout()
        except RuntimeError:
            pass
        except Exception:
            pass

    def _friendly_exception(self, exc: BaseException) -> str:
        if isinstance(exc, SEPLError):
            return exc.format(getattr(exc, "source_lines", None), color=False)
        s = str(exc)
        if "wrapped C/C++ object" in s:
            return _friendly_exception_static(exc)
        return f"SEPL Error: {type(exc).__name__}: {s}"

    def _error_dialog(self, text: str) -> None:
        try:
            print(text, file=sys.stderr)
        except Exception:
            pass
        _log_error(text)
        try:
            dlg = wx.Dialog(None, title="SEPL Error", size=(680, 440))
            sizer = wx.BoxSizer(wx.VERTICAL)
            top = wx.BoxSizer(wx.HORIZONTAL)
            try:
                icon = wx.StaticBitmap(dlg, bitmap=wx.ArtProvider.GetBitmap(
                    wx.ART_ERROR, client=wx.ART_MESSAGE_BOX))
                top.Add(icon, 0, wx.ALL, 12)
            except Exception:
                pass
            top.Add(wx.StaticText(dlg, label="An error occurred while running your program."),
                    0, wx.ALIGN_CENTER_VERTICAL)
            sizer.Add(top, 0, wx.EXPAND | wx.LEFT | wx.RIGHT | wx.TOP, 8)
            txt = wx.TextCtrl(dlg, value=text,
                              style=wx.TE_MULTILINE | wx.TE_READONLY | wx.TE_DONTWRAP)
            f = txt.GetFont()
            f.SetPointSize(9)
            try:
                f.SetFaceName("Consolas")
            except Exception:
                pass
            txt.SetFont(f)
            sizer.Add(txt, 1, wx.EXPAND | wx.LEFT | wx.RIGHT, 12)
            btns = wx.BoxSizer(wx.HORIZONTAL)
            copy_btn = wx.Button(dlg, label="Copy")
            ok_btn = wx.Button(dlg, wx.ID_OK, label="OK")
            ok_btn.SetDefault()
            btns.Add(copy_btn, 0, wx.RIGHT, 6)
            btns.Add(ok_btn, 0)
            sizer.Add(btns, 0, wx.ALIGN_RIGHT | wx.ALL, 10)
            dlg.SetSizer(sizer)
            dlg.CentreOnScreen()

            def on_copy(event):
                data = wx.TextDataObject(text)
                try:
                    if wx.TheClipboard.Open():
                        wx.TheClipboard.SetData(data)
                        wx.TheClipboard.Close()
                except Exception:
                    pass

            copy_btn.Bind(wx.EVT_BUTTON, on_copy)
            dlg.Bind(wx.EVT_CHAR_HOOK, lambda e: e.Skip())
            dlg.ShowModal()
            dlg.Destroy()
        except Exception:
            try:
                wx.MessageDialog(None, text, "SEPL Error",
                                 wx.OK | wx.ICON_ERROR).ShowModal()
            except Exception:
                pass

    def _handle_event_exception(self, exc: BaseException) -> None:
        if isinstance(exc, SEPLError):
            self._error_dialog(self.format_error(exc))
            return
        try:
            import traceback as _tb
            print("".join(_tb.format_exception(exc)), file=sys.stderr)
        except Exception:
            pass
        self._error_dialog(self._friendly_exception(exc))

    def _window_alive(self, win) -> bool:
        try:
            if win.IsBeingDeleted():
                return False
            win.GetParent()
            return True
        except RuntimeError:
            return False
        except Exception:
            return False

    def _tab_navigable(self, w) -> bool:
        try:
            for cls in (wx.StaticText, wx.StaticBitmap, wx.Gauge,
                        wx.Panel, wx.Notebook, wx.ScrolledWindow,
                        wx.MenuBar, wx.ToolBar, wx.StatusBar):
                if isinstance(w, cls):
                    return False
            try:
                import wx.stc as _stc
                if isinstance(w, _stc.StyledTextCtrl):
                    return False
            except Exception:
                pass
            for cls in (wx.TextCtrl, wx.Button, wx.CheckBox,
                        wx.ComboBox, wx.ListBox, wx.Slider,
                        wx.SpinCtrl, wx.TreeCtrl, wx.ListCtrl,
                        wx.Choice):
                if isinstance(w, cls):
                    return True
            return False
        except Exception:
            return False

    def _tab_chain(self, frame) -> list:
        chain = []

        def walk(w):
            try:
                children = list(w.GetChildren())
            except Exception:
                return
            for c in children:
                if self._tab_navigable(c):
                    chain.append(c)
                walk(c)

        walk(frame)
        return chain

    def _tab_move(self, frame, focus, back: bool) -> bool:
        try:
            chain = self._tab_chain(frame)
            if len(chain) < 1:
                return False
            idx = None
            if focus is not None:
                for i, w in enumerate(chain):
                    if w is focus:
                        idx = i
                        break
                if idx is None:
                    p = focus.GetParent()
                    while p is not None and idx is None:
                        for i, w in enumerate(chain):
                            if w is p:
                                idx = i
                                break
                        p = p.GetParent()
            if idx is None:
                chain[0].SetFocus()
                return True
            step = -1 if back else 1
            nxt = chain[(idx + step) % len(chain)]
            if nxt is focus:
                return False
            nxt.SetFocus()
            return True
        except Exception:
            return False

    def _perform_ask(self, node, env) -> Any:
        prompt = ""
        if node.prompt is not None:
            prompt = self._to_text(self.eval(node.prompt, env))

        def store(val):
            if node.target_var:
                env[node.target_var] = val
            else:
                env["answer"] = val
            return val

        if prompt:
            self.stdout_fn(prompt, end="", flush=True)
        try:
            raw = self.stdin_fn()
        except (EOFError, OSError):
            raw = ""
        if node.typed == "number":
            try:
                val = float(raw) if "." in str(raw) else int(raw)
            except (TypeError, ValueError):
                raise SEPLRuntimeError(
                    f"Cannot convert '{raw}' to number", node.line,
                    correction="Enter a valid number"
                )
            return store(val)
        if node.typed == "boolean":
            return store(str(raw).lower() in ("true", "yes", "1"))
        return store(raw)

    def _dbg_teardown(self, message: str) -> None:
        if self.debug:
            try:
                print(f"[SEPL-TEARDOWN] {message}", file=sys.stderr)
            except Exception:
                pass

    def _destroy_other_windows(self, main_win, own_only: bool = False,
                               keep=None):
        keep = keep or []
        active_loop_wins = set(_SEPL_EVLOOP_STATE["loops"])
        if not own_only:
            try:
                tops = list(wx.GetTopLevelWindows())
            except Exception:
                tops = []
            for w in tops:
                if w is main_win or w in keep or w in active_loop_wins:
                    continue
                self._dbg_teardown("sweep closing a top-level window")
                try:
                    w.Close()
                except Exception:
                    pass
        for name, w in list(self.windows.items()):
            if w is main_win:
                self._dbg_teardown(f"removing main window '{name}' from registry")
                self.windows.pop(name, None)
                continue
            if w in keep or w in active_loop_wins:
                self._dbg_teardown(f"keeping active loop window '{name}'")
                continue
            self._dbg_teardown(f"destroying window '{name}'")
            try:
                w.Destroy()
            except Exception:
                pass
            self.windows.pop(name, None)

    def _widget_window_dead(self, widget) -> bool:
        try:
            cur = widget
            while cur is not None:
                if cur in self._closed_windows:
                    return True
                cur = cur.GetParent()
        except RuntimeError:
            return True
        except Exception:
            return False
        return False

    def _check_widget_window_alive(self, widget, name, line) -> None:
        if self._widget_window_dead(widget):
            raise SEPLRuntimeError(
                f"GUI element '{name}' used after its window was closed",
                line,
                correction="Use the element only while its window is open")

    def _purge_dead_widgets(self) -> None:
        for wname in list(self.widgets.keys()):
            w = self.widgets[wname]
            if isinstance(w, wx.Window):
                try:
                    w.GetParent()
                except RuntimeError:
                    self.widgets.pop(wname, None)
                    self.widget_types.pop(wname, None)
                    self.editor_state.pop(wname, None)
        for bname in list(self.tree_items.keys()):
            try:
                self.tree_items[bname][0].GetParent()
            except RuntimeError:
                self.tree_items.pop(bname, None)
        for lname in list(self.layouts.keys()):
            cont = self.layouts[lname].get("container")
            if isinstance(cont, wx.Window):
                try:
                    cont.GetParent()
                except RuntimeError:
                    self.layouts.pop(lname, None)

    def _dialog_parent(self):
        if self.current_window_name and self.current_window_name in self.windows:
            win = self.windows[self.current_window_name]
            if self._window_alive(win):
                return win
        for win in self.windows.values():
            if self._window_alive(win):
                return win
        return None

    def _current_window_name(self):
        name = self.current_window_name
        if (name and name in self.windows
                and self._window_alive(self.windows[name])):
            return name
        for wname, win in self.windows.items():
            if self._window_alive(win):
                self.current_window_name = wname
                return wname
        return None

    def _tree_target(self, name: str, line: int):
        if name in self.widgets and self.widget_types.get(name) == "tree":
            tree = self.widgets[name]
            return tree, tree.GetRootItem()
        if name in self.tree_items:
            return self.tree_items[name]
        raise SEPLRuntimeError(
            f"No tree or branch named '{name}'", line,
            correction="Add a tree first, or a branch with a name"
        )

    def _bind_control_event(self, widget: Any, wtype: str, event_word: str,
                            node: Node, env: Dict[str, Any], line: int,
                            name: str):
        try:
            self.event_records.setdefault(id(widget), []).append(
                (event_word, node, env, wtype, name, line)
            )
        except Exception:
            pass
        def handler(event, node=node, env=env):
            try:
                if widget.IsBeingDeleted():
                    try:
                        event.Skip()
                    except Exception:
                        pass
                    return
            except RuntimeError:
                return
            except Exception:
                pass
            try:
                for n in node.body:
                    self.execute(n, env)
            except RuntimeError as exc:
                if "wrapped C/C++ object" in str(exc):
                    return
                self._handle_event_exception(exc)
            except Exception as exc:
                self._handle_event_exception(exc)
        if event_word == "clicked":
            if wtype == "button":
                widget.Bind(wx.EVT_BUTTON, handler)
            elif wtype == "checkbox":
                widget.Bind(wx.EVT_CHECKBOX, handler)
            elif wtype == "canvas":
                widget.Bind(wx.EVT_LEFT_DOWN,
                            _canvas_tracked_handler(widget, handler, True))
            else:
                raise SEPLRuntimeError(
                    f"'{name}' does not support clicked events",
                    line)
        elif event_word == "dragged":
            if wtype == "canvas":
                widget.Bind(wx.EVT_MOTION,
                            _canvas_tracked_handler(widget, handler))
            else:
                raise SEPLRuntimeError(
                    f"'{name}' does not support dragged events",
                    line)
        elif event_word == "released":
            if wtype == "canvas":
                widget.Bind(wx.EVT_LEFT_UP,
                            _canvas_tracked_handler(widget, handler))
            else:
                raise SEPLRuntimeError(
                    f"'{name}' does not support released events",
                    line)
        elif event_word == "entered":
            if wtype == "textbox":
                widget.Bind(wx.EVT_TEXT_ENTER, handler)
            else:
                raise SEPLRuntimeError(
                    f"'{name}' does not support entered events", line
                )
        elif event_word == "changed":
            if wtype == "spinner":
                widget.Bind(wx.EVT_SPINCTRL, handler)
                widget.Bind(wx.EVT_TEXT, handler)
            elif wtype in ("checkbox", "tristate"):
                widget.Bind(wx.EVT_CHECKBOX, handler)
            elif wtype == "radiobutton":
                widget.Bind(wx.EVT_RADIOBUTTON, handler)
            elif wtype == "dropdown":
                widget.Bind(wx.EVT_COMBOBOX, handler)
            elif wtype == "listbox":
                widget.Bind(wx.EVT_LISTBOX, handler)
            elif wtype == "slider":
                widget.Bind(wx.EVT_SLIDER, handler)
            elif wtype == "datepicker":
                ev = getattr(wx, "EVT_DATE_CHANGED", None)
                if ev is None:
                    adv = getattr(wx, "adv", None)
                    ev = getattr(adv, "EVT_DATE_CHANGED", None) if adv else None
                if ev is not None:
                    widget.Bind(ev, handler)
            elif wtype == "timepicker":
                ev = getattr(wx, "EVT_TIME_CHANGED", None)
                if ev is None:
                    adv = getattr(wx, "adv", None)
                    ev = getattr(adv, "EVT_TIME_CHANGED", None) if adv else None
                if ev is not None:
                    widget.Bind(ev, handler)
            elif wtype == "calendar":
                ev = None
                adv = getattr(wx, "adv", None)
                if adv is not None:
                    ev = getattr(adv, "EVT_CALENDAR_SEL_CHANGED", None)
                if ev is not None:
                    widget.Bind(ev, handler)
            elif wtype == "listview":
                widget.Bind(wx.EVT_LIST_ITEM_SELECTED, handler)
            elif wtype == "tree":
                widget.Bind(wx.EVT_TREE_SEL_CHANGED, handler)
            elif wtype == "notebook":
                def nb_page_handler(event, handler=handler, widget=widget):
                    if getattr(self, "_suppress_tab_events", False):
                        try:
                            event.Skip()
                        except Exception:
                            pass
                        return
                    page_now = widget.GetCurrentPage()
                    if page_now is not None:
                        page_now.Layout()
                    handler(event)
                widget.Bind(wx.EVT_NOTEBOOK_PAGE_CHANGED, nb_page_handler)
            elif wtype == "codeeditor":
                import wx.stc as stc
                text_bits = (getattr(stc, 'STC_MOD_INSERTTEXT', 1)
                             | getattr(stc, 'SC_MOD_INSERTTEXT', 0)
                             | getattr(stc, 'STC_MOD_DELETETEXT', 2)
                             | getattr(stc, 'STC_MOD_INSERTCHECK', 65536)
                             | getattr(stc, 'STC_PERFORMED_UNDO', 32)
                             | getattr(stc, 'STC_PERFORMED_REDO', 64))
                edit_timer = wx.Timer(widget)

                def stc_text_handler(event, timer=edit_timer,
                                     text_bits=text_bits):
                    try:
                        mt = event.GetModificationType()
                    except Exception:
                        mt = 0
                    if mt & text_bits:
                        timer.Stop()
                        timer.Start(300, wx.TIMER_ONE_SHOT)
                    event.Skip()

                def edit_timer_run(event, handler=handler):
                    handler(None)

                widget.Bind(wx.EVT_TIMER, edit_timer_run, edit_timer)
                widget.Bind(stc.EVT_STC_MODIFIED, stc_text_handler)
            elif wtype in ("textbox", "textarea"):
                widget.Bind(wx.EVT_TEXT, handler)
            else:
                raise SEPLRuntimeError(
                    f"'{name}' does not support changed events", line
                )
        else:
            generic = {
                "focused": wx.EVT_SET_FOCUS,
                "unfocused": wx.EVT_KILL_FOCUS,
                "doubleclicked": wx.EVT_LEFT_DCLICK,
                "keypressed": wx.EVT_KEY_DOWN,
                "textchanged": wx.EVT_TEXT,
                "hover": wx.EVT_ENTER_WINDOW,
                "hovered": wx.EVT_ENTER_WINDOW,
                "unhovered": wx.EVT_LEAVE_WINDOW,
                "resized": wx.EVT_SIZE,
                "rightclicked": wx.EVT_CONTEXT_MENU,
            }
            if event_word == "closed":
                def close_handler(event, node=node, env=env):
                    try:
                        for n in node.body:
                            self.execute(n, env)
                    except Exception as exc:
                        self._handle_event_exception(exc)
                    if getattr(self, "_close_vetoed", False):
                        self._close_vetoed = False
                        self._close_was_vetoed = True
                        try:
                            event.Veto()
                        except Exception:
                            pass
                    else:
                        self._close_was_vetoed = False
                        event.Skip()
                widget.Bind(wx.EVT_CLOSE, close_handler)
            elif wtype in ("codeeditor", "markdowneditor") \
                    and event_word == "caretmoved":
                import wx.stc as stc

                def caret_ui_handler(event, handler=handler):
                    handler(event)
                    event.Skip()

                widget.Bind(stc.EVT_STC_UPDATEUI, caret_ui_handler)
            elif wtype in ("textbox", "textarea") and event_word == "caretmoved":
                widget.Bind(wx.EVT_UPDATEUI, handler)
            elif wtype == "codeeditor" and event_word in ("changed", "textchanged"):
                import wx.stc as stc
                text_bits = (getattr(stc, 'STC_MOD_INSERTTEXT', 1)
                             | getattr(stc, 'SC_MOD_INSERTTEXT', 0)
                             | getattr(stc, 'STC_MOD_DELETETEXT', 2)
                             | getattr(stc, 'STC_MOD_INSERTCHECK', 65536)
                             | getattr(stc, 'STC_PERFORMED_UNDO', 32)
                             | getattr(stc, 'STC_PERFORMED_REDO', 64))
                edit_timer = wx.Timer(widget)

                def stc_text_handler(event, timer=edit_timer,
                                     text_bits=text_bits):
                    try:
                        mt = event.GetModificationType()
                    except Exception:
                        mt = 0
                    if mt & text_bits:
                        timer.Stop()
                        timer.Start(300, wx.TIMER_ONE_SHOT)
                    event.Skip()

                def edit_timer_run(event, handler=handler):
                    handler(None)

                widget.Bind(wx.EVT_TIMER, edit_timer_run, edit_timer)
                widget.Bind(stc.EVT_STC_MODIFIED, stc_text_handler)
            elif event_word in generic:
                if event_word == "resized":
                    # Without Skip, wx skips the default size handling that
                    # re-runs the sizers, so the window content would never
                    # reflow after a resize.
                    def resize_handler(event, handler=handler):
                        handler(event)
                        try:
                            event.Skip()
                        except Exception:
                            pass
                    widget.Bind(generic[event_word], resize_handler)
                elif wtype == "canvas":
                    widget.Bind(generic[event_word],
                                _canvas_tracked_handler(widget, handler))
                else:
                    widget.Bind(generic[event_word], handler)
            elif event_word in ("activated", "deactivated"):
                def activate_handler(event, handler=handler,
                                     want=(event_word == "activated")):
                    try:
                        if bool(event.GetActive()) == want:
                            handler(event)
                    except Exception:
                        pass
                    try:
                        event.Skip()
                    except Exception:
                        pass
                widget.Bind(wx.EVT_ACTIVATE, activate_handler)
            elif event_word in ("minimized", "restored"):
                def iconize_handler(event, handler=handler,
                                    want=(event_word == "minimized")):
                    try:
                        if bool(event.Iconized()) == want:
                            handler(event)
                    except Exception:
                        pass
                widget.Bind(wx.EVT_ICONIZE, iconize_handler)
            elif wtype == "tree" and event_word in ("expanded", "collapsed"):
                tree_evt = (wx.EVT_TREE_ITEM_EXPANDED
                            if event_word == "expanded"
                            else wx.EVT_TREE_ITEM_COLLAPSED)
                widget.Bind(tree_evt, handler)
            else:
                raise SEPLRuntimeError(
                    f"Unknown event '{event_word}'", line,
                    correction=("Use clicked, entered, changed, focused, "
                                "unfocused, doubleclicked, keypressed, "
                                "textchanged, caretmoved, hover, "
                                "unhovered, resized, rightclicked, "
                                "activated, deactivated, minimized, "
                                "restored, expanded, collapsed or closed")
                )

    def _parse_colour(self, colour_text: str):
        """Parse a color name or #rrggbb on any platform (msw's color
        database is smaller than gtk's, so fall back to common names)."""
        colour = wx.Colour(colour_text)
        if colour.IsOk():
            return colour
        try:
            db = wx.TheColourDatabase
            if db is not None:
                for candidate in (colour_text, colour_text.upper(),
                                  colour_text.capitalize()):
                    found = db.Find(candidate)
                    if found.IsOk():
                        return found
        except Exception:
            pass
        aliases = {
            "dark blue": (0, 0, 139), "dark red": (139, 0, 0),
            "dark green": (0, 100, 0), "dark grey": (169, 169, 169),
            "dark gray": (169, 169, 169), "light grey": (211, 211, 211),
            "light gray": (211, 211, 211), "orange": (255, 165, 0),
            "purple": (128, 0, 128), "brown": (165, 42, 42),
            "pink": (255, 192, 203), "navy": (0, 0, 128),
            "maroon": (128, 0, 0), "olive": (128, 128, 0),
            "teal": (0, 128, 128), "gold": (255, 215, 0),
        }
        rgb = aliases.get(colour_text.strip().lower())
        if rgb is not None:
            return wx.Colour(*rgb)
        return None

    def _load_image_bitmap(self, path: str, line: int):
        if not path:
            return wx.NullBitmap
        if not os.path.exists(path):
            raise SEPLRuntimeError(
                f"Image '{path}' not found", line,
                correction="Use a valid image file path (png, jpg, gif, bmp)"
            )
        try:
            img = wx.Image(path, wx.BITMAP_TYPE_ANY)
        except Exception as e:
            raise SEPLRuntimeError(
                f"Cannot load image '{path}': {e}", line
            )
        if not img.IsOk():
            raise SEPLRuntimeError(
                f"Cannot load image '{path}'", line,
                correction="Use a supported image file (png, jpg, gif, bmp)"
            )
        return wx.Bitmap(img)

    def _resolve_bitmap(self, icon: Optional[str], line: int):
        art_map = {
            "run": wx.ART_GO_FORWARD,
            "open": wx.ART_FILE_OPEN,
            "save": wx.ART_FILE_SAVE,
            "save-as": wx.ART_FILE_SAVE_AS,
            "quit": wx.ART_QUIT,
            "exit": wx.ART_QUIT,
            "folder": wx.ART_FOLDER,
            "folder-open": wx.ART_FOLDER_OPEN,
            "info": wx.ART_INFORMATION,
            "warning": wx.ART_WARNING,
            "error": wx.ART_ERROR,
            "question": wx.ART_QUESTION,
            "help": wx.ART_HELP,
            "find": wx.ART_FIND,
            "delete": wx.ART_DELETE,
            "copy": wx.ART_COPY,
            "cut": wx.ART_CUT,
            "paste": wx.ART_PASTE,
            "print": wx.ART_PRINT,
            "home": wx.ART_GO_HOME,
            "up": wx.ART_GO_DIR_UP,
            "file": wx.ART_NORMAL_FILE,
        }
        if not icon:
            return wx.ArtProvider.GetBitmap(
                wx.ART_NORMAL_FILE, wx.ART_TOOLBAR, wx.Size(24, 24)
            )
        if icon in art_map:
            return wx.ArtProvider.GetBitmap(
                art_map[icon], wx.ART_TOOLBAR, wx.Size(24, 24)
            )
        if os.path.exists(icon):
            bmp = wx.Bitmap(icon)
            if not bmp.IsOk():
                raise SEPLRuntimeError(f"Cannot load icon '{icon}'", line)
            return bmp
        raise SEPLRuntimeError(
            f"Icon '{icon}' not found", line,
            correction="Use a built-in icon name like 'open' or an image file path"
        )

    def _ensure_app(self, line: int = 0):
        if wx is None:
            raise SEPLRuntimeError(
                "wxPython is not available in this environment", line,
                correction="Install wxPython to use the GUI (pip install wxPython)"
            )
        if _SEPL_WX_APP["app"] is None:
            if sys.platform == "win32":
                try:
                    import ctypes
                    try:
                        ctypes.windll.shcore.SetProcessDpiAwareness(2)
                    except Exception:
                        ctypes.windll.user32.SetProcessDPIAware()
                except Exception:
                    pass
            try:
                _SEPL_WX_APP["app"] = wx.App(False)
            except SystemExit as e:
                raise SEPLRuntimeError(
                    f"Cannot start wxPython: {e}", line,
                    correction="A display server must be available for the GUI"
                )
        self.wx_app = _SEPL_WX_APP["app"]
        return self.wx_app
    def _markdown_to_html(self, md: str) -> str:
        import re as _re
        lines = md.splitlines()
        out = []
        in_list = False
        in_code = False
        for ln in lines:
            if ln.strip().startswith("```"):
                in_code = not in_code
                out.append("<pre>" if in_code else "</pre>")
                continue
            if in_code:
                out.append(ln)
                continue
            h = _re.match(r"^(#{1,6})\s+(.*)$", ln)
            if h:
                level = len(h.group(1))
                out.append(f"<h{level}>{h.group(2)}</h{level}>")
                continue
            if _re.match(r"^\s*[-*]\s+", ln):
                item = _re.sub(r"^\s*[-*]\s+", "", ln)
                if not in_list:
                    out.append("<ul>")
                    in_list = True
                out.append(f"<li>{item}</li>")
                continue
            if in_list:
                out.append("</ul>")
                in_list = False
            if ln.strip():
                out.append(f"<p>{ln}</p>")
        if in_list:
            out.append("</ul>")
        return "<html><body>" + "".join(out) + "</body></html>"

    def _apply_editor_theme(self, widget: Any, theme: str,
                            language: Optional[str],
                            font_name: Optional[str] = None,
                            font_size: Optional[int] = None):
        import wx.stc as stc
        preset = EDITOR_THEMES.get(theme, EDITOR_THEMES["light"])
        widget.StyleSetBackground(stc.STC_STYLE_DEFAULT, wx.Colour(preset["bg"]))
        widget.StyleSetForeground(stc.STC_STYLE_DEFAULT, wx.Colour(preset["fg"]))
        widget.StyleSetFaceName(stc.STC_STYLE_DEFAULT, font_name or "Courier New")
        widget.StyleSetSize(stc.STC_STYLE_DEFAULT, font_size or 12)
        widget.StyleClearAll()
        widget.StyleSetBackground(stc.STC_STYLE_LINENUMBER, wx.Colour(preset["gutter_bg"]))
        widget.StyleSetForeground(stc.STC_STYLE_LINENUMBER, wx.Colour(preset["gutter_fg"]))
        if language in ("python", "sepl"):
            widget.SetLexer(stc.STC_LEX_PYTHON)
            if language == "python":
                widget.SetKeyWords(0, PYTHON_KEYWORDS)
            else:
                widget.SetKeyWords(0, SEPL_KEYWORDS)
            widget.StyleSetForeground(stc.STC_P_WORD, wx.Colour(preset["keyword"]))
            widget.StyleSetBold(stc.STC_P_WORD, True)
            widget.StyleSetForeground(stc.STC_P_STRING, wx.Colour(preset["string"]))
            widget.StyleSetForeground(stc.STC_P_COMMENTLINE, wx.Colour(preset["comment"]))
            widget.StyleSetItalic(stc.STC_P_COMMENTLINE, True)
            widget.StyleSetForeground(stc.STC_P_NUMBER, wx.Colour(preset["number"]))
            widget.StyleSetForeground(stc.STC_P_CLASSNAME, wx.Colour(preset["class"]))
            widget.StyleSetBold(stc.STC_P_CLASSNAME, True)
            widget.StyleSetForeground(stc.STC_P_DEFNAME, wx.Colour(preset["def"]))
            widget.StyleSetBold(stc.STC_P_DEFNAME, True)
            widget.StyleSetForeground(stc.STC_P_OPERATOR, wx.Colour(preset["operator"]))
            widget.StyleSetForeground(stc.STC_P_DECORATOR, wx.Colour(preset["def"]))
        elif language == "markdown":
            widget.SetLexer(stc.STC_LEX_MARKDOWN)
            widget.SetKeyWords(0, "")
            header_colour = wx.Colour(preset["def"])
            for style_id in (stc.STC_MARKDOWN_HEADER1, stc.STC_MARKDOWN_HEADER2,
                             stc.STC_MARKDOWN_HEADER3, stc.STC_MARKDOWN_HEADER4,
                             stc.STC_MARKDOWN_HEADER5, stc.STC_MARKDOWN_HEADER6):
                widget.StyleSetForeground(style_id, header_colour)
                widget.StyleSetBold(style_id, True)
            for style_id in (stc.STC_MARKDOWN_EM1, stc.STC_MARKDOWN_EM2):
                widget.StyleSetForeground(style_id, wx.Colour(preset["fg"]))
                widget.StyleSetItalic(style_id, True)
            for style_id in (stc.STC_MARKDOWN_STRONG1, stc.STC_MARKDOWN_STRONG2,
                             stc.STC_MARKDOWN_OLIST_ITEM,
                             stc.STC_MARKDOWN_ULIST_ITEM):
                widget.StyleSetForeground(style_id, wx.Colour(preset["keyword"]))
                widget.StyleSetBold(style_id, True)
            for style_id in (stc.STC_MARKDOWN_CODE, stc.STC_MARKDOWN_CODE2,
                             stc.STC_MARKDOWN_CODEBK):
                widget.StyleSetForeground(style_id, wx.Colour(preset["string"]))
            widget.StyleSetForeground(stc.STC_MARKDOWN_LINK,
                                      wx.Colour(preset["class"]))
            widget.StyleSetForeground(stc.STC_MARKDOWN_BLOCKQUOTE,
                                      wx.Colour(preset["comment"]))
        else:
            widget.SetLexer(stc.STC_LEX_NULL)
            widget.SetKeyWords(0, "")
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDEROPEN,
                            stc.STC_MARK_BOXMINUS,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDER, stc.STC_MARK_BOXPLUS,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDERSUB, stc.STC_MARK_VLINE,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDERTAIL,
                            stc.STC_MARK_LCORNER,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDEREND,
                            stc.STC_MARK_BOXPLUSCONNECTED,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDEROPENMID,
                            stc.STC_MARK_BOXMINUSCONNECTED,
                            preset["gutter_fg"], preset["gutter_bg"])
        widget.MarkerDefine(stc.STC_MARKNUM_FOLDERMIDTAIL,
                            stc.STC_MARK_TCORNER,
                            preset["gutter_fg"], preset["gutter_bg"])
        if preset["bg"].lower() in ("#ffffff", "white"):
            widget.SetCaretForeground(wx.Colour("black"))
        else:
            widget.SetCaretForeground(wx.Colour("white"))
        widget.Colourise(0, widget.GetTextLength())
        widget.StartStyling(0)

    def _resolve_new_name(self, name: str, env: Dict[str, Any]) -> str:
        if name in self.widgets or name in self.windows or name in self.layouts:
            return name
        val = env.get(name)
        if val is None:
            val = self.globals.get(name)
        if isinstance(val, str) and val:
            return val
        return name

    def _resolve_target_name(self, name: str, env: Dict[str, Any]) -> str:
        if name in self.layouts or name in self.windows:
            return name
        if name in self.widgets and self.widget_types.get(name) == "toolbar":
            return name
        val = env.get(name)
        if val is None:
            val = self.globals.get(name)
        if isinstance(val, str) and (val in self.layouts or val in self.windows):
            return val
        return name

    def _apply_text_alignment(self, widget, wtype, align, line):
        if wtype not in ("textbox", "textarea"):
            raise SEPLRuntimeError(
                f"Cannot align text on this control", line,
                correction="Alignment works on text boxes and text areas")
        amap = {
            "left": wx.TEXT_ALIGNMENT_LEFT,
            "right": wx.TEXT_ALIGNMENT_RIGHT,
            "center": wx.TEXT_ALIGNMENT_CENTRE,
        }
        flag = amap.get(align)
        if flag is None:
            raise SEPLRuntimeError(
                f"Unknown alignment '{align}'", line,
                correction="Use aligned left, aligned right or aligned center")
        style = widget.GetWindowStyleFlag()
        already = False
        if flag == wx.TEXT_ALIGNMENT_RIGHT:
            already = bool(style & wx.TE_RIGHT)
        elif flag == wx.TEXT_ALIGNMENT_CENTRE:
            already = bool(style & wx.TE_CENTER)
        else:
            already = not (style & (wx.TE_RIGHT | wx.TE_CENTER))
        if already:
            return
        self._recreate_textctrl_aligned(widget, flag, line)

    def _recreate_textctrl_aligned(self, widget, flag, line):
        # wx can only set text alignment when the control is created
        # (wx.TE_RIGHT / wx.TE_CENTER), so rebuild the control with the new
        # style, keeping its value, font, colours, sizer slot and events
        wname = None
        for nm, w in self.widgets.items():
            if w is widget:
                wname = nm
                break
        style = widget.GetWindowStyleFlag()
        style &= ~(wx.TE_RIGHT | wx.TE_CENTER)
        if flag == wx.TEXT_ALIGNMENT_RIGHT:
            style |= wx.TE_RIGHT
        elif flag == wx.TEXT_ALIGNMENT_CENTRE:
            style |= wx.TE_CENTER
        parent = widget.GetParent()
        if parent is None:
            raise SEPLRuntimeError(
                "Cannot align text on a control with no parent", line)
        value = widget.GetValue()
        size = widget.GetSize()
        min_size = widget.GetMinSize()
        max_size = widget.GetMaxSize()
        font = widget.GetFont()
        fg = widget.GetForegroundColour()
        bg = widget.GetBackgroundColour()
        editable = True
        if hasattr(widget, "IsEditable"):
            try:
                editable = bool(widget.IsEditable())
            except Exception:
                editable = True
        old_records = self.event_records.pop(id(widget), [])
        new = wx.TextCtrl(parent, value=value, size=size, style=style)
        if not editable and hasattr(new, "SetEditable"):
            new.SetEditable(False)
        new.SetMinSize(min_size)
        new.SetMaxSize(max_size)
        new.SetFont(font)
        new.SetForegroundColour(fg)
        new.SetBackgroundColour(bg)
        new.SetPosition(widget.GetPosition())
        sizer = parent.GetSizer()
        if sizer is not None:
            item = sizer.GetItem(widget)
            if item is not None:
                prop = item.GetProportion()
                flags = item.GetFlag()
                border = item.GetBorder()
                sizer.Detach(widget)
                sizer.Add(new, prop, flags, border)
        widget.Destroy()
        if wname is not None:
            self.widgets[wname] = new
            self.widget_types[wname] = "textbox" \
                if not (style & wx.TE_MULTILINE) else "textarea"
        for rec in old_records:
            self._bind_control_event(new, rec[3], rec[0], rec[1], rec[2],
                                     rec[5], rec[4])
        self._relayout_top(new)

    def _resolve_widget_name(self, name: str, env: Dict[str, Any]) -> str:
        if name in self.widgets or name in self.windows:
            return name
        val = env.get(name)
        if val is None:
            val = self.globals.get(name)
        if isinstance(val, str) and (val in self.widgets
                                 or val in self.windows
                                 or val in self.tree_items):
            return val
        return name

    def _resolve_container(self, name: str, env: Dict[str, Any], line: int = 0):
        if name in env:
            return env[name]
        if name in self.globals:
            return self.globals[name]
        raise SEPLRuntimeError(f"'{name}' has not been defined", line)

    def _to_text(self, val: Any) -> str:
        if val is None:
            return "nothing"
        if isinstance(val, bool):
            return "true" if val else "false"
        return str(val)

    def _truthy(self, val: Any) -> bool:
        return bool(val)

    def assign_target(self, target: Node, val: Any, env: Dict[str, Any]):
        if isinstance(target, Identifier):
            env[target.name] = val
        elif isinstance(target, AttributeAccess):
            obj = self.eval(target.obj, env)
            if isinstance(obj, SEPLObject):
                obj.properties[target.attr] = val
            else:
                raise SEPLRuntimeError("Cannot assign attribute on non-object", target.line)

    def _call_constructor(self, obj: SEPLObject, args: List[Node],
                          kwargs_nodes: Dict[str, Node],
                          env: Dict[str, Any], line: int):
        ctor = obj.class_def.constructor
        if ctor is None:
            return
        pos_args = [self.eval(a, env) for a in args]
        kw_args = {k: self.eval(v, env) for k, v in kwargs_nodes.items()}
        bound = self._bind_arguments(ctor.params, pos_args, kw_args, env, line)
        local = dict(obj.properties)
        local.update(bound)
        try:
            for n in ctor.body:
                self.execute(n, local)
        except ReturnSignal:
            pass
        for k in obj.properties:
            if k in local:
                obj.properties[k] = local[k]

    def eval(self, node: Node, env: Dict[str, Any]) -> Any:
        t = type(node)
        if t is Identifier:
            name = node.name
            try:
                return env[name]
            except KeyError:
                pass
            g = self.globals
            if name in g:
                return g[name]
            raise SEPLRuntimeError(
                f"The name `{name}` has not been defined.", node.line,
                correction="Assign a value to the variable before using it",
                col=getattr(node, "col", None), code="E2000"
            )
        if t is Literal:
            return node.value
        if t is BinOp:
            return self.eval_binop(node, env)
        if t is CallExpr:
            return self.eval_call(node, env)
        if t is ListAccess:
            lst = self.eval(node.target, env)
            idx = int(self.eval(node.index, env)) - 1
            if idx < 0 or idx >= len(lst):
                raise SEPLRuntimeError(
                    f"Item {idx+1} does not exist in this list.", node.line
                )
            return lst[idx]
        if t is UnaryOp:
            if node.op == "not":
                return not self._truthy(self.eval(node.operand, env))
            if node.op == "-":
                return -self.eval(node.operand, env)
        if t is ListLiteral:
            ev = self.eval
            return [ev(i, env) for i in node.items]
        if t is DictLiteral:
            ev = self.eval
            return {ev(k, env): ev(v, env) for k, v in node.items}
        if t is MethodCall:
            return self.eval_method_call(node, env)
        if isinstance(node, Literal):
            return node.value
        if isinstance(node, ListFirst):
            lst = self.eval(node.target, env)
            if not lst:
                raise SEPLRuntimeError("List is empty", node.line)
            return lst[0]
        if isinstance(node, ListLast):
            lst = self.eval(node.target, env)
            if not lst:
                raise SEPLRuntimeError("List is empty", node.line)
            return lst[-1]
        if isinstance(node, ListCount):
            lst = self.eval(node.target, env)
            return len(lst)
        if isinstance(node, IndexGet):
            base = self.eval(node.target, env)
            idx = self.eval(node.index, env)
            if isinstance(base, dict):
                if idx not in base:
                    raise SEPLRuntimeError(
                        f"Key '{idx}' not found in dictionary", node.line)
                return base[idx]
            if isinstance(base, list):
                i = int(idx)
                if i < 0 or i >= len(base):
                    raise SEPLRuntimeError(
                        f"Index {i + 1} is out of range "
                        f"({len(base)} items)", node.line)
                return base[i]
            raise SEPLRuntimeError(
                "Only lists and dictionaries support [index]", node.line)
        if isinstance(node, DictGet):
            key = self.eval(node.key, env)
            if node.dict_var in env:
                d = env[node.dict_var]
            elif node.dict_var in self.globals:
                d = self.globals[node.dict_var]
            else:
                raise SEPLRuntimeError(
                    f"'{node.dict_var}' is not defined", node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(
                    f"'{node.dict_var}' is not a dictionary", node.line)
            if key not in d:
                raise SEPLRuntimeError(f"Key '{key}' not found in dictionary", node.line)
            return d[key]
        if isinstance(node, DictContains):
            key = self.eval(node.key, env)
            if node.dict_var in env:
                d = env[node.dict_var]
            elif node.dict_var in self.globals:
                d = self.globals[node.dict_var]
            else:
                d = ""
            if isinstance(d, dict):
                return key in d
            return str(key) in str(d)
        if isinstance(node, DictKeys):
            if node.dict_var in env:
                d = env[node.dict_var]
            elif node.dict_var in self.globals:
                d = self.globals[node.dict_var]
            else:
                raise SEPLRuntimeError(
                    f"'{node.dict_var}' is not defined", node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(f"'{node.dict_var}' is not a dictionary", node.line)
            return list(d.keys())
        if isinstance(node, DictValues):
            if node.dict_var in env:
                d = env[node.dict_var]
            elif node.dict_var in self.globals:
                d = self.globals[node.dict_var]
            else:
                raise SEPLRuntimeError(f"'{node.dict_var}' is not defined", node.line)
            if not isinstance(d, dict):
                raise SEPLRuntimeError(f"'{node.dict_var}' is not a dictionary", node.line)
            return list(d.values())
        if isinstance(node, DictHasKey):
            key = self.eval(node.key, env)
            if node.dict_var in env:
                d = env[node.dict_var]
            elif node.dict_var in self.globals:
                d = self.globals[node.dict_var]
            else:
                d = ""
            if isinstance(d, dict):
                return key in d
            return str(key) in str(d)
        if isinstance(node, ReadCaret):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{cname}' not found", node.line)
            wtype = self.widget_types.get(cname, "")
            if wtype in ("codeeditor", "markdowneditor"):
                if node.part == "line":
                    return widget.GetCurrentLine() + 1
                return widget.GetColumn(widget.GetCurrentPos()) + 1
            if wtype in ("textbox", "textarea"):
                pos = widget.GetInsertionPoint()
                xy = widget.PositionToXY(pos)
                if xy is None:
                    return 1
                if node.part == "line":
                    return xy[1] + 1
                return xy[0] + 1
            raise SEPLRuntimeError(
                f"'{cname}' has no caret position", node.line)
        if isinstance(node, MenuLabelText):
            return self.last_menu_label
        if isinstance(node, ReadControlText):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{cname}' not found", node.line)
            self._check_widget_window_alive(widget, cname, node.line)
            wtype = self.widget_types.get(cname, "")
            if wtype == "statusbar":
                return widget.GetStatusText()
            if wtype == "notebook":
                return widget.GetPageText(widget.GetSelection())
            if wtype == "listview":
                selected = widget.GetFirstSelected()
                if selected == -1:
                    return None
                return widget.GetItemText(selected, 0)
            if wtype == "tree":
                selected = widget.GetSelection()
                if not selected.IsOk() or selected == widget.GetRootItem():
                    return None
                return widget.GetItemText(selected)
            if wtype == "datepicker":
                d = _date_widget_get(widget)
                if isinstance(d, str):
                    return d
                fmt = getattr(widget, "_sepl_date_format", "%Y-%m-%d")
                try:
                    return d.Format(fmt)
                except Exception:
                    return "%04d-%02d-%02d" % (d.GetYear(), d.GetMonth() + 1,
                                               d.GetDay())
            if wtype == "timepicker":
                d = widget.GetValue()
                if isinstance(d, str):
                    return d
                return "%02d:%02d" % (d.GetHour(), d.GetMinute())
            if wtype == "calendar":
                d = _date_widget_get(widget)
                if isinstance(d, str):
                    return d
                fmt = getattr(widget, "_sepl_date_format", "%Y-%m-%d")
                try:
                    return d.Format(fmt)
                except Exception:
                    return "%04d-%02d-%02d" % (d.GetYear(), d.GetMonth() + 1,
                                               d.GetDay())
            if wtype == "fontpicker":
                return widget.GetSelectedFont().GetFaceName()
            if wtype == "colorpicker":
                c = widget.GetColour()
                return "#%02X%02X%02X" % (c.Red(), c.Green(), c.Blue())
            if wtype in ("textbox", "textarea", "dropdown",
                         "codeeditor", "markdowneditor"):
                return widget.GetValue()
            if wtype in ("label", "button"):
                return widget.GetLabel()
            if wtype == "listbox":
                sel = widget.GetSelection()
                if sel == wx.NOT_FOUND:
                    return ""
                return widget.GetString(sel)
            if wtype == "image":
                return self.widget_paths.get(cname, "")
            return widget.GetLabel()
        if isinstance(node, AutofitWindow):
            win = self._find_window(node.window)
            sizer = win.GetSizer()
            if sizer is not None:
                sizer.Fit(win)
                sizer.SetSizeHints(win)
            return None
        if isinstance(node, GotoLine):
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{node.control}' not found", node.line)
            lineno = int(self.eval(node.line_node, env))
            widget.GotoLine(max(0, lineno - 1))
            widget.SetFocus()
            widget.EnsureCaretVisible()
            return None
        if isinstance(node, ReadWindowInfo):
            cname = self._resolve_widget_name(node.target, env)
            widget = (self.widgets.get(cname)
                      if node.which == "scroll" else None)
            if widget is None and node.which == "scroll" \
                    and cname in self.layouts:
                widget = self.layouts[cname].get("container")
            if widget is not None:
                vs = widget.GetViewStart()
                return self._new_list([vs[0], vs[1]])
            win = self._find_window(cname)
            if node.which == "position":
                p = win.GetPosition()
                return self._new_list([p.x, p.y])
            sz = win.GetSize()
            return self._new_list([sz.x, sz.y])
        if isinstance(node, ReadWindowState):
            win = self._find_window(node.target)
            if node.which == "maximized":
                return bool(win.IsMaximized())
            return bool(win.IsIconized())
        if isinstance(node, ReadCanvasMouse):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            pos = getattr(widget, "_sepl_mouse", (0, 0))
            return self._new_list([int(pos[0]), int(pos[1])])

        if isinstance(node, ReadCanvasKey):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            if node.what == "shift":
                return bool(getattr(widget, "_sepl_shift", False))
            key = int(getattr(widget, "_sepl_key", 0))
            widget._sepl_key = 0
            return key

        if isinstance(node, ReadItemCount):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            wtype = self.widget_types.get(cname)
            if wtype in ("listbox", "dropdown"):
                return widget.GetCount()
            if wtype == "listview":
                return widget.GetItemCount()
            if wtype == "notebook":
                return widget.GetPageCount()
            if wtype == "tree":
                return widget.GetCount()
            raise SEPLRuntimeError(
                f"{node.target!r} has no item count", node.line)
        if isinstance(node, ReadSelectedRow):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(
                    f"Control {node.target!r} not found", node.line)
            wtype = self.widget_types.get(cname)
            if wtype == "listview":
                sel = widget.GetFirstSelected()
                if sel == -1:
                    return None
                if node.which == "row":
                    return self._new_list([
                        widget.GetItemText(sel, c)
                        for c in range(widget.GetColumnCount())])
                if node.which == "number":
                    return sel + 1
                return widget.GetItemText(sel, 0)
            if wtype == "listbox":
                sel = widget.GetSelection()
                if sel == wx.NOT_FOUND:
                    return None if node.which != "text" else ""
                if node.which == "row":
                    return self._new_list([widget.GetString(sel)])
                if node.which == "number":
                    return sel + 1
                return widget.GetString(sel)
            if wtype == "tree":
                item = widget.GetSelection()
                if not item.IsOk() or item == widget.GetRootItem():
                    return None
                return widget.GetItemText(item)
            if wtype == "notebook":
                sel = widget.GetSelection()
                return None if sel == wx.NOT_FOUND else sel + 1
            raise SEPLRuntimeError(
                f"{node.target!r} has no selected row", node.line)
        if isinstance(node, ReadStatusField):
            cname = self._resolve_widget_name(node.target, env)
            widget = self.widgets.get(cname)
            if widget is None or self.widget_types.get(cname) != "statusbar":
                raise SEPLRuntimeError(
                    f"{node.target!r} is not a statusbar", node.line)
            field = int(self.eval(node.field, env)) - 1
            if field < 0 or field >= widget.GetFieldsCount():
                raise SEPLRuntimeError(
                    f"Field {field + 1} does not exist on {node.target!r}",
                    node.line)
            return widget.GetStatusText(field)
        if isinstance(node, ReadClipboard):
            self._ensure_app(node.line)
            clip = wx.Clipboard.Get()
            data = wx.TextDataObject()
            got = ""
            if clip.Open():
                if clip.GetData(data):
                    got = data.GetText()
                clip.Close()
            return got
        if isinstance(node, ReadMousePosition):
            pos = wx.GetMousePosition()
            return self._new_list([pos.x, pos.y])
        if isinstance(node, ReadDroppedFiles):
            return self._new_list(list(self.dropped_files))
        if isinstance(node, ReadDialogResult):
            return self.modal_result
        if isinstance(node, (ReadControlValue, ReadSelection)):
            mname = node.control
            if mname not in self.menu_items and mname in env:
                cand = env.get(mname)
                if isinstance(cand, str) and cand in self.menu_items:
                    mname = cand
            if mname in self.menu_items:
                if isinstance(node, ReadControlValue):
                    item = self.menu_items[mname]
                    if item.IsCheckable() \
                            or self.menu_item_radio.get(mname):
                        return bool(item.IsChecked())
                    raise SEPLRuntimeError(
                        f"Menu item '{node.control}' has no value "
                        "(only checkable menu items do)", node.line)
                raise SEPLRuntimeError(
                    f"'{node.control}' is a menu item and has no selection",
                    node.line)
            cname = self._resolve_widget_name(node.control, env)
            widget = self.widgets.get(cname)
            if widget is None:
                raise SEPLRuntimeError(f"Control '{cname}' not found", node.line)
            wtype = self.widget_types.get(cname, "")
            if wtype == "tristate":
                st = widget.Get3StateValue()
                if st == wx.CHK_UNDETERMINED:
                    return "unknown"
                return st == wx.CHK_CHECKED
            if wtype == "radiobutton":
                return bool(widget.GetValue())
            if wtype == "datepicker":
                d = _date_widget_get(widget)
                if isinstance(d, str):
                    return d
                fmt = getattr(widget, "_sepl_date_format", "%Y-%m-%d")
                try:
                    return d.Format(fmt)
                except Exception:
                    return "%04d-%02d-%02d" % (d.GetYear(), d.GetMonth() + 1,
                                               d.GetDay())
            if wtype == "timepicker":
                d = widget.GetValue()
                if isinstance(d, str):
                    return d
                return "%02d:%02d" % (d.GetHour(), d.GetMinute())
            if wtype == "calendar":
                d = _date_widget_get(widget)
                if isinstance(d, str):
                    return d
                fmt = getattr(widget, "_sepl_date_format", "%Y-%m-%d")
                try:
                    return d.Format(fmt)
                except Exception:
                    return "%04d-%02d-%02d" % (d.GetYear(), d.GetMonth() + 1,
                                               d.GetDay())
            if wtype == "fontpicker":
                return widget.GetSelectedFont().GetFaceName()
            if wtype == "colorpicker":
                c = widget.GetColour()
                return "#%02X%02X%02X" % (c.Red(), c.Green(), c.Blue())
            if wtype == "checkbox":
                return bool(widget.GetValue())
            if wtype == "notebook":
                return widget.GetSelection() + 1
            if wtype == "listview":
                selected = widget.GetFirstSelected()
                if selected == -1:
                    return None
                return widget.GetItemText(selected, 0)
            if wtype == "tree":
                selected = widget.GetSelection()
                if not selected.IsOk() or selected == widget.GetRootItem():
                    return None
                return widget.GetItemText(selected)
            if wtype in ("slider", "spinner", "progressbar"):
                return widget.GetValue()
            if wtype == "dropdown":
                return widget.GetValue()
            if wtype == "listbox":
                sel = widget.GetSelection()
                if sel == wx.NOT_FOUND:
                    return ""
                return widget.GetString(sel)
            return widget.GetValue()
        if isinstance(node, FileOpenDialog):
            self._ensure_app(node.line)
            dlg = wx.FileDialog(self._dialog_parent(), "Open file",
                                style=wx.FD_OPEN | wx.FD_FILE_MUST_EXIST)
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetPath()
            return ""
        if isinstance(node, FileSaveDialog):
            self._ensure_app(node.line)
            dlg = wx.FileDialog(self._dialog_parent(), "Save file",
                                style=wx.FD_SAVE | wx.FD_OVERWRITE_PROMPT)
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetPath()
            return ""
        if isinstance(node, FolderDialog):
            self._ensure_app(node.line)
            dlg = wx.DirDialog(self._dialog_parent(), "Choose a folder")
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetPath()
            return ""
        if isinstance(node, ColorDialog):
            self._ensure_app(node.line)
            dlg = wx.ColourDialog(self._dialog_parent())
            if dlg.ShowModal() == wx.ID_OK:
                c = dlg.GetColourData().GetColour()
                return "#%02x%02x%02x" % (c.Red(), c.Green(), c.Blue())
            return None
        if isinstance(node, InputDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            if node.typed == "number":
                dlg = wx.NumberEntryDialog(self._dialog_parent(), prompt, "",
                                           "SEPL", 0, -1000000, 1000000)
                if dlg.ShowModal() == wx.ID_OK:
                    return dlg.GetValue()
                return None
            dlg = wx.TextEntryDialog(self._dialog_parent(), prompt, "SEPL")
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetValue()
            return None
        if isinstance(node, QuestionDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            result = wx.MessageDialog(self._dialog_parent(), prompt, "SEPL",
                                      wx.YES_NO | wx.ICON_QUESTION).ShowModal()
            return result in (getattr(wx, "YES", None),
                              getattr(wx, "ID_YES", None), 5103)
        if isinstance(node, OkCancelDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            result = wx.MessageDialog(self._dialog_parent(), prompt, "SEPL",
                                      wx.OK | wx.CANCEL | wx.ICON_QUESTION).ShowModal()
            return result in (getattr(wx, "OK", None),
                              getattr(wx, "ID_OK", None), 5100)
        if isinstance(node, YesNoCancelDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            result = wx.MessageDialog(self._dialog_parent(), prompt, "SEPL",
                                      wx.YES_NO | wx.CANCEL | wx.ICON_QUESTION).ShowModal()
            if result in (getattr(wx, "YES", None), getattr(wx, "ID_YES", None),
                          5103):
                return "yes"
            if result in (getattr(wx, "NO", None), getattr(wx, "ID_NO", None),
                          5104):
                return "no"
            return "cancel"
        if isinstance(node, RetryCancelDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            result = wx.MessageDialog(self._dialog_parent(), prompt, "SEPL",
                                      wx.OK | wx.CANCEL | wx.ICON_WARNING).ShowModal()
            if result in (getattr(wx, "OK", None),
                          getattr(wx, "ID_OK", None), 5100):
                return "retry"
            return "cancel"
        if isinstance(node, StyledMessageBox):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            icons = {"warning": wx.ICON_WARNING,
                     "error": wx.ICON_ERROR,
                     "information": wx.ICON_INFORMATION}
            style = wx.OK | wx.CANCEL | icons.get(node.kind, wx.ICON_INFORMATION)
            result = wx.MessageDialog(self._dialog_parent(), prompt, "SEPL",
                                      style).ShowModal()
            return result in (getattr(wx, "OK", None),
                              getattr(wx, "ID_OK", None), 5100)
        if isinstance(node, PasswordDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            dlg = wx.TextEntryDialog(self._dialog_parent(), prompt, "SEPL",
                                     style=wx.TE_PASSWORD)
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetValue()
            return None
        if isinstance(node, MultiLineDialog):
            self._ensure_app(node.line)
            prompt = self._to_text(self.eval(node.prompt, env))
            dlg = wx.TextEntryDialog(self._dialog_parent(), prompt, "SEPL",
                                     style=wx.TE_MULTILINE)
            if dlg.ShowModal() == wx.ID_OK:
                return dlg.GetValue()
            return None
        if isinstance(node, ChoiceDialog):
            self._ensure_app(node.line)
            choices = self.eval(node.choices, env)
            if not isinstance(choices, list):
                choices = [choices]
            choices = [self._to_text(c) for c in choices]
            prompt = self._to_text(self.eval(node.prompt, env))
            dlg = wx.SingleChoiceDialog(self._dialog_parent(), prompt, "SEPL",
                                        choices)
            if dlg.ShowModal() == wx.ID_OK:
                sel = dlg.GetStringSelection()
                if not sel:
                    idx = dlg.GetSelection()
                    if idx is not None and 0 <= idx < len(choices):
                        return choices[idx]
                return sel
            return None
        if isinstance(node, Convert):
            val = self.eval(node.value, env)
            try:
                if node.target_type == "number":
                    if isinstance(val, str):
                        return float(val) if "." in val else int(val)
                    return val
                elif node.target_type == "text":
                    return self._to_text(val)
                elif node.target_type == "decimal":
                    return float(val)
                elif node.target_type == "whole":
                    return int(float(val)) if isinstance(val, str) \
                        else int(val)
                elif node.target_type == "boolean":
                    if isinstance(val, str):
                        if val.lower() in ("true", "yes", "1"):
                            return True
                        if val.lower() in ("false", "no", "0"):
                            return False
                        raise ValueError()
                    return bool(val)
            except (ValueError, TypeError):
                raise SEPLRuntimeError(
                    f"Cannot convert '{val}' to {node.target_type}", node.line
                )
        if isinstance(node, FileRead):
            path = self.eval(node.path, env)
            try:
                with open(path, "r", encoding="utf-8") as f:
                    return f.read()
            except OSError as e:
                raise SEPLRuntimeError(str(e), node.line)
        if isinstance(node, FileExists):
            path = self.eval(node.path, env)
            return os.path.exists(path)
        if isinstance(node, AttributeAccess):
            obj = self.eval(node.obj, env)
            if isinstance(obj, PyModule):
                return obj.get_attr(node.attr)
            if isinstance(obj, (list, tuple)):
                if node.attr == "count":
                    return len(obj)
                if node.attr == "first":
                    return obj[0] if obj else None
                if node.attr == "last":
                    return obj[-1] if obj else None
                if node.attr == "isEmpty":
                    return len(obj) == 0
            if isinstance(obj, dict) and node.attr in obj:
                return obj[node.attr]
            if isinstance(obj, SEPLObject):
                if node.attr in obj.properties:
                    return obj.properties[node.attr]
                if node.attr in obj.methods:
                    return BoundMethod(obj, obj.methods[node.attr], self)
            if hasattr(obj, node.attr):
                return _wrap_py_value(getattr(obj, node.attr))
            raise SEPLRuntimeError(f"Attribute '{node.attr}' not found", node.line)
        if isinstance(node, OpenDatabase):
            path = self.eval(node.path, env)
            conn = sqlite3.connect(path)
            conn.execute("PRAGMA foreign_keys = ON")
            conn.commit()
            if node.var_name:
                self.databases[node.var_name] = conn
                self.last_database = node.var_name
                env[node.var_name] = conn
            else:
                self.databases["__anon__"] = conn
                self.last_database = "__anon__"
            return conn
        if isinstance(node, FindAll):
            conn = self._get_db(node.database, env)
            cur = conn.execute(f"SELECT * FROM {_safe_ident(node.table, node.line)}")
            cols = [d[0] for d in cur.description]
            rows = cur.fetchall()
            return [dict(zip(cols, r)) for r in rows]
        if isinstance(node, FindRecords):
            return self._find_records(node, env)
        if isinstance(node, ParameterisedQuery):
            rows = self._run_parameterised_query(node, env)
            env["queryResult"] = rows
            return rows
        if isinstance(node, Ask):
            return self._perform_ask(node, env)
        raise SEPLRuntimeError(
            f"Cannot evaluate node {type(node).__name__}", node.line
        )

    def eval_method_call(self, node: MethodCall, env: Dict[str, Any]) -> Any:
        if isinstance(node.obj, Identifier) and node.obj.name in self.modules:
            mod = self.modules[node.obj.name]
            task = mod.tasks.get(node.method)
            if task is None:
                raise SEPLRuntimeError(
                    f"Task '{node.method}' not found in module '{node.obj.name}'", node.line
                )
            pos_args = [self.eval(a, env) for a in node.args]
            kw_args = {k: self.eval(v, env) for k, v in node.kwargs.items()}
            return self.call_task(task, pos_args, kw_args, env, node.line)
        obj = self.eval(node.obj, env)
        pos_args = [self.eval(a, env) for a in node.args]
        kw_args = {k: self.eval(v, env) for k, v in node.kwargs.items()}
        if isinstance(obj, SEPLObject):
            method = obj.get_method(node.method)
            if method is None:
                raise SEPLRuntimeError(
                    f"Method '{node.method}' not found on object", node.line
                )
            return self._run_method(obj, method, pos_args, kw_args, env, node.line)
        if isinstance(obj, PyModule):
            attr = obj.get_attr(node.method)
            if isinstance(attr, PyCallable):
                return attr.call(pos_args, kw_args)
            return attr
        if isinstance(obj, dict) and node.method in obj:
            return obj[node.method]
        attr = getattr(obj, node.method, None)
        if attr is not None and callable(attr):
            fn = _wrap_py_value(attr)
            if isinstance(fn, PyCallable):
                return fn.call(pos_args, kw_args)
            return fn
        raise SEPLRuntimeError(
            f"Cannot call method '{node.method}' on {type(obj).__name__}", node.line
        )

    def _bind_arguments(self, params: List[Tuple[str, Optional[Node]]],
                        args: List[Any], kwargs: Dict[str, Any],
                        env: Dict[str, Any], line: int) -> Dict[str, Any]:
        local = {}
        if not kwargs:
            nparams = len(params)
            if len(args) > nparams:
                raise SEPLRuntimeError(
                    f"Too many arguments: expected at most {len(params)}, got {len(args)}",
                    line
                )
            i = 0
            nargs = len(args)
            for pname, default in params:
                if i < nargs:
                    local[pname] = args[i]
                    i += 1
                elif default is None:
                    raise SEPLRuntimeError(
                        f"Missing argument for parameter '{pname}'", line
                    )
                else:
                    local[pname] = self.eval(default, env)
            return local
        param_names = [p for p, _ in params]
        if len(args) > len(params):
            raise SEPLRuntimeError(
                f"Too many arguments: expected at most {len(params)}, got {len(args)}",
                line
            )
        for i, val in enumerate(args):
            local[param_names[i]] = val
        for k, v in kwargs.items():
            if k not in param_names:
                raise SEPLRuntimeError(
                    f"Unknown parameter '{k}'", line,
                    correction=f"Valid parameters: {', '.join(param_names)}"
                )
            if k in local:
                raise SEPLRuntimeError(
                    f"Parameter '{k}' given both positionally and by name", line
                )
            local[k] = v
        for pname, default in params:
            if pname not in local:
                if default is None:
                    raise SEPLRuntimeError(
                        f"Missing argument for parameter '{pname}'", line
                    )
                local[pname] = self.eval(default, env)
        return local

    def _run_method(self, obj: SEPLObject, method: TaskDef, args: List[Any],
                    kwargs: Optional[Dict[str, Any]] = None,
                    env: Optional[Dict[str, Any]] = None,
                    line: int = 0) -> Any:
        kwargs = kwargs or {}
        env = env or self.globals
        local = dict(obj.properties)
        bound = self._bind_arguments(method.params, args, kwargs, env, line)
        local.update(bound)
        self._task_stack.append(method.name)
        try:
            exec_ = self.execute
            for n in method.body:
                exec_(n, local)
        except SEPLError as e:
            if e.task_stack is None:
                e.task_stack = []
            if len(e.task_stack) < 50:
                e.task_stack.append((method.name, line))
            raise
        except ReturnSignal as r:
            return r.value
        finally:
            if self._task_stack and self._task_stack[-1] == method.name:
                self._task_stack.pop()
        for k in obj.properties:
            if k in local:
                obj.properties[k] = local[k]
        return None

    def eval_binop(self, node: BinOp, env: Dict[str, Any]) -> Any:
        op = node.op
        if op == "and":
            return bool(self.eval(node.left, env)) and bool(self.eval(node.right, env))
        if op == "or":
            return bool(self.eval(node.left, env)) or bool(self.eval(node.right, env))
        ev = self.eval
        gl = self.globals
        ln = node.left
        if type(ln) is Identifier:
            name = ln.name
            try:
                left = env[name]
            except KeyError:
                if name in gl:
                    left = gl[name]
                else:
                    raise SEPLRuntimeError(
                        f"The name `{name}` has not been defined.", ln.line,
                        correction="Assign a value to the variable before using it",
                        col=getattr(ln, "col", None), code="E2000"
                    )
        else:
            left = ev(ln, env)
        rn = node.right
        if type(rn) is Identifier:
            name = rn.name
            try:
                right = env[name]
            except KeyError:
                if name in gl:
                    right = gl[name]
                else:
                    raise SEPLRuntimeError(
                        f"The name `{name}` has not been defined.", rn.line,
                        correction="Assign a value to the variable before using it",
                        col=getattr(rn, "col", None), code="E2000"
                    )
        else:
            right = ev(rn, env)
        try:
            if op == "+":
                if isinstance(left, str) or isinstance(right, str):
                    return self._to_text(left) + self._to_text(right)
                return left + right
            if op == "-":
                return left - right
            if op == "*":
                return left * right
            if op == "/":
                if right == 0:
                    raise SEPLRuntimeError("Cannot divide a number by zero.", node.line,
                                           code="E2010")
                if isinstance(left, int) and isinstance(right, int) and left % right == 0:
                    return left // right
                return left / right
            if op == "%":
                return left % right
            if op == "^":
                return left ** right
            if op == "==":
                return left == right
            if op == "!=":
                return left != right
            if op == ">":
                return left > right
            if op == "<":
                return left < right
            if op == ">=":
                return left >= right
            if op == "<=":
                return left <= right
            if op == "contains":
                return right in left
            if op == "hasKey":
                return isinstance(left, dict) and right in left
        except TypeError:
            raise SEPLRuntimeError(
                "Expected a number but received text.", node.line,
                correction="Ensure both operands are numbers", code="E2020"
            )
        raise SEPLRuntimeError(f"Unknown operator '{op}'", node.line)

    def eval_call(self, node: CallExpr, env: Dict[str, Any]) -> Any:
        pos_args = [self.eval(a, env) for a in node.args]
        kw_args = {k: self.eval(v, env) for k, v in node.kwargs.items()}

        if node.module:
            if node.module in self.modules:
                mod = self.modules[node.module]
                task = mod.tasks.get(node.name)
                if task is None:
                    raise SEPLRuntimeError(
                        f"Task '{node.name}' not found in module '{node.module}'", node.line
                    )
                return self.call_task(task, pos_args, kw_args, env, node.line)
            if node.module in env and isinstance(env[node.module], SEPLObject):
                obj = env[node.module]
                method = obj.get_method(node.name)
                if method is None:
                    raise SEPLRuntimeError(
                        f"Method '{node.name}' not found on object '{node.module}'", node.line
                    )
                return self._run_method(obj, method, pos_args, kw_args, env, node.line)
            py = env.get(node.module) if node.module in env else self.globals.get(node.module)
            if isinstance(py, PyModule):
                attr = py.get_attr(node.name)
                if isinstance(attr, PyCallable):
                    return attr.call(pos_args, kw_args)
                return attr
            raise SEPLRuntimeError(
                f"'{node.module}' is neither a loaded module nor an object", node.line
            )

        if node.name in STDLIB:
            try:
                if kw_args:
                    return STDLIB[node.name](*pos_args, **kw_args)
                return STDLIB[node.name](*pos_args)
            except SEPLError as exc:
                if exc.line is None:
                    exc.line = node.line
                raise

        if node.name in self.tasks:
            return self.call_task(self.tasks[node.name], pos_args, kw_args, env, node.line)

        callee = env.get(node.name) if node.name in env else self.globals.get(node.name)
        if isinstance(callee, PyCallable):
            return callee.call(pos_args, kw_args)
        if callable(callee):
            try:
                result = callee(*pos_args, **kw_args)
            except Exception as e:
                raise SEPLRuntimeError(
                    f"Error calling '{node.name}': {e}", node.line
                )
            return _wrap_py_value(result)

        raise SEPLRuntimeError(
            f"The task `{node.name}` has not been defined.", node.line,
            code="E2001",
            correction="Check the task name is spelled correctly"
        )

    def call_task(self, task: TaskDef, args: List[Any],
                  kwargs: Optional[Dict[str, Any]] = None,
                  env: Optional[Dict[str, Any]] = None,
                  line: int = 0) -> Any:
        kwargs = kwargs or {}
        env = env or self.globals
        local_env = self._bind_arguments(task.params, args, kwargs, env, line)
        self._task_stack.append(task.name)
        try:
            exec_ = self.execute
            for n in task.body:
                exec_(n, local_env)
        except SEPLError as e:
            if e.task_stack is None:
                e.task_stack = []
            if len(e.task_stack) < 50:
                e.task_stack.append((task.name, line))
            raise
        except ReturnSignal as r:
            return r.value
        finally:
            if self._task_stack and self._task_stack[-1] == task.name:
                self._task_stack.pop()
        return None


class BoundMethod:
    def __init__(self, obj: SEPLObject, task: TaskDef, interp: Interpreter):
        self.obj = obj
        self.task = task
        self.interp = interp

    def __call__(self, *args, **kwargs):
        return self.interp._run_method(self.obj, self.task, list(args), kwargs)


class SEPLModule:
    def __init__(self, name: str, interp: Interpreter):
        self.name = name
        self.interp = interp
        self.tasks: Dict[str, TaskDef] = {}
        self.vars: Dict[str, Any] = {}

    def execute_node(self, node: Node):
        if isinstance(node, TaskDef):
            self.tasks[node.name] = node
        elif isinstance(node, Assign):
            self.vars[node.target] = node.value

    def call(self, task_name: str, args: List[Any],
             kwargs: Optional[Dict[str, Any]] = None,
             env: Optional[Dict[str, Any]] = None,
             line: int = 0) -> Any:
        if task_name not in self.tasks:
            raise SEPLRuntimeError(f"Task '{task_name}' not found in module '{self.name}'")
        task = self.tasks[task_name]
        return self.interp.call_task(task, args, kwargs or {}, env or {}, line)


# ============================================================================
# STANDARD LIBRARY
# ============================================================================

def _list_directory(path: str = ".") -> list:
    return sorted(os.listdir(path))

def _make_directory(path: str) -> None:
    os.makedirs(path, exist_ok=True)

def _remove_directory(path: str) -> None:
    shutil.rmtree(path)

def _current_directory() -> str:
    return os.getcwd()

def _change_directory(path: str) -> None:
    os.chdir(path)

def _copy_file(src: str, dst: str) -> None:
    shutil.copy2(src, dst)

def _move_file(src: str, dst: str) -> None:
    shutil.move(src, dst)

def _delete_file(path: str) -> None:
    try:
        os.remove(path)
    except FileNotFoundError:
        pass

def _file_size(path: str) -> int:
    return os.path.getsize(path)

def _is_directory(path: str) -> bool:
    return os.path.isdir(path)

def _is_file(path: str) -> bool:
    return os.path.isfile(path)

EDITOR_THEMES = {
    "light": {"bg": "#ffffff", "fg": "#000000", "gutter_bg": "#f0f0f0",
              "gutter_fg": "#666666", "keyword": "#0000ff", "string": "#008800",
              "comment": "#888888", "number": "#aa0000", "class": "#660000",
              "def": "#00007f", "operator": "#444444"},
    "dark": {"bg": "#2e2e2e", "fg": "#f0f0f0", "gutter_bg": "#252526",
             "gutter_fg": "#a0a0a0", "keyword": "#569cd6", "string": "#ce9178",
             "comment": "#6a9955", "number": "#b5cea8", "class": "#4ec9b0",
             "def": "#dcdcaa", "operator": "#d4d4d4"},
    "monokai": {"bg": "#272822", "fg": "#f8f8f2", "gutter_bg": "#3e3d32",
                "gutter_fg": "#909191", "keyword": "#f92672", "string": "#e6db74",
                "comment": "#75715e", "number": "#ae81ff", "class": "#66d9ef",
                "def": "#a6e22e", "operator": "#f8f8f2"},
    "qbasic": {"bg": "#0000a8", "fg": "#ffff55", "gutter_bg": "#000080",
               "gutter_fg": "#ffff55", "keyword": "#ffffff", "string": "#55ffff",
               "comment": "#55ff55", "number": "#ffff55", "class": "#ffffff",
               "def": "#ffffff", "operator": "#ffff55"},
}

PYTHON_KEYWORDS = ("and as assert async await break class continue def del elif else "
                   "except False finally for from global if import in is lambda None "
                   "nonlocal not or pass raise return True try while with yield")

SEPL_KEYWORDS = ("if otherwise repeat times while until each in skip stop define as "
                 "receive return call say set add remove create true false nothing "
                 "and or not list dictionary show close when bind window")

def _sepl_type(val):
    if val is None:
        return "nothing"
    if isinstance(val, bool):
        return "boolean"
    if isinstance(val, (int, float)):
        return "number"
    if isinstance(val, str):
        return "text"
    if isinstance(val, list):
        return "list"
    if isinstance(val, dict):
        return "dictionary"
    return "object"


def _add_months(d, n):
    d = datetime.date.fromisoformat(str(d))
    n = int(n)
    total = d.year * 12 + (d.month - 1) + n
    y, m0 = divmod(total, 12)
    m = m0 + 1
    leap = (y % 4 == 0 and (y % 100 != 0 or y % 400 == 0))
    mdays = [31, 29 if leap else 28, 31, 30, 31, 30,
             31, 31, 30, 31, 30, 31][m - 1]
    return datetime.date(y, m, min(d.day, mdays)).isoformat()


def _days_in_month(d):
    s = str(d)[:7]
    y, m = int(s[:4]), int(s[5:7])
    if m == 12:
        nxt = datetime.date(y + 1, 1, 1)
    else:
        nxt = datetime.date(y, m + 1, 1)
    return (nxt - datetime.date(y, m, 1)).days


def _command_args():
    argv = sys.argv[1:]
    for i, a in enumerate(argv):
        if a.endswith(".se") or a.endswith(".sepl"):
            return argv[i + 1:]
    return []


def _sepl_text(val):
    if val is None:
        return "nothing"
    if isinstance(val, bool):
        return "true" if val else "false"
    return str(val)


def _sepl_to_integer(val):
    try:
        return int(val)
    except (TypeError, ValueError):
        try:
            return int(float(val))
        except (TypeError, ValueError, OverflowError):
            raise SEPLRuntimeError(
                f"Cannot convert {_sepl_text(val)} to a whole number",
                correction="Use a number or numeric text like \"42\"")


def _sepl_to_float(val):
    try:
        return float(val)
    except (TypeError, ValueError):
        raise SEPLRuntimeError(
            f"Cannot convert {_sepl_text(val)} to a number",
            correction="Use a number or numeric text like \"3.5\"")


def _sepl_is_numeric(val):
    if isinstance(val, bool):
        return False
    if isinstance(val, (int, float)):
        return True
    if isinstance(val, str):
        try:
            float(val.strip())
            return True
        except ValueError:
            return False
    return False


def _sepl_sqrt(val):
    try:
        return math.sqrt(float(val))
    except (TypeError, ValueError):
        raise SEPLRuntimeError(
            f"Cannot take the square root of {_sepl_text(val)}",
            correction="Use a non-negative number")
    except OverflowError:
        raise SEPLRuntimeError("Number too large for squareRoot")


def _sepl_char_code(val):
    s = str(val)
    if not s:
        raise SEPLRuntimeError(
            "charCode() needs a non-empty text",
            correction="Give one character, e.g. charCode(\"A\")")
    return ord(s[0])


def _sepl_sum(lst):
    try:
        return sum(lst)
    except TypeError:
        raise SEPLRuntimeError(
            "sum() needs a list of numbers",
            correction="Remove non-number items from the list")


def _sepl_average(lst):
    if not lst:
        raise SEPLRuntimeError(
            "average() of an empty list",
            correction="Check the list has items before averaging")
    try:
        return sum(lst) / len(lst)
    except TypeError:
        raise SEPLRuntimeError(
            "average() needs a list of numbers",
            correction="Remove non-number items from the list")


def _sepl_sorted(lst):
    try:
        return sorted(lst)
    except TypeError:
        raise SEPLRuntimeError(
            "sorted() needs items that can be compared",
            correction="Mixing text and numbers cannot be sorted")


def _sepl_contains(s, sub):
    if isinstance(s, str):
        return str(sub) in s
    return sub in s


def _sepl_split(val, sep):
    s = str(val)
    sep = str(sep)
    if sep == "":
        raise SEPLRuntimeError(
            "split() needs a separator",
            correction='Use a character like "," — use chars() to '
                       "split into single characters")
    return s.split(sep)


STDLIB = {
    # math
    "absolute": lambda x: abs(x),
    "round": lambda x: round(x),
    "minimum": lambda a, b: min(a, b),
    "maximum": lambda a, b: max(a, b),
    "squareRoot": _sepl_sqrt,
    "integer": _sepl_to_integer,
    "float": _sepl_to_float,
    "floor": lambda x: math.floor(x),
    "ceiling": lambda x: math.ceil(x),
    "truncate": lambda x: int(x),
    "clamp": lambda x, lo, hi: max(min(x, hi), lo),
    "randomInteger": lambda lo, hi: random.randint(int(lo), int(hi)),
    "randomDecimal": lambda: random.random(),
    "randomFrom": lambda lst: random.choice(lst),
    "tostring": _sepl_text,
    "tointeger": _sepl_to_integer,
    "tofloat": _sepl_to_float,
    "clock": lambda: time.time(),
    # text
    "length": lambda s: len(s),
    "uppercase": lambda s: str(s).upper(),
    "lowercase": lambda s: str(s).lower(),
    "replace": lambda s, old, new: str(s).replace(old, new),
    "contains": _sepl_contains,
    "newline": lambda: "\n",
    "trim": lambda s: str(s).strip(),
    "split": _sepl_split,
    "startsWith": lambda s, pre: str(s).startswith(pre),
    "endsWith": lambda s, suf: str(s).endswith(suf),
    "position": lambda s, sub, start=0: str(s).find(sub, max(0, int(start) - 1)) + 1,
    "substring": lambda s, start, count: str(s)[max(0, int(start) - 1):max(0, int(start) - 1) + int(count)],
    "lineAt": lambda s, pos: str(s)[:max(0, int(pos))].count("\n") + 1,
    "join": lambda lst, sep: str(sep).join(_sepl_text(x) for x in lst),
    "reverseText": lambda s: str(s)[::-1],
    "repeated": lambda s, n: str(s) * max(0, int(n)),
    "leftOf": lambda s, sub: (str(s).split(str(sub))[0]
                              if str(sub) in str(s) else ""),
    "rightOf": lambda s, sub: (str(s).split(str(sub), 1)[1]
                               if str(sub) in str(s) else ""),
    "padLeft": lambda s, n, ch=" ": str(s).rjust(int(n), (ch or " ")[0]),
    "padRight": lambda s, n, ch=" ": str(s).ljust(int(n), (ch or " ")[0]),
    "countOf": lambda s, sub: str(s).count(str(sub)),
    "chars": lambda s: list(str(s)),
    "charCode": _sepl_char_code,
    "character": lambda n: chr(int(n)),
    "titleCase": lambda s: " ".join(w[:1].upper() + w[1:].lower()
                                    for w in str(s).split()),
    "lines": lambda s: str(s).split("\n"),
    "indexOf": lambda lst, v: (lst.index(v) + 1) if v in lst else 0,
    "runProgram": lambda p: execute_file(p, restore_cwd=True),
    "runJIT": lambda p: jit_execute_file(p),
    "runProgramNewCli": lambda p: _launch_new_cli(p),
    "runJITNewCli": lambda p: _launch_new_cli(p, jit=True),
    "runProgramSilent": lambda p: _launch_silent(p),
    "baseName": lambda p: os.path.basename(str(p)),
    # lists
    "first": lambda lst: lst[0],
    "last": lambda lst: lst[-1],
    "count": lambda lst: len(lst),
    "sum": _sepl_sum,
    "average": _sepl_average,
    "minimumOf": lambda lst: min(lst),
    "maximumOf": lambda lst: max(lst),
    "typeOf": _sepl_type,
    "isNumber": lambda x: isinstance(x, (int, float))
               and not isinstance(x, bool),
    "isText": lambda x: isinstance(x, str),
    "isList": lambda x: isinstance(x, list),
    "isBoolean": lambda x: isinstance(x, bool),
    "isNumeric": _sepl_is_numeric,
    "sorted": _sepl_sorted,
    "reversed": lambda lst: list(reversed(lst)),
    "isDictionary": lambda x: isinstance(x, dict),
    "isNothing": lambda x: x is None,
    # dates
    "today": lambda: datetime.date.today().isoformat(),
    "currentTime": lambda: datetime.datetime.now().isoformat(),
    "addDays": lambda d, n: (datetime.date.fromisoformat(d) + datetime.timedelta(days=n)).isoformat(),
    "weekday": lambda d: datetime.date.fromisoformat(str(d)).strftime("%A"),
    "daysBetween": lambda d1, d2: (datetime.date.fromisoformat(str(d2))
                                   - datetime.date.fromisoformat(str(d1))).days,
    "addMonths": _add_months,
    "addYears": lambda d, n: _add_months(d, int(n) * 12),
    "startOfMonth": lambda d: datetime.date.fromisoformat(str(d))
                    .replace(day=1).isoformat(),
    "daysInMonth": _days_in_month,
    # files
    "readFile": lambda p: open(p, "r", encoding="utf-8").read(),
    "writeFile": lambda p, c: (open(p, "w", encoding="utf-8").write(c), None)[1],
    "fileExists": lambda p: os.path.exists(p),
    # system
    "wait": lambda s: time.sleep(s),
    "exit": lambda code=0: sys.exit(code),
    "getEnvironment": lambda name: os.environ.get(name, ""),
    "osName": lambda: ("windows" if sys.platform.startswith("win")
                       else "mac" if sys.platform == "darwin"
                       else "linux"),
    "homeDir": lambda: os.path.expanduser("~"),
    "tempDir": lambda: tempfile.gettempdir(),
    "pathJoin": lambda *parts: os.path.join(*[str(p) for p in parts]),
    "commandArgs": _command_args,
    "openInBrowser": lambda url: webbrowser.open(str(url)),
    # directory
    "listDirectory": _list_directory,
    "makeDirectory": _make_directory,
    "removeDirectory": _remove_directory,
    "currentDirectory": _current_directory,
    "changeDirectory": _change_directory,
    "copyFile": _copy_file,
    "moveFile": _move_file,
    "deleteFile": _delete_file,
    "fileSize": _file_size,
    "isDirectory": _is_directory,
    "isFile": _is_file,
}


# ============================================================================
# MODULE LOADER
# ============================================================================

def _launch_new_cli(path: str, jit: bool = False):
    target = os.path.abspath(str(path))
    if not os.path.exists(target):
        raise SEPLRuntimeError(f"Cannot run '{path}': the file does not exist")
    sepl_py = os.path.abspath(__file__)
    cmd = [sys.executable, sepl_py]
    if jit:
        cmd.append("--jit")
    cmd.append(target)
    if os.name == "nt":
        flags = getattr(subprocess, "CREATE_NEW_CONSOLE", 0)
        comspec = os.environ.get("COMSPEC", "cmd.exe")
        subprocess.Popen([comspec, "/k"] + cmd,
                         cwd=os.path.dirname(target) or None,
                         creationflags=flags)
        return ""
    execute_file(target, restore_cwd=True)
    return ""


def _launch_silent(path: str):
    target = os.path.abspath(str(path))
    if not os.path.exists(target):
        raise SEPLRuntimeError(f"Cannot run '{path}': the file does not exist")
    sepl_py = os.path.abspath(__file__)
    cmd = [sys.executable, sepl_py, target]
    kwargs = {"cwd": os.path.dirname(target) or None,
              "stdin": subprocess.DEVNULL,
              "stdout": subprocess.DEVNULL,
              "stderr": subprocess.DEVNULL}
    if os.name == "nt":
        kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    else:
        kwargs["start_new_session"] = True
    subprocess.Popen(cmd, **kwargs)
    return ""


def execute_file(path: str, interpreter: Optional[Interpreter] = None,
                 restore_cwd: bool = False):
    abs_path = os.path.abspath(path)
    prev_cwd = os.getcwd()
    try:
        os.chdir(os.path.dirname(abs_path))
    except OSError:
        pass
    try:
        with open(abs_path, "r", encoding="utf-8") as f:
            source = f.read()
        if interpreter is None:
            interpreter = Interpreter()
        interpreter.source_path = abs_path
        interpreter.source_lines = source.splitlines()
        try:
            return execute_source(source, interpreter)
        except SEPLError as exc:
            if getattr(exc, "source_lines", None) is None:
                exc.source_lines = source.splitlines()
            raise
    finally:
        if restore_cwd:
            try:
                os.chdir(prev_cwd)
            except OSError:
                pass


def execute_source(source: str, interpreter: Optional[Interpreter] = None):
    if interpreter is None:
        interpreter = Interpreter()
    lexer = Lexer(source)
    tokens = lexer.tokenize()
    parser = Parser(tokens)
    ast = parser.parse()
    interpreter.run(ast)
    return interpreter


# ============================================================================
# JIT COMPILER -- translate a SEPL program to Python, save it, run it
# ============================================================================
#
# python sepl.py --jit editor.se
#
# Core statements and expressions compile to real Python code. Anything
# not covered by the compiler (GUI statements, dialogs, classes, module
# imports, ...) is emitted as a call back into an embedded interpreter
# via pickled fallback nodes. The compiled module and the interpreter
# share ONE namespace (interp.globals = module globals), so values
# created on either side are visible to the other.

import keyword as _jit_keyword
import pickle as _jit_pickle
import base64 as _jit_base64


def _wx_colour(spec):
    """A wx colour from a name, #rrggbb or 'r g b'."""
    try:
        s = str(spec).strip()
        if s.startswith("#") and len(s) == 7:
            return wx.Colour(int(s[1:3], 16), int(s[3:5], 16),
                             int(s[5:7], 16))
        parts = s.replace(",", " ").split()
        if len(parts) == 3 and all(x.isdigit() for x in parts):
            return wx.Colour(int(parts[0]), int(parts[1]), int(parts[2]))
        c = wx.Colour(s)
        if c.IsOk():
            return c
    except Exception:
        pass
    return wx.Colour(30, 30, 30)


def _canvas_tracked_handler(widget, handler, focus=False):
    """Wrap a canvas event handler so the canvas keeps tracking the mouse
    position even after a SEPL 'when <canvas> clicked/dragged/released'
    binding replaces the built-in tracker bindings."""
    def wrapper(event):
        try:
            pos = event.GetPosition()
            if type(event).__name__ == "ContextMenuEvent":
                if pos.x == -1 and pos.y == -1:
                    pos = None
                else:
                    pos = widget.ScreenToClient(pos)
            if pos is not None:
                widget._sepl_mouse = (pos.x, pos.y)
        except Exception:
            pass
        try:
            widget._sepl_key = int(event.GetKeyCode())
            widget._sepl_shift = bool(event.ShiftDown())
        except Exception:
            pass
        if focus:
            try:
                widget.SetFocus()
            except Exception:
                pass
        handler(event)
    return wrapper


def _paint_canvas(panel, event=None):
    """Repaint a canvas control from its stored draw operations.

    Uses the same painting method as the wx designer: a wx.PaintDC over the
    panel's own background colour, cleared before replaying the draw ops.
    """
    dc = None
    try:
        dc = wx.PaintDC(panel)
    except Exception:
        try:
            dc = wx.AutoBufferedPaintDC(panel)
        except Exception:
            return
    try:
        dc.SetBackground(wx.Brush(panel.GetBackgroundColour()))
    except Exception:
        try:
            dc.SetBackground(wx.Brush(wx.Colour(255, 255, 255)))
        except Exception:
            return
    dc.Clear()
    for op in getattr(panel, "_sepl_ops", []):
        try:
            kind = op.get("kind")
            if kind == "rectangle":
                color = _wx_colour(op["color"])
                dc.SetPen(wx.Pen(color))
                dc.SetBrush(wx.Brush(color) if op["filled"]
                            else wx.TRANSPARENT_BRUSH)
                dc.DrawRectangle(op["x"], op["y"], op["w"], op["h"])
            elif kind == "circle":
                color = _wx_colour(op["color"])
                dc.SetPen(wx.Pen(color))
                dc.SetBrush(wx.Brush(color) if op["filled"]
                            else wx.TRANSPARENT_BRUSH)
                dc.DrawCircle(op["x"], op["y"], op["r"])
            elif kind == "line":
                dc.SetPen(wx.Pen(_wx_colour(op["color"])))
                dc.DrawLine(op["x"], op["y"], op["x2"], op["y2"])
            elif kind == "text":
                dc.SetTextForeground(_wx_colour(op["color"]))
                dc.DrawText(str(op["text"]), op["x"], op["y"])
        except Exception:
            pass


def _wx_date_format(fmt):
    """Convert a SEPL date format (DD-MM-YYYY) to a wx/strftime pattern."""
    out = str(fmt)
    for token, pattern in (("YYYY", "%Y"), ("MM", "%m"),
                           ("DD", "%d"), ("YY", "%y")):
        out = out.replace(token, pattern)
    return out


def _find_wx_class(name):
    """Find a wx control class, importing wx.adv if it lives there."""
    cls = getattr(wx, name, None)
    if cls is not None:
        return cls
    try:
        mod = sys.modules.get("wx.adv")
        if mod is None:
            mod = importlib.import_module("wx.adv")
            sys.modules["wx.adv"] = mod
        if not hasattr(wx, "adv"):
            wx.adv = mod
        return getattr(mod, name, None)
    except Exception:
        return None


def _date_widget_set(widget, d):
    """Set a date on a wx date control: DatePicker/TimePicker use SetValue,
    CalendarCtrl uses SetDate."""
    if hasattr(widget, "SetValue"):
        widget.SetValue(d)
    else:
        widget.SetDate(d)


def _date_widget_get(widget):
    """Read a date from a wx date control, whichever getter it has."""
    if hasattr(widget, "GetValue"):
        return widget.GetValue()
    return widget.GetDate()


class JITCompiler:
    def __init__(self):
        self.nodes = []
        self.out = []
        self.depth = 0
        self.global_names = set()
        self.task_names = set()
        self._uid = 0

    def register(self, node):
        self.nodes.append(node)
        return len(self.nodes) - 1

    def pyname(self, name):
        if _jit_keyword.iskeyword(name) or name in ("print", "globals", "locals"):
            return name + "_"
        return name

    def line(self, text):
        self.out.append("    " * self.depth + text)

    def env_arg(self):
        if self.depth == 0:
            return ""
        return ", {**globals(), **locals()}"

    def fallback_e(self, node):
        return "__E(__N[%d]%s)" % (self.register(node), self.env_arg())

    def fallback_x(self, node):
        self.line("__X(__N[%d]%s)" % (self.register(node), self.env_arg()))

    # ---- expressions ----

    def expr(self, node):
        if isinstance(node, Literal):
            return repr(node.value)
        if isinstance(node, Identifier):
            return self.pyname(node.name)
        if isinstance(node, BinOp):
            op = node.op
            left = self.expr(node.left)
            right = self.expr(node.right)
            if op == "and":
                return "(_jit_truthy(%s) and _jit_truthy(%s))" % (left, right)
            if op == "or":
                return "(_jit_truthy(%s) or _jit_truthy(%s))" % (left, right)
            if op == "+":
                return "_jit_add(%s, %s)" % (left, right)
            if op == "/":
                return "_jit_div(%s, %s)" % (left, right)
            if op == "^":
                return "((%s) ** (%s))" % (left, right)
            if op == "contains":
                return "((%s) in (%s))" % (right, left)
            if op == "hasKey":
                return "(isinstance((%s), dict) and (%s) in (%s))" % (left, right, left)
            return "(%s %s %s)" % (left, op, right)
        if isinstance(node, UnaryOp):
            v = self.expr(node.operand)
            if node.op == "not":
                return "(not _jit_truthy(%s))" % v
            return "(-(%s))" % v
        if isinstance(node, ListLiteral):
            return "[%s]" % ", ".join(self.expr(i) for i in node.items)
        if isinstance(node, DictLiteral):
            return "{%s}" % ", ".join(
                "%s: %s" % (self.expr(k), self.expr(v)) for k, v in node.items)
        if isinstance(node, CallExpr):
            return self.expr_call(node)
        return self.fallback_e(node)

    def cond_expr(self, node):
        if isinstance(node, BinOp) and node.op in (
                "==", "!=", "<", ">", "<=", ">=", "contains",
                "hasKey", "and", "or"):
            return self.expr(node)
        if isinstance(node, UnaryOp) and node.op == "not":
            return self.expr(node)
        return "_jit_truthy(%s)" % self.expr(node)

    def expr_call(self, node):
        if node.module:
            return self.fallback_e(node)
        args = [self.expr(a) for a in node.args]
        kws = ["%s=%s" % (k, self.expr(v)) for k, v in node.kwargs.items()]
        call_args = ", ".join(args + kws)
        if node.name in STDLIB:
            return "_STDLIB[%r](%s)" % (node.name, call_args)
        if node.name in self.task_names:
            return "%s(%s)" % (self.pyname(node.name), call_args)
        return self.fallback_e(node)

    # ---- statements ----

    def stmt(self, node):
        if isinstance(node, Assign):
            if isinstance(node.target, str) and node.target != "__property__":
                self.line("%s = %s" % (self.pyname(node.target),
                                       self.expr(node.value)))
            else:
                self.fallback_x(node)
        elif isinstance(node, Say):
            if node.color or node.color_expr is not None:
                self.fallback_x(node)
            elif node.ending is not None:
                self.line("print(_jit_to_text(%s), end=_jit_to_text(%s), flush=True)"
                          % (self.expr(node.value), self.expr(node.ending)))
            else:
                self.line("print(_jit_to_text(%s))" % self.expr(node.value))
        elif isinstance(node, Cls):
            self.line('print("\\033[2J\\033[H", end="", flush=True)')
        elif isinstance(node, If):
            first = True
            for cond, body in node.branches:
                self.line("%s %s:" %
                          ("if" if first else "elif", self.cond_expr(cond)))
                first = False
                self.depth += 1
                if body:
                    for n in body:
                        self.stmt(n)
                else:
                    self.line("pass")
                self.depth -= 1
            if node.otherwise:
                self.line("else:")
                self.depth += 1
                if node.otherwise:
                    for n in node.otherwise:
                        self.stmt(n)
                else:
                    self.line("pass")
                self.depth -= 1
        elif isinstance(node, RepeatTimes):
            self._uid += 1
            self.line("for _jit_i%d in range(int(%s)):",
                      ) if False else None
            self.out.append("    " * self.depth +
                            "for _jit_i%d in range(int(%s)):" %
                            (self._uid, self.expr(node.count)))
            self.depth += 1
            if node.body:
                for n in node.body:
                    self.stmt(n)
            else:
                self.line("pass")
            self.depth -= 1
        elif isinstance(node, RepeatWhile):
            self.line("while %s:" % self.cond_expr(node.condition))
            self.depth += 1
            if node.body:
                for n in node.body:
                    self.stmt(n)
            else:
                self.line("pass")
            self.depth -= 1
        elif isinstance(node, RepeatUntil):
            self.line("while not %s:" % self.cond_expr(node.condition))
            self.depth += 1
            if node.body:
                for n in node.body:
                    self.stmt(n)
            else:
                self.line("pass")
            self.depth -= 1
        elif isinstance(node, ForEach):
            self.line("for %s in %s:" % (self.pyname(node.var),
                                         self.expr(node.collection)))
            self.depth += 1
            if node.body:
                for n in node.body:
                    self.stmt(n)
            else:
                self.line("pass")
            self.depth -= 1
        elif isinstance(node, Skip):
            self.line("continue")
        elif isinstance(node, StopLoop):
            self.line("break")
        elif isinstance(node, Return):
            self.line("return %s" %
                      (self.expr(node.value) if node.value else "None"))
        elif isinstance(node, CallStatement):
            self.line(self.expr(node.call))
        elif isinstance(node, ListCreate):
            self.line("%s = []" % self.pyname(node.name))
        elif isinstance(node, DictCreate):
            self.line("%s = {}" % self.pyname(node.name))
        elif isinstance(node, ListAdd):
            self.line("%s.append(%s)" % (self.pyname(node.list_var),
                                         self.expr(node.value)))
        elif isinstance(node, ListSetItem):
            self.line("%s[int(%s) - 1] = %s" % (self.pyname(node.list_var),
                                                self.expr(node.index),
                                                self.expr(node.value)))
        elif isinstance(node, ListClear):
            self.line("%s.clear()" % self.pyname(node.list_var))
        elif isinstance(node, ListSort):
            self.line("%s.sort(reverse=%r)" % (self.pyname(node.list_var),
                                               bool(node.reverse)))
        elif isinstance(node, DictSet):
            self.line("%s[%s] = %s" % (self.pyname(node.dict_var),
                                       self.expr(node.key),
                                       self.expr(node.value)))
        elif isinstance(node, TaskDef):
            self.task_def(node)
        elif isinstance(node, Try):
            self.line("try:")
            self.depth += 1
            if node.body:
                for n in node.body:
                    self.stmt(n)
            else:
                self.line("pass")
            self.depth -= 1
            self._uid += 1
            if node.handler_var:
                self.line("except _sepl.SEPLError as _jit_e%d:" % self._uid)
                self.depth += 1
                self.line("%s = str(_jit_e%d)" %
                          (self.pyname(node.handler_var), self._uid))
            else:
                self.line("except _sepl.SEPLError:")
                self.depth += 1
            if node.handler:
                for n in node.handler:
                    self.stmt(n)
            elif not node.handler_var:
                self.line("pass")
            self.depth -= 1
        elif isinstance(node, Raise):
            self.line("raise _sepl.SEPLRaisedError(_jit_to_text(%s), %d)" %
                      (self.expr(node.message), node.line))
        else:
            self.fallback_x(node)

    def task_def(self, node):
        params = []
        for pname, pdefault in node.params:
            if pdefault is None:
                params.append(self.pyname(pname))
            else:
                params.append("%s=%s" % (self.pyname(pname),
                                         self.expr(pdefault)))
        self.line("def %s(%s):" % (self.pyname(node.name), ", ".join(params)))
        self.depth += 1
        gdecls = sorted(t for t in self._assigned_in(node.body)
                        if t in self.global_names)
        if gdecls:
            self.line("global %s" %
                      ", ".join(self.pyname(g) for g in gdecls))
        if node.body:
            for n in node.body:
                self.stmt(n)
        elif not gdecls:
            self.line("return None")
        self.depth -= 1
        self.task_names.add(node.name)
        self.line("__interp.globals[%r] = %s" % (node.name,
                                                 self.pyname(node.name)))

    # ---- analysis ----

    def _assigned_in(self, body):
        names = set()

        def walk(nodes):
            for n in nodes:
                if isinstance(n, Assign):
                    if isinstance(n.target, str) and n.target != "__property__":
                        names.add(n.target)
                elif isinstance(n, ForEach):
                    names.add(n.var)
                if isinstance(n, (TaskDef, ClassDef)):
                    continue
                if isinstance(n, If):
                    for _cond, b in n.branches:
                        walk(b)
                for attr in ("body", "otherwise", "handler"):
                    sub = getattr(n, attr, None)
                    if isinstance(sub, list):
                        walk(sub)

        walk(body)
        return names

    def compile_program(self, program, source_name, sepl_dir):
        """program is the list of top-level statement nodes."""
        self.global_names = self._assigned_in(program)
        for n in program:
            if isinstance(n, TaskDef):
                self.task_names.add(n.name)
        for n in program:
            self.stmt(n)
        nodes_b64 = _jit_base64.b64encode(
            _jit_pickle.dumps(self.nodes, protocol=4)).decode("ascii")
        header = [
            "# Generated by the SEPL JIT compiler from %r" % source_name,
            "# Compiled artifacts run via: python sepl.py --jit <source>",
            "import sys as _sys",
            "_sys.dont_write_bytecode = True",
            "import os as _os",
            "_os.chdir(_os.path.dirname(_os.path.abspath(__file__)))",
            "_sys.path.insert(0, %r)" % sepl_dir,
            "__main_mod = _sys.modules.get(\"__main__\")",
            "if __main_mod is not None and hasattr(__main_mod, \"STDLIB\"):",
            "    _sepl = __main_mod",
            "else:",
            "    import sepl as _sepl",
            "import pickle as _pickle",
            "import base64 as _base64",
            "_STDLIB = _sepl.STDLIB",
            "__interp = _sepl.Interpreter()",
            "__interp.globals = globals()",
            "import io as _io",
            "class _jit_unpickler(_pickle.Unpickler):",
            "    def find_class(self, module, name):",
            '        if module == "__main__":',
            "            module = _sepl.__name__",
            "        return super().find_class(module, name)",
            "__NODES = _jit_unpickler(_io.BytesIO(_base64.b64decode(%r))).load()" % nodes_b64,
            "__N = __NODES",
            "def __E(node, env=None):",
            "    return __interp.eval(node, env if env is not None else __interp.globals)",
            "def __X(node, env=None):",
            "    __interp.execute(node, env if env is not None else __interp.globals)",
            "def _jit_to_text(v):",
            '    if v is None: return "nothing"',
            '    if isinstance(v, bool): return "true" if v else "false"',
            "    return str(v)",
            "def _jit_truthy(v):",
            "    return bool(v)",
            "def _jit_add(a, b):",
            "    if isinstance(a, str) or isinstance(b, str):",
            "        return _jit_to_text(a) + _jit_to_text(b)",
            "    return a + b",
            "def _jit_div(a, b):",
            '    if b == 0: raise _sepl.SEPLRuntimeError("Cannot divide a number by zero.", 0)',
            "    if isinstance(a, int) and isinstance(b, int) and a % b == 0:",
            "        return a // b",
            "    return a / b",
        ]
        return "\n".join(header + self.out) + "\n"


def jit_execute_file(path: str):
    with open(path, "r", encoding="utf-8") as f:
        source = f.read()
    lexer = Lexer(source)
    tokens = lexer.tokenize()
    parser = Parser(tokens)
    ast = parser.parse()
    compiler = JITCompiler()
    sepl_dir = os.path.dirname(os.path.abspath(__file__))
    code = compiler.compile_program(ast, os.path.basename(path), sepl_dir)
    out_path = os.path.splitext(path)[0] + "_jit.py"
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(code)
    print("JIT: compiled %s -> %s" % (path, out_path), file=sys.stderr)
    abs_out = os.path.abspath(out_path)
    prev_cwd = os.getcwd()
    try:
        os.chdir(os.path.dirname(abs_out))
    except OSError:
        pass
    try:
        exec(compile(code, abs_out, "exec"),
             {"__name__": "__sepl_jit__", "__file__": abs_out})
    finally:
        try:
            os.chdir(prev_cwd)
        except OSError:
            pass


# ============================================================================
# CLI
# ============================================================================

def _read_source_lines(path: str) -> Optional[List[str]]:
    if not path or not os.path.exists(path):
        return None
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            return f.read().splitlines()
    except OSError:
        return None


def _log_error(text: str) -> None:
    try:
        stamp = datetime.datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        with open("errors.log", "a", encoding="utf-8") as f:
            f.write(f"[{stamp}]\n{text}\n\n")
    except Exception:
        pass


def _shutdown_gui_and_exit(code: int):
    try:
        sys.stdout.flush()
    except Exception:
        pass
    try:
        sys.stderr.flush()
    except Exception:
        pass
    if wx is not None and _SEPL_WX_APP["app"] is not None:
        try:
            for w in list(wx.GetTopLevelWindows()):
                try:
                    w.Destroy()
                except Exception:
                    pass
        except Exception:
            pass
        try:
            _SEPL_WX_APP["app"].ProcessPendingEvents()
        except Exception:
            pass
        os._exit(code)
    sys.exit(code)


def main():
    try:
        _main()
    except SystemExit as e:
        code = e.code if isinstance(e.code, int) else 0
        _shutdown_gui_and_exit(code)
    except BaseException:
        import traceback
        traceback.print_exc()
        _shutdown_gui_and_exit(1)


SEPL_VERSION = "0.4.70"


def _main():
    argv = sys.argv[1:]
    if "--version" in argv or "-V" in argv:
        print(f"SEPL {SEPL_VERSION}")
        sys.exit(0)
    if "--ide" in argv:
        ide_args = [a for a in argv if a != "--ide"]
        try:
            import sepl_ide
        except ImportError as exc:
            print(f"Cannot start the visual IDE: {exc}", file=sys.stderr)
            print("sepl_ide.py must sit next to sepl.py and wxPython "
                  "must be installed.", file=sys.stderr)
            sys.exit(1)
        sys.exit(sepl_ide.run(ide_args))
    if "--designer" in argv:
        d_args = [a for a in argv if a != "--designer"]
        try:
            import sepl_form_designer
        except ImportError as exc:
            print(f"Cannot start the form designer: {exc}", file=sys.stderr)
            print("sepl_form_designer.py must sit next to sepl.py and "
                  "wxPython must be installed.", file=sys.stderr)
            sys.exit(1)
        sys.exit(sepl_form_designer.run(d_args))
    use_jit = "--jit" in argv
    debug = "--debug" in argv
    args = [a for a in argv if a not in ("--jit", "--debug")]
    if len(args) < 1:
        print("Usage: python sepl.py [--jit] [--debug] <program.se>")
        print("       python sepl.py --ide [file.se]")
        print("       python sepl.py --designer [form.seform]")
        sys.exit(1)
    path = args[0]
    if sys.platform == "win32":
        os.system("")
    try:
        if use_jit:
            jit_execute_file(path)
        else:
            execute_file(path)
    except SEPLError as e:
        plain = e.format(_read_source_lines(path), color=False)
        text = e.format(_read_source_lines(path), color=True) \
            if _error_color_enabled() else plain
        print(text, file=sys.stderr)
        _log_error(plain)
        sys.exit(1)
    except RuntimeError as e:
        if debug:
            raise
        text = _friendly_exception_static(e)
        out = _colorize_error_text(text) if _error_color_enabled() else text
        print(out, file=sys.stderr)
        _log_error(text)
        sys.exit(1)
    except KeyboardInterrupt:
        print("\nInterrupted.", file=sys.stderr)
        sys.exit(130)
    except Exception as e:
        if debug:
            raise
        import traceback
        traceback.print_exc()
        text = f"Internal error: {type(e).__name__}: {e}"
        _log_error(text)
        sys.exit(1)


def _friendly_exception_static(exc: BaseException) -> str:
    s = str(exc)
    if "wrapped C/C++ object" in s:
        m = re.search(r"of type (\w+)", s)
        wcls = m.group(1) if m else "widget"
        return ("SEPL Error: A GUI element (" + wcls + ") was used after "
                "it was closed or deleted.\n"
                "  This usually happens when a handler still refers to a\n"
                "  widget from a tab or window that was closed.")
    return f"SEPL Error: {type(exc).__name__}: {s}"


if __name__ == "__main__":
    main()
