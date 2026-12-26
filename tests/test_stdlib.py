"""Stdlib function tests: text helpers, numbers, dates, conversions."""

from conftest import run_ok, run_sepl


def out_of(code):
    _, out = run_ok(code)
    return out


# ---------------------------------------------------------------- text

def test_text_basics():
    assert out_of('say length("hello")') == "5\n"
    assert out_of('say uppercase("hi")') == "HI\n"
    assert out_of('say lowercase("HI")') == "hi\n"
    assert out_of('say trim("  hi  ")') == "hi\n"
    assert out_of('say replace("hi all", "all", "world")') == "hi world\n"


def test_split_join():
    _, out = run_ok('parts = split("a,b,c", ",")\nsay item 3 in parts')
    assert out == "c\n"
    assert out_of('say join(["a", "b", "c"], "-")') == "a-b-c\n"


def test_search_helpers():
    assert out_of('say contains("hello", "ell")') == "true\n"
    assert out_of('say startsWith("hello", "he")') == "true\n"
    assert out_of('say endsWith("hello", "lo")') == "true\n"
    assert out_of('say position("hello", "l")') == "3\n"
    assert out_of('say position("hello", "z")') == "0\n"


def test_substring_and_padding():
    assert out_of('say substring("hello", 2, 3)') == "ell\n"
    assert out_of('say padLeft("7", 3, "0")') == "007\n"
    assert out_of('say padRight("7", 3) + "|"') == "7  |\n"


def test_more_text_helpers():
    assert out_of('say reverseText("abc")') == "cba\n"
    assert out_of('say repeated("ab", 3)') == "ababab\n"
    assert out_of('say leftOf("2026-12-22", "-")') == "2026\n"
    assert out_of('say rightOf("2026-12-22", "-")') == "12-22\n"
    assert out_of('say countOf("hello", "l")') == "2\n"
    assert out_of('say titleCase("hi there")') == "Hi There\n"
    assert out_of('say charCode("A")') == "65\n"
    assert out_of('say character(65)') == "A\n"


# ---------------------------------------------------------------- numbers

def test_number_helpers():
    assert out_of("say absolute(-5)") == "5\n"
    assert out_of("say round(3.7)") == "4\n"
    assert out_of("say integer(3.9)") == "3\n"
    assert out_of("say minimum(3, 9)") == "3\n"
    assert out_of("say maximum(3, 9)") == "9\n"
    assert out_of("say squareRoot(144)") == "12.0\n"
    assert out_of("say clamp(15, 10, 20)") == "15\n"
    assert out_of("say clamp(5, 10, 20)") == "10\n"


def test_type_helpers():
    assert out_of('say typeOf(42)') == "number\n"
    assert out_of('say typeOf("x")') == "text\n"
    assert out_of('say typeOf(true)') == "boolean\n"
    assert out_of('say typeOf([1])') == "list\n"
    assert out_of('say isNumeric("42")') == "true\n"
    assert out_of('say isNumeric("x")') == "false\n"


def test_random_is_in_range():
    out = out_of("say randomInteger(1, 6)")
    assert 1 <= int(out) <= 6


# ---------------------------------------------------------------- conversions

def test_convert_statement():
    assert out_of('x = convert "42" to number\nsay x + 1') == "43\n"
    assert out_of("n = 99\nt = convert n to text\nsay length(t)") == "2\n"


def test_tointeger_tofloat_tostring():
    assert out_of('say tointeger("42") + 1') == "43\n"
    assert out_of('say tofloat("3.5") + 0.5') == "4.0\n"
    assert out_of("say length(tostring(123))") == "3\n"


# ---------------------------------------------------------------- dates

def test_today_and_weekday():
    out = out_of("say length(today())")
    assert out == "10\n"
    _, out = run_ok('day = weekday("2026-12-22")\n'
                    'if day == "Tuesday":\n    say "tuesday"\n'
                    "otherwise:\n    say day")
    assert out.strip() in ("Tuesday", "tuesday")


def test_add_days_and_days_between():
    assert out_of('say addDays("2026-12-22", 7)') == "2026-12-29\n"
    assert out_of('say daysBetween("2026-12-01", "2026-12-22")') == "21\n"


def test_days_in_month_and_start_of_month():
    assert out_of('say daysInMonth("2026-02")') == "28\n"
    assert out_of('say startOfMonth("2026-12-22")') == "2026-12-01\n"


# ---------------------------------------------------------------- stdlib gaps

def test_wait_is_a_callable():
    assert out_of("wait(0)\nsay \"ok\"") == "ok\n"


def test_unknown_stdlib_fails_cleanly():
    _, _, err = run_sepl("say notARealFunction(1)")
    assert err is not None
    assert "python" not in type(err).__name__.lower()
