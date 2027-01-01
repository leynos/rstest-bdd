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


#: Case names drawn from the identifier characters a runner prints, unique
#: within one generated list.
CASE_NAMES = st.lists(
    st.text(
        alphabet="abcdefghijklmnopqrstuvwxyz_0123456789",
        min_size=1,
        max_size=12,
    ),
    min_size=1,
    max_size=4,
    unique=True,
)

#: Escape-sequence parameters the matcher strips; includes the empty parameter
#: a reset such as ``\x1b[m`` uses.
ESCAPE_PARAMETERS = st.text(alphabet="0123456789;?", min_size=0, max_size=6)

#: Final bytes of the select/erase sequences a coloured runner emits: SGR
#: (``m``), erase line (``K``) and erase display (``J``).
ESCAPE_FINALS = st.sampled_from(("m", "K", "J"))


def _wrap_lines_with_escape(text: str, wrapper: str, reset: str) -> str:
    """Wrap each line of *text* in *wrapper* and terminate it with *reset*."""
    return "".join(f"{wrapper}{line}{reset}\n" for line in text.splitlines() if line)


def _assert_coloured_passes_are_recognized(
    names: tuple[str, ...], wrapper: str, reset: str
) -> None:
    """Assert every coloured passing line for *names* still counts."""
    for render in (passing_lines, cargo_passing_lines):
        coloured = _wrap_lines_with_escape(render(names), wrapper, reset)
        assert judge._unreported_cases(coloured, names) == [], (
            f"coloured passing lines must still be recognized: {coloured!r}"
        )


def _assert_coloured_prefix_does_not_satisfy_shorter_case(
    names: tuple[str, ...], wrapper: str, reset: str
) -> None:
    """Assert a coloured line for ``NAME_extra`` never satisfies ``NAME``.

    Each name is checked on its own, because a generated name can itself be
    another name's suffixed form (for example ``a`` and ``a_extra``).
    """
    for name in names:
        for render in (passing_lines, cargo_passing_lines):
            suffixed = _wrap_lines_with_escape(
                render((f"{name}_extra",)), wrapper, reset
            )
            assert judge._unreported_cases(suffixed, (name,)) == [name], (
                f"a suffixed coloured name must not satisfy {name!r}: {suffixed!r}"
            )


def _assert_failed_lines_are_never_passing(
    names: tuple[str, ...], wrapper: str, reset: str
) -> None:
    """Assert ``FAIL`` and libtest failure lines never count as passing.

    Both formats are checked separately, plain and wrapped, so neither format
    can mask a failure in the other.
    """
    for render in (passing_lines, cargo_passing_lines):
        failed = render(names).replace("PASS [", "FAIL [").replace(" ok\n", " FAILED\n")
        for candidate in (failed, _wrap_lines_with_escape(failed, wrapper, reset)):
            assert judge._unreported_cases(candidate, names) == list(names), (
                f"a failed line must never count as passing: {candidate!r}"
            )


@given(CASE_NAMES)
def test_the_passing_line_recognizer_accepts_every_reported_case(
    names: list[str],
) -> None:
    """Every exact name reported passing is recognized in both formats."""
    for render in (passing_lines, cargo_passing_lines):
        rendered = render(tuple(names))
        assert judge._unreported_cases(rendered, tuple(names)) == [], (
            f"every reported case must be recognized: {rendered}"
        )
    # Dropping one case leaves it unreported.
    if len(names) > 1:
        dropped = tuple(names[:-1])
        assert judge._unreported_cases(
            passing_lines(dropped) + cargo_passing_lines(dropped),
            tuple(names),
        ) == [names[-1]], "the dropped case must be reported unreported"
    # A suffixed name does not satisfy the shorter case's check. Each name is
    # checked on its own, because a generated name can itself be another
    # name's suffixed form (for example ``a`` and ``a_extra``).
    for name in names:
        suffixed = passing_lines((f"{name}_extra",)) + cargo_passing_lines((
            f"{name}_extra",
        ))
        assert judge._unreported_cases(suffixed, (name,)) == [name], (
            f"a suffixed name must not satisfy the shorter case {name!r}: {suffixed!r}"
        )


@given(CASE_NAMES, ESCAPE_PARAMETERS, ESCAPE_FINALS)
def test_arbitrary_ansi_sequences_never_hide_a_passing_line(
    names: list[str], parameter: str, final: str
) -> None:
    """ANSI select/erase sequences around a passing line do not hide the pass.

    A runner may colour its output; generating the escape parameter and final
    byte rather than hard-coding a handful of codes covers SGR and erase
    sequences. Nextest and libtest output are checked separately, so a
    recognized line in one format cannot mask a failure in the other.
    """
    wrapper = f"\x1b[{parameter}{final}"
    reset = "\x1b[0m"
    cases = tuple(names)
    _assert_coloured_passes_are_recognized(cases, wrapper, reset)
    _assert_coloured_prefix_does_not_satisfy_shorter_case(cases, wrapper, reset)
    _assert_failed_lines_are_never_passing(cases, wrapper, reset)
