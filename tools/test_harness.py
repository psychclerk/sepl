"""SEPL test harness.

Runs the whole pytest suite and a per-example parse check, then prints
one copy-pasteable report between BEGIN REPORT / END REPORT markers.

Usage (from the folder that contains sepl.py, tests/, examples/):

    python tools/test_harness.py

Copy everything between the markers (or the whole console output) back
to the assistant. No file is written.
"""

import os
import platform
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def header_lines():
    lines = []
    lines.append(f"os            : {platform.system()} "
                 f"{platform.release()} {platform.machine()}")
    lines.append(f"python        : {sys.version.split()[0]} "
                 f"({platform.architecture()[0]})")
    lines.append(f"sepl          : {os.path.basename(ROOT)}")
    try:
        import wx
        lines.append(f"wxPython      : {wx.version()}")
    except Exception as exc:
        lines.append(f"wxPython      : NOT IMPORTABLE ({exc})")
    try:
        import pytest
        lines.append(f"pytest        : {pytest.__version__}")
    except Exception as exc:
        lines.append(f"pytest        : NOT IMPORTABLE ({exc})")
    lines.append(f"display      "
                 f" : {os.environ.get('DISPLAY', '(none)')}")
    return lines


def run(cmd, cwd=ROOT, timeout=900):
    env = dict(os.environ, NO_COLOR="1", PYTHONIOENCODING="utf-8",
               PYTEST_DISABLE_PLUGIN_AUTOLOAD="")
    try:
        completed = subprocess.run(
            cmd, cwd=cwd, env=env, capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=timeout)
        return completed.returncode, completed.stdout, completed.stderr
    except subprocess.TimeoutExpired:
        return 124, "", f"TIMEOUT after {timeout}s"
    except FileNotFoundError as exc:
        return 127, "", f"not found: {exc}"


def main():
    if sys.stdout.encoding and sys.stdout.encoding.lower() not in (
            "utf-8", "utf8"):
        try:
            sys.stdout.reconfigure(encoding="utf-8", errors="replace")
            sys.stderr.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass

    print("SEPL test harness - running, please wait...")
    report = []
    report.append("=== BEGIN REPORT (copy from here) ===")
    report.append("")
    report.append("--- environment")
    report.extend(header_lines())

    code, out, err = run([sys.executable, "-m", "pytest", "tests", "-vv",
                          "--tb=short", "-p", "no:cacheprovider"])
    report.append("")
    report.append(f"--- pytest tests/  (exit {code})")
    report.append((out + err).strip() or "(no output)")

    report.append("")
    report.append("--- examples parse check")
    examples = sorted(name for name in os.listdir(
        os.path.join(ROOT, "examples")) if name.endswith(".se"))
    for name in examples:
        code2, out2, err2 = run(
            [sys.executable, "-c",
             "import sys, sepl; source = open(sys.argv[1], "
             "encoding='utf-8').read(); "
             "sepl.Parser(sepl.Lexer(source).tokenize()).parse()",
             os.path.join("examples", name)])
        first = (out2 + err2).strip().splitlines()
        status = "ok" if code2 == 0 else first[-1] if first else "FAILED"
        report.append(f"{name}: {status} (exit {code2})")

    report.append("")
    report.append("=== END REPORT (copy up to here) ===")
    print()
    print("\n".join(report))
    return 0


if __name__ == "__main__":
    sys.exit(main())
