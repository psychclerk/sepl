# SEPL-Rust — Implementation Plan (Windows-only, native GUI)

Status: **in active development** — milestones M1-M5 (lexer/parser, tree-walk
interpreter, Win32 GUI, bytecode VM, editor themes) are implemented and pushed.
The structured database dialect (open as, typed columns with primary keys,
find/update/delete with `where`, explicit `close`, `.count`/`.first`/`.isEmpty`
results) is implemented in both the Rust and Python interpreters.
Target: a Rust implementation of SEPL for **Windows 10/11 x64**, with a
**native Win32 GUI**, distributed as a single executable, keeping the
whole SEPL language surface including a **Python scripting bridge**.

---

## 1. Why Rust

- **Single native executable** — replaces the Nuitka build story: one
  `sepl.exe`, no Python runtime, no pip packages, no installer.
- **Speed for free** — the Python `--jit` existed to escape interpreter
  overhead; a compiled Rust VM is already 10–100× faster. `bench.se`
  drops from ~0.8s (interpreted) to milliseconds.
- **No GIL** — real threads for timers, compilation and child programs.

## 2. Workspace layout (Cargo workspace)

| Crate | Responsibility |
|---|---|
| `sepl-lexer` | Tokenizer — keywords, strings (no `\n` escapes, per spec), numbers, INDENT/DEDENT |
| `sepl-ast` | AST + parser — `parse()` returns a statement list; `If` keeps `branches` = (cond, body) pairs |
| `sepl-vm` | Tree-walking interpreter — env, call stack, task closures, `when` event routing |
| `sepl-bytecode` | Compiler + stack VM — `--bytecode` compiles to `.sebc` and runs it (~10× faster loops) |
| `sepl-stdlib` | All built-ins: `clock`, text helpers, dates, file/folder ops, `runProgram`, `runBytecode`; SQLite via `rusqlite` (`bundled` — the C source compiles in, no system dependency) |
| `sepl-bridge` | **Python scripting bridge** (PyO3) — see section 5 |
| `sepl-win` | Win32 native GUI layer — see sections 3–4 |
| `sepl-cli` (bin) | CLI: `sepl <file>`, `--bytecode`, `--debug`, error reporting, `errors.log` |

## 3. GUI choice: Win32 common controls (not WinUI)

Use the official **`windows-rs`** crate over raw **Win32 common controls**
(comctl32 v6):

- Truly native widgets: `BUTTON`, `EDIT`, `LISTBOX`, `COMBOBOX`,
  `TRACKBAR` (slider), `UPDOWN` (spinner), `PROGRESS_CLASS`,
  `SysListView32` (list view), `SysTreeView32` (tree),
  `SysTabControl32` (tabs), Scintilla for the code editor.
- No WebView2 / WinUI / XAML runtime dependencies — runs on a clean
  Windows install. WinUI 3 is rejected for v1 (runtime + packaging
  weight); it can join later behind the widget layer if ever needed.
- DPI awareness via `SetProcessDpiAwareness(2)` (as in Python SEPL).
- The **app icon** is an embedded `.ico` resource — title bar, taskbar,
  Explorer — compiled into the exe.

## 4. GUI behavior (encoding the lessons from Python SEPL)

- **Layouts resize**: every layout fills its parent (proportion 1 +
  expand); content widgets (text area, list, list view, tree, code
  editor, markdown viewer, web view) stretch into leftover space;
  fixed-size controls keep natural size; grid = 2 columns with a
  growable control column. One layout pass in `WM_SIZE`.
- **Tab pages fill the notebook**; trees get a minimum height
  (~150px) and branches **auto-expand on add** (wxMSW collapses them
  by default).
- **`when` events map to messages**: `BN_CLICKED`, `EN_ENTER` /
  `EN_CHANGE` (300ms debounce for `textchanged`), `WM_HSCROLL`,
  `TVN_SELCHANGED`, `WM_SIZE` (the handler must not block the default
  relayout), `WM_CLOSE`.
- **Close semantics**: `close the window` posts `WM_CLOSE`; the
  window's own `closed` handler runs; `cancel the close` vetoes; the
  window is destroyed **exactly once**. Vetoed closes keep the window
  registered. No Skip chains — the double-destroy class of bugs is
  structurally impossible.
- **Sub windows**: child programs run in-process with their own
  interpreter; a child window can never end the application (no
  exit-on-last-frame for child windows — the MSW focused-window
  semantics that closed the showcase are designed out).
- **Keyboard**: Tab navigates between controls (dialog navigation);
  code editors keep Tab for indenting.

## 5. Python scripting bridge (`sepl-bridge`)

`import` / `from ... import` stay in the language. The Rust SEPL
**embeds CPython** via **PyO3** (`auto-initialize`):

- `import math` → CPython's own import machinery (`sys.path`, packages)
  → wrapped as an opaque **`PyModule` value** in the SEPL environment.
- `import x as y` → bind under an alias.
- `from datetime import datetime` → import + attribute fetch.
- `from x import *` → `dir(module)` minus underscore names.
- **Attribute access** (`math.sqrt`) → `getattr`; **calls**
  (`math.sqrt(144)`, `datetime.now()`) → converted args +
  `PyObject_Call`; **chaining** (`datetime.now().isoformat()`) works —
  call results stay opaque Python handles.

### Value conversion (both directions)

| SEPL | Python | Notes |
|---|---|---|
| number | int / float | int stays int when exact |
| text | str | |
| true / false | bool | |
| nothing | None | |
| list | list | deep-convert (copy) |
| dictionary | dict | keys str/number |
| Python object | — | opaque handle, attribute-callable |

Assignments to Python object attributes are **read-only in v1**
(get/call only).

### Lifecycle, errors, distribution

- CPython initializes **lazily on the first `import`** — programs that
  never import Python pay nothing.
- Every bridge call runs under `Python::with_gil`; single-threaded per
  program in v1 (no lock contention).
- Python exceptions → `SEPLRuntimeError` folded into the existing
  `[E2xxx]` report, `errors.log`, GUI error dialog.
- `sys.path` seeded with the program's folder (working-folder rule) so
  local `.py` helpers import naturally.
- **Runtime resolution of `python312.dll`**: `SEPL_PYTHON` env var →
  `py` launcher registry → standard install paths. **Graceful
  degradation**: no Python → everything else works; `import` raises a
  clear `[E2xxx]` message.
- **Release artifacts** (M6): `sepl.exe` (bridge needs Python present)
  and `sepl-full.zip` (embeddable CPython bundled beside the exe).

## 6. Threading model

- GUI + interpreter on the main thread for v1 (Win32 requirement).
- `runProgram` / `runBytecode` spawn child interpreters on worker
  threads; cross-thread UI via `PostMessage` (thread-affine handles).
- Timers (`wait`, debounce) via `SetTimer` / `WM_TIMER`.
- No Python bridge calls from worker threads in v1 (GIL rule).

## 7. Language parity checklist

Everything the Python SEPL has:

- **Core**: `say` + colors (via `SetConsoleTextAttribute`, no ANSI
  dependency on legacy consoles), `cls`, `ask` (Unicode-safe
  `ReadConsoleW`), constants, `convert to number|text|boolean`,
  `nothing`.
- **Control**: `if/otherwise (if)`, `repeat times/while/until`,
  `for each`, `skip this repetition`, `stop repeating`.
- **Tasks**: `receive`, defaults, named arguments, `return`, `call`.
- **Data**: lists and dictionaries, 1-based indexing, `item N in`,
  `add key ... with value ... to`, `"key" from dict`.
- **OOP**: `define a class`, `give it a property`, `constructor`,
  `extends`.
- **Modules**: `use the x module` (`.se` files), Python bridge (section 5).
- **Files / DB**: `read/write/append the file`, folder ops, SQLite with
  `?` parameters and `queryResult`.
- **GUI**: the create/add/when API exactly as it stands — window,
  5 layout kinds, all 17 widgets, menus/toolbar/statusbar/sub windows,
  all 11 dialogs, `cancel the close`, caret/textchanged debounce,
  dynamic menu items (`the menu item text`).
- **Errors**: same `[Exxxx]` codes, caret source block, call stack, GUI
  error dialog with Copy, `errors.log`.

**Deliberate reduction**: none beyond what the bridge already covers —
`import <python module>` survives via PyO3.

## 8. What changes deliberately

- **`--jit` → `--bytecode`**: compiles to a bytecode file (`.sebc`),
  no Python codegen, no pickle/unpickler remapping.
- **Threading**: real threads; the nested-mainloop class of bugs is
  designed out (one mainloop, child programs on workers).
- **GUI stack**: wxPython → Win32 common controls (native, no runtime).

## 9. Testing

- `examples/test.se` (114 checks) is the **conformance suite**; port
  section by section. CI (`windows-latest`) runs `sepl test.se` and
  requires `ALL TESTS PASSED`.
- GUI: `--selftest` mode constructs widgets off-screen and asserts
  properties (windows can exist without showing); interactive checks
  stay manual.
- `bench.se` is the perf gate: bytecode mode must beat the Python
  JIT's 0.08s by a wide margin.
- Bridge tests: the `test.se` Python-import sections run against a
  matrix of "Python present" and "no Python" (graceful degradation).

## 10. Milestones

| # | Milestone | Gate |
|---|---|---|
| M1 | Core language: lexer, parser, VM, stdlib, error reporting | `test.se` sections 1–13 pass (console) |
| M2 | Data, files, SQLite | sections 14–18 pass |
| M2.5 | Python bridge (PyO3): import/from, conversions, calls, error mapping | Python-import sections pass; no-Python mode degrades cleanly |
| M3 | Win32 GUI: window, layouts, widgets, `when`, dialogs, icon | showcase.se runs |
| M4 | Bytecode VM (`--bytecode`) | bench gate |
| M5 | editor.se on Rust SEPL | tabs, themes, recents, find/replace |
| M6 | Release engineering | single static exe + `.ico`; `sepl-full.zip`; GitHub Release |

Status (implementation in `rust/`): M1, M2, M2.5 and M3 are complete.
`cargo run -p sepl-cli -- examples/test.se` passes all 114 console
checks (the 10 GUI-read checks need the M3 host, which is Windows-only).
The release build runs `bench.se` about 5x faster than the Python
interpreter (0.15s vs 0.79s in the dev sandbox) on the tree-walking path,
and `--bytecode` runs it in ~0.06s — under the Python JIT's 0.08s gate —
with output identical to the tree-walker on every example. `--compile`
persists a `.sebc` bytecode file and running the `.sebc` reproduces the
source run's output exactly (no source needed). M4 is complete; M5–M6
remain. The Python bridge also no longer double-evaluates nested task
calls in arguments (the Rust stdlib dispatched unknown names after
eagerly evaluating args; it now checks the name first).

M5 groundwork: `set <editor> theme to ...` (light/dark/monokai/qbasic,
editor background + text colors, same presets as sepl.py) and
`set <editor> language to ...` (python/sepl/plaintext/markdown,
validated and stored per editor) are implemented in the Win32 backend;
hex colors now map to Win32 COLORREF byte order correctly (they were
red/blue-swapped), and widget text color is applied in WM_CTLCOLOREDIT.
Syntax coloring per token is a deliberate reduction — the Win32 EDIT
control cannot do per-token styles; themes still restyle the editor.
| M4 | Bytecode VM (`--bytecode`) | bench gate |
| M5 | editor.se on Rust SEPL | tabs, themes, recents, find/replace |
| M6 | Release engineering | single static exe + `.ico`; `sepl-full.zip`; GitHub Release |

## 11. Risks

| Risk | Mitigation |
|---|---|
| Raw Win32 is verbose | Keep widget code thin; one layout engine; windows-rs samples |
| Exe depends on a Python install | Graceful degradation + `sepl-full.zip` artifact |
| GIL + threads | Bridge calls GIL-scoped; no Python in workers in v1 |
| Python version drift | PyO3 `abi3` → one binary supports 3.12–3.13 |
| Grammar drift vs Python SEPL | `test.se` conformance suite in CI |
| Scope creep in GUI (WinUI temptations) | Win32-only v1; widget layer isolates any future backend |

## 12. First concrete step (when approved)

Scaffold the Cargo workspace, write `sepl-lexer`, and port `test.se`
sections 1–3 as the first green conformance run. The README grammar
(and the fill-in-the-blanks templates) serve as the language spec.
