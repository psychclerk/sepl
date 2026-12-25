# SEPL Rust Implementation — Concordance with `sepl.py`

Status of the Rust port (`rust/`) measured against the Python reference
implementation (`sepl.py`, version **0.4.70**). Both trees carry the same
version number; `sepl --version` prints `SEPL 0.4.70` on both.

Baseline: `examples/test.se` through the Rust CLI —
**407 passed / 0 failed** both with real windows (xvfb) and headless: the
RapidR kernel's retained-form model runs the GUI section headless too, so
all 407 checks pass in both modes.

## Crates

| Crate | Role | Lines |
|---|---|---|
| `sepl-lexer` | Lexer | ~285 |
| `sepl-ast` | Parser + AST | ~2200 |
| `sepl-vm` | Interpreter, bytecode, serializer, stdlib, sqlite, pyo3 bridge, `GuiHost` trait | ~6300 |
| ~~`sepl-win`~~ | Win32 GUI backend — **removed** | — |
| ~~`sepl-egui`~~ | egui GUI backend — **removed** | — |
| ~~`sepl-fltk`~~ | fltk-rs GUI backend — **removed; RapidR's UI engine replaces it** | — |
| `sepl-rrgui` | **GUI backend on RapidR's UI kernel (https://github.com/iBobX/RapidR, MIT) — this work** | ~1900 |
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
| GUI: windows, layouts (row/col/grid/tab), tab pages | yes | **rrgui backend** | RapidR kernel windows; SEPL's layout engine writes Left/Top/Width/Height |
| GUI widgets (button, textbox, textarea, heading, label, checkbox, dropdown, list, listview + columns/rows, slider, spinner, progress bar, tree + branch/leaf, image, code editor, markdown viewer, web view) | yes | **rrgui backend** | kernel-drawn components (RBUTTON, REDIT, RMEMO, RCOMBOBOX, RLISTVIEW, RTREEVIEW, …); web view renders as text |
| Menus, submenu, separators, clear | yes | **rrgui backend** | model + `rapidr_value::objects::menu`; items target submenus anywhere in the tree |
| Toolbar (tools with icon/shortcut), statusbar (+ `in field N`) | yes | **rrgui backend** | |
| Events: clicked/changed/entered/closed (+ registered no-ops for focused/resized/caretmoved) | yes | **rrgui backend** | |
| Dialogs: question/okcancel/yesnocancel/retrycancel, info/warning/error | yes | **rrgui backend** | kernel-drawn dialogs, pumped synchronously |
| Dialogs: input:text / input:number / password / longtext / choice | yes | **rrgui backend** | longtext is single-line (FLTK has no multiline prompt) |
| File/folder/color dialogs | yes | **rrgui backend** | |
| `cancel the close` veto | yes | **rrgui backend** | OnClose's Action (CloseAction::Stay) |
| Multi-window | yes | **rrgui backend** | real OS windows |
| List column width / grid lines (`set X "col" column width to N`) | yes | **rrgui backend** | |
| Layout width/height (`set navCol width to 280`) | yes | **rrgui backend** | |
| Code editor themes (dark/light/monokai/qbasic) | yes | accepted, no-op | |
| Syntax-highlighted editor (StyledTextCtrl) | yes | no | monospaced editing widget with caret/selection reads |
| Web view (WebView2) | yes | partial | local HTML only (Fl_HelpView) |
| Editor window-state restore, recents file | yes | no | editor examples degrade gracefully |
| `runProgramNewCli` / `runJITNewCli` | yes (new CLI window) | yes (Windows: new console; else in-process) | |
| `runProgramSilent` | yes (no window) | yes (detached, streams discarded) | |

## rrgui backend notes (RapidR's UI engine)

- The backend is an adapter over [RapidR](https://github.com/iBobX/RapidR)'s
  UI stack (MIT license, © the RapidR authors), pinned to revision
  `7a1c71ce610c5960a3d3bcdac3fc164ae4433ec2`: `rapidr-ui-kernel` (the
  GUI-free retained-form kernel that draws every component),
  `rapidr-ui-app` (forms, menus, dialogs, dispatch),
  `rapidr-ui-host-winit` (winit desktop host, with a headless fallback) and
  `rapidr-value` (the shared component models).
- Each SEPL window is an `RFORM` component; every layout, control, toolbar,
  statusbar and menu is a component in a registry the kernel reads through
  a `Store`. SEPL's own computed-geometry layout engine (rows, columns,
  grids, tab pages) is unchanged — it writes each component's
  Left/Top/Width/Height, and the kernel re-renders from those, so contents
  follow the window on resize (the fltk backend's overlap bug is gone).
- Menus are `rapidr_value::objects::menu` models under the window's
  `RMAINMENU`; `add a menu item … to <submenu>` finds submenus anywhere in
  the tree (the fltk backend's recentsMenu bug is gone).
- The colour table carries the full named set the examples use (navy,
  maroon, teal, …) plus `#rrggbb` and `[r,g,b]` (the fltk backend's
  "Unknown color 'navy'" bug is gone).
- Dialogs are the glue's kernel-drawn ones (`ask ok cancel`, input, file /
  folder / colour), pumped until they answer, so SEPL code stays
  synchronous. File dialogs go through the winit host's native dialog.
- Headless (no display, or the window system fails to load): the winit
  host's headless mode runs the whole GUI section virtually —
  `examples/test.se` passes 407/407 both ways.
- Event handlers run through the same seed-globals/run-block merge protocol
  the earlier backends used.
- Random builtins (`randomInteger`, `randomDecimal`, `randomFrom`) use an
  internal xorshift generator seeded from the clock — no new dependency.

## Verified in this sandbox (headless + xvfb)

- `examples/test.se` — 407/407 under xvfb and 407/407 headless.
- `examples/showcase.se`, `examples/editor.se`, `examples/editor1.se` — parse
  and run to the event loop without errors.
- `--compile` produces a `SEBC2` bytecode file; the saved bytecode executes
  identically (say with color expressions round-trips through serialization).
- `--version` prints `SEPL 0.4.70` (matches the Python implementation).
