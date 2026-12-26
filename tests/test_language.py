"""Core language tests: output, decisions, loops, tasks, lists, dicts."""

import pytest

from conftest import run_ok, run_sepl


# ---------------------------------------------------------------- output

def test_say_prints_lines():
    _, out = run_ok('say "Hello"\nsay 42')
    assert out == "Hello\n42\n"


def test_comments_are_ignored():
    _, out = run_ok('Note that a comment\nsay "ok"')
    assert out == "ok\n"


# ---------------------------------------------------------------- variables

def test_variables_and_concat():
    _, out = run_ok('name = "Amit"\nage = 25\nsay name + " is " + age')
    assert out == "Amit is 25\n"


def test_undefined_variable_is_a_clean_error():
    _, _, err = run_sepl("say undefinedVariable")
    assert err is not None
    assert "python" not in type(err).__name__.lower()


# ---------------------------------------------------------------- decisions

def test_if_otherwise():
    _, out = run_ok('age = 20\nif age >= 18:\n    say "adult"\n'
                    "otherwise:\n    say \"child\"")
    assert out == "adult\n"


def test_otherwise_if_chain():
    _, out = run_ok("score = 55\nif score > 90:\n    say \"A\"\n"
                    "otherwise if score > 50:\n    say \"B\"\n"
                    "otherwise:\n    say \"C\"")
    assert out == "B\n"


def test_logic_words():
    _, out = run_ok('if 1 == 1 and 2 != 3:\n    say "and works"\n'
                    'if not false or true:\n    say "or works"')
    assert out == "and works\nor works\n"


# ---------------------------------------------------------------- loops

def test_repeat_n_times():
    _, out = run_ok("repeat 3 times:\n    say \"hi\"")
    assert out == "hi\nhi\nhi\n"


def test_repeat_while():
    _, out = run_ok("count = 1\nrepeat while count <= 3:\n    say count\n"
                    "    count = count + 1")
    assert out == "1\n2\n3\n"


def test_repeat_until():
    _, out = run_ok("count = 7\nrepeat until count == 10:\n"
                    "    count = count + 1\nsay count")
    assert out == "10\n"


def test_for_each_list_and_dictionary():
    _, out = run_ok(
        'fruits = ["a", "b"]\nfor each fruit in fruits:\n    say fruit\n'
        "ages = {\"x\": 1, \"y\": 2}\n"
        "for each key in ages:\n    say key")
    assert out == "a\nb\nx\ny\n"


def test_skip_and_stop():
    _, out = run_ok(
        "repeat 5 times:\n    if true:\n        skip this repetition\n"
        "    say \"never\"\ncount = 0\nrepeat while true:\n"
        "    count = count + 1\n    if count == 3:\n        stop repeating\n"
        "say count")
    assert out == "3\n"


# ---------------------------------------------------------------- tasks

def test_tasks_with_receive_and_default():
    _, out = run_ok(
        "define a task called addNumbers:\n    receive firstNumber\n"
        "    receive secondNumber with default value 0\n"
        "    return firstNumber + secondNumber\n"
        "say addNumbers(3, 4)\nsay addNumbers(3)")
    assert out == "7\n3\n"


def test_named_arguments():
    _, out = run_ok(
        "define a task called addNumbers:\n    receive firstNumber\n"
        "    receive secondNumber with default value 0\n"
        "    return firstNumber + secondNumber\n"
        "say addNumbers(3, secondNumber = 4)")
    assert out == "7\n"


def test_call_without_result():
    _, out = run_ok("define a task called greet:\n    say \"hi\"\n"
                    "call greet()")
    assert out == "hi\n"


def test_error_report_names_the_failing_task():
    _, out, err = run_sepl(
        "define a task called innerTask:\n    x = undefinedVariable + 1\n"
        "define a task called outerTask:\n    call innerTask()\n"
        "call outerTask()")
    assert err is not None
    report = out + str(err)
    assert "undefinedVariable" in report


# ---------------------------------------------------------------- lists

def test_list_indexing_and_length():
    _, out = run_ok("items = [10, 20, 30]\nsay item 2 in items\n"
                    "say count(items)")
    assert out == "20\n3\n"


def test_list_ops():
    _, out = run_ok(
        "sortedItems = sorted([3, 1, 2])\nsay first(sortedItems)\n"
        "rev = reversed([1, 2, 3])\nsay last(rev)\n"
        "say sum([1, 2, 3])\nsay average([2, 4])")
    assert out.split("\n")[:4] == ["1", "1", "6", "3.0"]


def test_dictionary_access():
    _, out = run_ok('ages = {"ana": 31}\nsay "ana" from ages\n'
                    'add key "bo" with value 7 to ages\n'
                    'say "bo" from ages')
    assert out == "31\n7\n"


# ---------------------------------------------------------------- classes

def test_classes_and_methods():
    _, out = run_ok(
        "define a class called Student:\n"
        "    give it a property called studentName\n"
        "    define a task called greet:\n        receive prefix"
        " with default value \"Hi\"\n        return prefix + \" \""
        " + studentName\n"
        "create a Student called studentOne\n"
        'studentOne.studentName = "Anika"\nsay studentOne.greet()')
    assert out == "Hi Anika\n"


def test_constructor_and_inheritance():
    _, out = run_ok(
        "define a class called Person:\n"
        "    give it a property called personName\n"
        "    constructor:\n        receive personName\n"
        '        say "made " + personName\n'
        "define a class called Employee extends Person:\n"
        "    give it a property called employeeId\n"
        'create an Employee called employeeOne("Anika")\n'
        'employeeOne.employeeId = "E001"\n'
        "say employeeOne.personName + \"/\" + employeeOne.employeeId")
    assert out.splitlines()[0] == "made Anika"
    assert out.splitlines()[-1] == "Anika/E001"


# ---------------------------------------------------------------- errors

def test_try_and_if_an_error_occurs():
    _, out = run_ok('try:\n    result = 10 / 0\nif an error occurs:\n'
                    '    say "caught"')
    assert out == "caught\n"


def test_error_message_variable():
    _, out = run_ok('try:\n    badValue = convert "notanumber" to number\n'
                    "if an error occurs as errorMessage:\n"
                    '    say "failed"')
    assert out == "failed\n"


def test_raise_an_error():
    _, out = run_ok('try:\n    raise an error saying "custom error"\n'
                    "if an error occurs:\n    say \"raised ok\"")
    assert out == "raised ok\n"


# ---------------------------------------------------------------- modules

def test_sepl_module(tmp_files):
    (tmp_files / "mathematics.se").write_text(
        "define a task called square:\n    receive value\n"
        "    return value * value\n", encoding="utf-8")
    _, out = run_ok("use the mathematics module\nsay mathematics.square(6)")
    assert out == "36\n"


def test_python_module_import():
    _, out = run_ok("import math\nsay math.sqrt(144)")
    assert out == "12.0\n"
