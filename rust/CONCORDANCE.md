# SEPL Rust Implementation — Concordance with `sepl.py`

Status of the Rust port (`rust/`) measured against the Python reference
implementation (`sepl.py`, version **0.4.70**). Both trees carry the same
version number; `sepl --version` prints `SEPL 0.4.70` on both.

Baseline: `examples/test.se` through the Rust CLI —
**407 passed / 0 failed** with the fltk-rs backend running under a display
(xvfb), and **397 passed / 0 failed** headless, where the GUI section skips
itself exactly like sepl.py without a display (tkinter unavailable).

## Crates

| Crate | Role | Lines |
|---|---|---|
| `sepl-lexer` | Lexer | ~285 |
| `sepl-ast` | Parser + AST | ~2200 |
| `sepl-vm` | Interpreter, bytecode, serializer, stdlib, sqlite, pyo3 bridge, `GuiHost` trait | ~6300 |
| ~~`sepl-win`~~ | Win32 GUI backend — **removed** | — |
| ~~`sepl-egui`~~ | egui GUI backend — **removed; fltk-rs replaces it** | — |
| `sepl-fltk` | **FLTK GUI backend (cross-platform, native widgets) — this work** | ~1300 |
| `sepl-cli` | CLI (`sepl [--bytecode|--compile|--debug|--version] file`) | ~160 |

## Feature concordance

| Feature | sepl.py | Rust | Notes |
|---|---|---|---|
| Lexer / parser / AST | yes | yes | broad parity; full suite parses |
| Interpreter, control flow, tasks, classes, modules | yes | yes | |
| Errors (`try`, codes E1xxx/E2xxx, call stack) | yes | yes | |
| Databases (SQLite, §11 dialect) | yes | yes (rusqlite) | |
| Stdlib functions (96) | yes | yes | 1:1; see notes below |
| Compiled artifacts | `*_jit.py` via JIT | `*.sebc` bytecode (SEBC2) | same role |
| Python bridge (`import python`) | yes | yes (pyo3, optional) | |
| CLI flags `--jit --debug --version` | yes | yes (`--bytecode --compile --debug --version`) | |
| Console I/O (`say`, `ask`, colors, `cls`) | yes | yes | |
| `say "x" in <expr>` (color expression) | yes (0.4.69) | yes | runtime lookup, unknown colors raise |
| `say "x" end with ""` (custom line ending) | yes | yes | combinable with color expression |
| `first item in L` / `last item in L` on any expression | yes | yes | list literals accepted |
| Python-modulo semantics (`-7 % 3 == 2`) | yes | yes | |
| Banker's rounding (`round(2.5) == 2`) | yes | yes | |
| `convert X to number/text/boolean/decimal/whole` | yes | yes | |
| Missing dict key raises | yes | yes | |
| GUI: windows, layouts (row/col/grid/tab), tab pages | yes | **fltk backend** | native Fl_Window, Fl_Pack, Fl_Tabs |
| GUI widgets (button, textbox, textarea, heading, label, checkbox, dropdown, list, listview + columns/rows, slider, spinner, progress bar, tree + branch/leaf, image, code editor, markdown viewer, web view) | yes | **fltk backend** | web view renders local HTML via Fl_HelpView (no external browsing engine) |
| Menus, submenu, separators, clear | yes | **fltk backend** | model + rebuild on Fl_Menu_Bar |
| Toolbar (tools with icon/shortcut), statusbar (+ `in field N`) | yes | **fltk backend** | |
| Events: clicked/changed/entered/closed (+ registered no-ops for focused/resized/caretmoved) | yes | **fltk backend** | |
| Dialogs: question/okcancel/yesnocancel/retrycancel, info/warning/error | yes | **fltk backend** | native FLTK dialogs |
| Dialogs: input:text / input:number / password / longtext / choice | yes | **fltk backend** | longtext is single-line (FLTK has no multiline prompt) |
| File/folder/color dialogs | yes | **fltk backend** | |
| `cancel the close` veto | yes | **fltk backend** | custom window callback |
| Multi-window | yes | **fltk backend** | real OS windows |
| List column width / grid lines (`set X "col" column width to N`) | yes | **fltk backend** | |
| Layout width/height (`set navCol width to 280`) | yes | **fltk backend** | |
| Code editor themes (dark/light/monokai/qbasic) | yes | accepted, no-op | |
| Syntax-highlighted editor (StyledTextCtrl) | yes | no | monospaced editing widget with caret/selection reads |
| Web view (WebView2) | yes | partial | local HTML only (Fl_HelpView) |
| Editor window-state restore, recents file | yes | no | editor examples degrade gracefully |
| `runProgramNewCli` / `runJITNewCli` | yes (new CLI window) | `runProgram` in-process | |

## fltk backend notes

- One native OS window per SEPL window (real `Fl_Window`s), each with its own
  menu bar, toolbar, statusbar and layout tree — closest to sepl.py's wx
  behaviour of any backend so far.
- Widgets: `Fl_Button`, `Fl_Check_Button`, `Fl_Input`, `Fl_Multiline_Input`,
  `Fl_Box`, `Fl_Choice`, `Fl_Browser` (list + columnar list view),
  `Fl_Hor_Value_Slider`, `Fl_Spinner`, `Fl_Progress`, `Fl_Tree`,
  `Fl_HelpView` (markdown viewer and web view), `Fl_Tabs`, `Fl_Pack`.
- Event handlers run on the UI thread through the same seed-globals/run-block
  merge protocol the egui backend used.
- Blocking dialogs (`ask ok cancel`, file/folder/color, input dialogs) use
  FLTK's native modal dialogs; the VM blocks until the answer arrives, so
  SEPL code stays synchronous.
- Headless (no DISPLAY/Wayland): `create a window` raises `E3000` so the GUI
  section of `examples/test.se` skips itself, exactly like sepl.py.
- Random builtins (`randomInteger`, `randomDecimal`, `randomFrom`) use an
  internal xorshift generator seeded from the clock — no new dependency.

## Verified in this sandbox (headless + xvfb)

- `examples/test.se` — 407/407 under xvfb, 397/397 headless.
- `examples/showcase.se`, `examples/editor.se`, `examples/editor1.se` — parse
  and run to the event loop without errors.
- `--compile` produces a `SEBC2` bytecode file; the saved bytecode executes
  identically (say with color expressions round-trips through serialization).
- `--version` prints `SEPL 0.4.70` (matches the Python implementation).
