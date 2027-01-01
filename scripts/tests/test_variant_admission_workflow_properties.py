"""Property tests for the variant-admission command-boundary judgements.

The report parser and the passing-line recognizer are contracts between the
Rust writer and the Python driver, so their invariants must hold over arbitrary
output, not only the fixed examples: only a line matching the marker and
grammar is parsed, and a case counts as passed only when its exact name has a
passing line in either runner's format, coloured or plain.
"""

import sys
from pathlib import Path

from hypothesis import given
from hypothesis import strategies as st

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step
from variant_admission_workflow_test_support import (
    a_result,
    passing_lines,
)


def cargo_passing_lines(names: tuple[str, ...]) -> str:
    """Return libtest-style passing lines for *names*."""
    return "".join(f"test {name} ... ok\n" for name in names)


def test_a_coloured_passing_line_still_counts(tmp_path: Path) -> None:
    """ANSI colour sequences in the runner output must not hide a pass."""
    names = step.ASSERTION_CASES
    coloured = "".join(
        f"\x1b[32;1m        PASS\x1b[0m [   0.005s] (1/2) "
        f"rstest-bdd-harness::variant_admission \x1b[35;1m{name}\x1b[0m\n"
        for name in names
    )
    judge.expect_assertion_pass_without_commands(
        a_result(stdout=coloured),
        target_dir=tmp_path,
        reports_before=0,
        expected_passes=names,
    )
    coloured_libtest = "".join(
        f"test \x1b[32m{name}\x1b[0m ... \x1b[32mok\x1b[0m\n" for name in names
    )
    judge.expect_assertion_pass_without_commands(
        a_result(stdout=coloured_libtest),
        target_dir=tmp_path,
        reports_before=0,
        expected_passes=names,
    )


@given(st.text())
def test_only_well_formed_report_lines_are_parsed(text: str) -> None:
    """Only lines matching the marker and grammar count as fixture commands."""
    reports = judge.parse_report_lines(text)
    for report in reports:
        assert report.verb in {"build", "clean", "test"}, report
        if report.phase == "started":
            assert report.compiling is None, (
                f"an attempt carries no compiling count yet: {report}"
            )
        else:
            assert report.phase == "finished", report
            assert isinstance(report.compiling, int), report
    # A bare marker without the fields is never a report.
    assert not judge.parse_report_lines(
        "variant-admission-command: step=x verb=build"
    ), "a bare marker without the grammar fields is not a report"
    # The phases are distinct: a started line cannot carry a count and a
    # finished line cannot omit one.
    assert not judge.parse_report_lines(
        "variant-admission-command: step=x verb=build phase=started compiling=0"
    ), "a started line with a compiling count must not parse"
    assert not judge.parse_report_lines(
        "variant-admission-command: step=x verb=build phase=finished"
    ), "a finished line without a compiling count must not parse"


@given(
    st.lists(
        st.text(
            alphabet="abcdefghijklmnopqrstuvwxyz_0123456789",
            min_size=1,
            max_size=12,
        ),
        min_size=1,
        max_size=4,
        unique=True,
    )
)
def test_the_passing_line_recognizer_accepts_every_reported_case(
    names: list[str],
) -> None:
    """Every exact name reported passing is recognized in both formats."""
    rendered = passing_lines(tuple(names)) + cargo_passing_lines(tuple(names))
    assert judge._unreported_cases(rendered, tuple(names)) == [], (
        f"every reported case must be recognized: {rendered}"
    )
    # Dropping one case leaves it unreported.
    if len(names) > 1:
        assert judge._unreported_cases(
            passing_lines(tuple(names[:-1])) + cargo_passing_lines(tuple(names[:-1])),
            tuple(names),
        ) == [names[-1]], "the dropped case must be reported unreported"
    # A suffixed name does not satisfy the shorter case's check.
    suffixed = passing_lines(tuple(f"{name}_extra" for name in names))
    assert set(judge._unreported_cases(suffixed, tuple(names))) == set(names), (
        "a suffixed name must not satisfy the shorter case"
    )


@given(
    st.lists(
        st.text(
            alphabet="abcdefghijklmnopqrstuvwxyz_0123456789",
            min_size=1,
            max_size=12,
        ),
        min_size=1,
        max_size=3,
        unique=True,
    ),
    st.text(alphabet="0123456789;?", min_size=0, max_size=6),
)
def test_arbitrary_ansi_sequences_never_hide_a_passing_line(
    names: list[str], parameter: str
) -> None:
    """ANSI select/erase sequences around a passing line do not hide the pass.

    A runner may colour its output; generating the escape parameter rather
    than hard-coding a handful of codes covers the range the matcher accepts.
    """
    wrapper = f"\x1b[{parameter}m"
    reset = "\x1b[0m"
    plain_nextest = passing_lines(tuple(names))
    plain_libtest = cargo_passing_lines(tuple(names))
    coloured_nextest = plain_nextest.replace("\n", f"{reset}\n").replace(
        "PASS [", f"{wrapper}PASS ["
    )
    coloured_libtest = plain_libtest.replace("\n", f"{reset}\n").replace(
        "test ", f"{wrapper}test {reset}"
    )
    combined = coloured_nextest + coloured_libtest
    assert judge._unreported_cases(combined, tuple(names)) == [], (
        f"coloured passing lines must still be recognized: {combined!r}"
    )
    # The same escape parameter around a suffixed name never satisfies the
    # shorter case, whether plain or coloured.
    suffixed = passing_lines(tuple(f"{name}_extra" for name in names)).replace(
        "\n", f"{reset}\n"
    )
    assert set(judge._unreported_cases(f"{wrapper}{suffixed}", tuple(names))) == set(
        names
    ), f"a suffixed coloured name must not satisfy the shorter case: {suffixed!r}"
    # A FAILED line, plain or coloured, never counts as passing.
    failed = plain_nextest.replace("PASS [", "FAIL [") + plain_libtest.replace(
        " ok\n", " FAILED\n"
    )
    assert judge._unreported_cases(f"{wrapper}{failed}", tuple(names)) == names, (
        f"a FAILED line must never count as passing: {failed!r}"
    )
