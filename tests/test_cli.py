"""Database, file system, JIT and CLI entry point tests."""

import os
import subprocess
import sys

from conftest import ROOT, run_ok, run_sepl, tmp_files  # noqa: F401


# ---------------------------------------------------------------- files

def test_write_and_read_file(tmp_files):
    _, out = run_ok('write "hello" to the file "note.txt"\n'
                    'noteText = read the file "note.txt"\n'
                    "say noteText")
    assert out == "hello\n"


def test_append_and_exists(tmp_files):
    _, out = run_ok('append "more" to the file "log.txt"\n'
                    'if the file "log.txt" exists:\n    say "yes"')
    assert out == "yes\n"


def test_copy_move_delete(tmp_files):
    _, out = run_ok('write "x" to the file "a.txt"\n'
                    'copyFile("a.txt", "b.txt")\n'
                    'moveFile("b.txt", "c.txt")\n'
                    'deleteFile("c.txt")\n'
                    'if the file "c.txt" exists:\n    say "still there"\n'
                    "otherwise:\n    say \"gone\"")
    assert out == "gone\n"


# ---------------------------------------------------------------- database

def test_database_round_trip(tmp_files):
    _, out = run_ok(
        'schoolDatabase = open the database "school.db"\n'
        "create a table called students in schoolDatabase:\n"
        "    add an integer column called studentId as the primary key\n"
        "    add a text column called studentName\n"
        "    add an integer column called studentAge\n"
        'add a new record to students in schoolDatabase with'
        ' studentName = "Anika", studentAge = 10\n'
        'add a new record to students in schoolDatabase with'
        ' studentName = "Rahul", studentAge = 12\n'
        "queryResult = find all records in students in schoolDatabase"
        " where studentAge > 10\n"
        "say queryResult.count\n"
        "say queryResult.first.studentName\n"
        "close the database schoolDatabase")
    assert out.splitlines()[:2] == ["1", "Rahul"]


def test_database_update_delete(tmp_files):
    _, out = run_ok(
        'schoolDatabase = open the database "school.db"\n'
        "create a table called students in schoolDatabase:\n"
        "    add a text column called studentName\n"
        "    add an integer column called studentAge\n"
        'add a new record to students in schoolDatabase with'
        ' studentName = "Anika", studentAge = 10\n'
        "update students in schoolDatabase:\n"
        '    set studentAge = 11 where studentName == "Anika"\n'
        "queryResult = find all records in students in schoolDatabase"
        " where studentAge == 11\n"
        "say queryResult.count\n"
        'delete records from students in schoolDatabase where'
        ' studentName == "Anika"\n'
        "gone = find all records in students in schoolDatabase\n"
        "say gone.isEmpty\n"
        "close the database schoolDatabase")
    assert out.splitlines() == ["1", "true"]


def test_update_without_where_fails_cleanly(tmp_files):
    _, _, err = run_sepl(
        'db = open the database "school.db"\n'
        "create a table called students in db:\n"
        "    add a text column called studentName\n"
        "update students in db:\n    set studentName = \"x\"")
    assert err is not None


def test_parameterized_query_bare(tmp_files):
    _, out = run_ok(
        'db = open the database "people.db"\n'
        "create a table called people in db:\n"
        "    add a text column called personName\n"
        'add a new record to people in db with personName = "Ana"\n'
        'query db with "SELECT personName FROM people'
        ' WHERE personName > ?" parameters ["A"]\n'
        "say queryResult.count\n"
        "close the database db")
    assert out == "1\n"


def test_parameterized_query_assigned(tmp_files):
    _, out = run_ok(
        'db = open the database "people.db"\n'
        "create a table called people in db:\n"
        "    add a text column called personName\n"
        'add a new record to people in db with personName = "Ana"\n'
        'found = query db with "SELECT personName FROM people'
        ' WHERE personName > ?" parameters ["A"]\n'
        "say found.count\n"
        "close the database db")
    assert out == "1\n"


# ---------------------------------------------------------------- CLI / JIT

def test_jit_translates_to_python(tmp_files):
    (tmp_files / "tiny.se").write_text('say "jit ok"\n', encoding="utf-8")
    completed = subprocess.run(
        [sys.executable, os.path.join(ROOT, "sepl.py"), "--jit", "tiny.se"],
        cwd=tmp_files, capture_output=True, text=True, timeout=120,
        env=dict(os.environ, NO_COLOR="1", PYTHONIOENCODING="utf-8"))
    assert completed.returncode == 0, completed.stderr[-500:]
    assert "jit ok" in completed.stdout + completed.stderr


def test_cli_runs_a_script(tmp_files):
    (tmp_files / "tiny.se").write_text('say "cli ok"\n', encoding="utf-8")
    completed = subprocess.run(
        [sys.executable, os.path.join(ROOT, "sepl.py"), "tiny.se"],
        cwd=tmp_files, capture_output=True, text=True, timeout=120,
        env=dict(os.environ, NO_COLOR="1", PYTHONIOENCODING="utf-8"))
    assert completed.returncode == 0, completed.stderr[-500:]
    assert "cli ok" in completed.stdout


def test_cli_reports_clean_errors(tmp_files):
    (tmp_files / "bad.se").write_text("x = undefinedVariable + 1\n",
                                      encoding="utf-8")
    completed = subprocess.run(
        [sys.executable, os.path.join(ROOT, "sepl.py"), "bad.se"],
        cwd=tmp_files, capture_output=True, text=True, timeout=120,
        env=dict(os.environ, NO_COLOR="1", PYTHONIOENCODING="utf-8"))
    combined = completed.stdout + completed.stderr
    assert "E2000" in combined
    assert "undefinedVariable" in combined
