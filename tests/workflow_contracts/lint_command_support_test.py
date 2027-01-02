"""Regression cases for executable shell constructs in the lint command matcher."""

import pytest
from lint_command_support import direct_make_commands

_LINT = "make lint"
_TYPECHECK = "make typecheck"


@pytest.mark.parametrize(
    ("script", "expected"),
    [
        ("printf 'start\\n'; { make lint; }", [_LINT]),
        ('result="$(printf "%s" ready; make typecheck)"', [_TYPECHECK]),
        ('result="$(printf "%s" "abc # text"; make typecheck)"', [_TYPECHECK]),
        (
            "result=\"$(printf '%s' start # ) is a comment\nmake typecheck)\"",
            [_TYPECHECK],
        ),
        ('result="$(printf %s name=#value; make typecheck)"', [_TYPECHECK]),
        ("result=\"$(printf '%s' foo\\ #bar; make typecheck)\"", [_TYPECHECK]),
        (
            "result=\"$(printf 'a' \\\n# ) is a comment\nmake typecheck)\"",
            [_TYPECHECK],
        ),
        ("printf '%s\\n' note\"; make lint;\"", []),
        ("make li'nt'", [_LINT]),
        ("'ma'ke lint", [_LINT]),
        ("make 'li'nt", [_LINT]),
        ('make "li"nt', [_LINT]),
        ("result=\"$(printf '%s' ready; make typecheck)\"", [_TYPECHECK]),
        ("make 'lint'", [_LINT]),
        ("'make' typecheck", [_TYPECHECK]),
        ('make "lint"', [_LINT]),
        ("if true; then { make typecheck; }; fi", [_TYPECHECK]),
        ('result="$(make typecheck)"', [_TYPECHECK]),
        ('echo "make typecheck"', []),
        ('echo "make lint $(true)"', []),
        ("result=`make typecheck`", [_TYPECHECK]),
        ('echo "`make lint`"', [_LINT]),
        ("cat <<EOF\n$(make lint)\nEOF\n", [_LINT]),
        ("cat <<'EOF'\n$(make lint)\nEOF\n", []),
        ("cat <<EOF\n\\$(make lint)\nEOF\n", []),
        ("cat <<EOF\n$(\nmake lint\n)\nEOF\n", [_LINT]),
        ("cat <<EOF\n`make lint`\nEOF\n", [_LINT]),
        ("cat <<'EOF'\n`make lint`\nEOF\n", []),
        ("echo '{make lint}'", []),
        ("{make lint;}", []),
        ('printf "%s\\n" "$(true)" make lint', []),
        ("echo $(true) make lint", []),
        ('echo "$(true)" make lint', []),
        (
            "result=\"$(cat <<'EOF'\n)\nEOF\nmake lint\n)\"",
            [_LINT],
        ),
        (
            'result="$(cat <<EOF\ndiagnostic\nEOF\nmake lint\n)"',
            [_LINT],
        ),
        (">/dev/null make lint", [_LINT]),
        ("make >/dev/null lint", [_LINT]),
        ("2>/dev/null make lint", [_LINT]),
        ("make 2>/dev/null lint", [_LINT]),
        ("make >&2 lint", [_LINT]),
        ("make lint >/dev/null", [_LINT]),
        ("printf '%s\\n' make lint >/dev/null", []),
        ("cat <<'E\\OF'\ndiagnostic\nE\\OF\nmake lint\n", [_LINT]),
        ('cat <<"E\\OF"\ndiagnostic\nE\\OF\nmake lint\n', [_LINT]),
        ("cat <<\\EOF\ndiagnostic\nEOF\nmake lint\n", [_LINT]),
        ("make >$(printf /dev/null) lint", [_LINT]),
        ("make 2>$(printf /dev/null) lint", [_LINT]),
        ("make >`printf /dev/null` lint", [_LINT]),
        ("printf '%s\\n' make lint >$(printf /dev/null)", []),
        ('echo "$(printf %s /dev/null)" make lint', []),
        ("make >$(make typecheck) lint", [_LINT, _TYPECHECK]),
        ("printf '%s\\n' x >$(make lint)", [_LINT]),
        ("out=/dev/null; ( make >$out lint )", [_LINT]),
        ("out=/dev/null; ( make >$(printf /dev/null) lint )", [_LINT]),
        ("echo $out; ( make lint )", [_LINT]),
        ('echo "$out)" make lint', []),
        (
            "n=$(( $(printf '%s' '))' >/dev/null; make lint >&2; printf 1) + 1 ))",
            [_LINT],
        ),
        (
            "n=$(( $(printf '%s' '))' >/dev/null; make typecheck >&2; printf 1) + 1 ))",
            [_TYPECHECK],
        ),
        ("n=$(( $(printf ')' >/dev/null; make lint) + 1 ))", [_LINT]),
        ("n=$(( $(printf '%s' 'make lint') + 1 ))", []),
        (
            (
                "n=$(( $(cat <<'EOF' >/dev/null\n)))\n\"\nEOF\nmake lint >&2; "
                "printf 1) + 1 )) || true\nprintf 'script continued\\n'\n"
            ),
            [_LINT],
        ),
        (
            (
                "n=$(( $(cat <<'EOF' >/dev/null\n)))\n\"\nEOF\n"
                "make typecheck >&2; printf 1) + 1 )) || true\n"
                "printf 'script continued\\n'\n"
            ),
            [_TYPECHECK],
        ),
        (
            (
                "n=$(( $(cat <<'EOF' >/dev/null\nmake lint\nEOF\n"
                "printf 1) + 1 ))\nprintf 'done\\n'\n"
            ),
            [],
        ),
        (
            "n=$(( $(cat <<EOF\n$(make lint)\nEOF\nprintf 1) + 1 ))\n",
            [_LINT],
        ),
        ("n=$((1 << 2\n))\nmake lint\n", [_LINT]),
        ("n=$((1 << 2\n))\nmake typecheck\n", [_TYPECHECK]),
        ("n=$(( $(cat <<EOF\nprintf 1) << 2\nEOF\nmake lint) + 1 ))\n", [_LINT]),
        ('result="$( ((1 << 2\n)); make lint )"', [_LINT]),
        ('result="$( ((1 << 2\n)); make typecheck )"', [_TYPECHECK]),
        ("result=$( ((1 << 2\n)); make lint )", [_LINT]),
        ("((1 << 2\n)); make lint", [_LINT]),
        ("if ((1 << 2\n)); then make typecheck; fi", [_TYPECHECK]),
        ("(( $(printf 1) )); ( make lint )", [_LINT]),
        ("(( $(cat <<EOF >/dev/null\n# $(make lint >&2)\nEOF\nprintf 1) ))", [_LINT]),
        (
            "(( $(cat <<EOF >/dev/null\n# $(make typecheck >&2)\nEOF\nprintf 1) ))",
            [_TYPECHECK],
        ),
        (
            "n=$(( $(cat <<EOF >/dev/null\n# $(make lint >&2)\nEOF\nprintf 1) + 1 ))",
            [_LINT],
        ),
        ("(( $(cat <<'EOF' >/dev/null\n# $(make lint >&2)\nEOF\nprintf 1) ))", []),
        ("cat <<EOF\n# $(make lint)\nEOF\n", [_LINT]),
        ("cat <<'EOF'\n# $(make lint)\nEOF\n", []),
        ("((1 << 2)); # make lint", []),
        ("(( # $(make lint >&2)\n1 )) || true\n", [_LINT]),
        ("(( # $(make typecheck >&2)\n1 )) || true\n", [_TYPECHECK]),
        ("n=$(( # $(make lint >&2)\n1 + 1 )) || true\n", [_LINT]),
        ("(( # real comment\n1 )) || true\n", []),
        ('result="$( (( # $(make lint >&2)\n1 )) || true )"\n', [_LINT]),
        ("(( # 1 )) || true; make lint", [_LINT]),
        ("(( # 1 )) || true; make typecheck", [_TYPECHECK]),
        ("n=$(( # 1 )) || true; make lint", [_LINT]),
        ("(( # $(printf '))') 1 )) || true; make lint", [_LINT]),
    ],
)
def test_paid_job_command_matcher_handles_executable_shell_constructs(
    script: str, expected: list[str]
) -> None:
    """Brace groups and substitutions stay visible while quoted data is ignored.

    Parameters
    ----------
    script : str
        Shell script text to scan.
    expected : list[str]
        Forbidden ``make`` commands the script should yield.
    """
    assert direct_make_commands(script) == expected, script
