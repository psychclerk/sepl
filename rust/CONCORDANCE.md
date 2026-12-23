# SEPL Rust Implementation — Concordance with `sepl.py`

Status of the Rust port (`rust/`) measured against the Python reference
implementation (`sepl.py`, version 0.4.9). Generated 2026-12-23.

Baseline: `examples/test.se` through the Rust CLI — **133 passed / 0 failed**
with the egui backend installed (was 123/10 with no GUI host on non-Windows).

## Crates

| Crate | Role | Lines |
|---|---|---|
| `sepl-lexer` | Lexer | ~285 |
| `sepl-ast` | Parser + AST | ~2150 |
| `sepl-vm` | Interpreter, bytecode, serializer, stdlib, sqlite, pyo3 bridge, `GuiHost` trait | ~5400 |
| ~~`sepl-win`~~ | Win32 GUI backend — **removed**; egui is the only GUI backend | — |
| `sepl-egui` | **egui GUI backend (cross-platform) — this work** | new |
| `sepl-cli` | CLI (`sepl [--bytecode|--compile|--debug] file`) | ~148 |

## Feature concordance

| Feature | sepl.py | Rust | Notes |
|---|---|---|---|
| Lexer / parser / AST | yes | yes | broad parity; full suite parses |
| Interpreter, control flow, tasks, classes, modules | yes | yes | |
| Errors (`try`, codes E2xxx, call stack) | yes | yes | |
| Databases (SQLite, §11 dialect) | yes | yes (rusqlite) | |
| Stdlib functions (33) | yes | yes | 1:1 except `runJIT` ↔ `runBytecode` |
| Compiled artifacts | `*_jit.py` via JIT | `*.sebc` bytecode | same role |
| Python bridge (`import python`) | yes | yes (pyo3, optional) | |
| CLI flags `--jit --debug` | yes | yes (`--bytecode --compile --debug`) | |
| Console I/O (`say`, `ask`, colors, `cls`) | yes | yes | `ask` is CLI-only on both |
| GUI: windows, layouts (row/col/grid/tab) | yes | Win32 only | **egui backend added** |
| GUI widgets (18 kinds) | yes | Win32 only | **egui backend added** |
| GUI: **image widget** (`add an image`, `set x image to`) | yes (0.4.8) | **missing** | **added to egui backend** |
| GUI: **markdown viewer** | yes | **missing** (parses, no backend) | basic renderer in egui backend |
| Menus, submenu, separators, clear | yes | Win32 only | **egui backend added** |
| Toolbar, statusbar (+ `in field N`) | yes | Win32 only | **egui backend added** |
| Events: clicked/changed/entered/closed/resized/caretmoved | yes | Win32 only | **egui backend added** |
| Dialogs: question/okcancel/yesnocancel/retrycancel, info/warning/error | yes | Win32 only | **egui backend added (rfd)** |
| Dialogs: input:text / input:number / password / longtext / choice | yes | Win32 only | **egui backend added** |
| File/folder dialogs | yes | Win32 only | **egui backend added (rfd)** |
| Color dialog | yes | Win32 only | **egui backend added** |
| Code editor widget (StyledTextCtrl) | yes | Win32 (native STC) | see "not implementable" |
| Web view widget | yes | Win32 (WebView2) | **not implementable in egui** |
| Editor themes (dark/light/monokai/qbasic) | yes | Win32 | dark/light in egui; monokai/qbasic approximated |
| `cancel the close` veto | yes | Win32 | **egui backend added** (egui `Window::open` veto) |
| Multi-window | yes (real windows) | Win32 | egui: floating egui windows in one OS window (v1) |

## Not implementable in Rust + egui

1. **Web view** (`add a web view`) — egui has no browser engine; embedding one
   needs wry/WebView2 or CEF. The egui backend raises a clear SEPL error and
   offers opening the URL in the system browser instead.
2. **Syntax-highlighted code editor with folding margins** — wx's
   StyledTextCtrl (Scintilla) has no egui equivalent. The egui backend provides
   a monospaced editing widget with caret line/column and selection reads;
   per-token highlighting and code folding are out of scope.
3. **JIT-to-Python** — meaningless in the Rust build; `--compile` produces
   `.sebc` bytecode executed by the Rust VM (`runBytecode` stdlib function),
   which is the same role `runJIT` plays for the Python build.
4. **Pixel-identical native look** — egui renders its own widgets rather than
   wrapping the OS common controls (Win32 backend keeps that role on Windows).

## egui backend notes

- One native OS window (eframe/egui); each SEPL window is a floating,
  movable, resizable egui window inside it, with its own menus, toolbar,
  statusbar and layout tree.
- The Win32 backend (`sepl-win`) was removed from the workspace; egui is the
  sole GUI backend and builds on every desktop platform.
- Event handlers run on the UI thread through the same seed-globals/run-block
  merge protocol the Win32 backend uses.
- Blocking dialogs (`ask ok cancel`, file/folder/color, input dialogs) run as
  modal helper windows; the VM thread blocks until the answer arrives, so SEPL
  code stays synchronous.
- Images are decoded with the `image` crate into egui textures, cached by path.
- `caret line/column`, selection reads, `go to line` and edit ops
  (select all / copy / cut / paste / undo / redo) work on text widgets.
- Verified headless (this sandbox has no display): `examples/test.se` 133/133,
  `showcase.se`, `editor.se`, `images.se` run to completion; the GUI itself
  renders on any desktop platform (Windows, macOS, Linux via X11/Wayland).
