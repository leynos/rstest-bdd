"""Unit tests for the variant-admission command-boundary judgements.

Every case drives a judgement with plain result objects and a temporary report
file. None spawns Cargo, and none waits out a deadline, so the suite is
deterministic and fast while still checking both directions of every rule.
"""

import sys
import typing as typ
from pathlib import Path

import pytest

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step
from variant_admission_workflow_judgements import StepFailureError
from variant_admission_workflow_report import (
    PHASE_FINISHED,
    PHASE_STARTED,
    CommandReport,
    report_path,
    reports_text,
)
from variant_admission_workflow_test_support import (
    PREPARATION_PASSED,
    a_command,
    a_passing_preparation,
    a_result,
    cargo_passing_lines,
    commands,
    passing_lines,
    write_reports,
)


def test_the_report_parser_reads_only_the_written_grammar() -> None:
    """A malformed line is skipped rather than counted as a fixture command."""
    text = (
        "noise\n"
        "variant-admission-command: step=first-rebuild verb=build phase=started\n"
        "variant-admission-command: step=first-rebuild verb=build "
        "phase=finished compiling=3\n"
        "variant-admission-command: step=bad verb=build "
        "phase=finished compiling=0oops\n"
        "variant-admission-command: step=bad verb=build phase=started compiling=2\n"
        "variant-admission-command: step=bad verb=build phase=finished\n"
    )
    reports = judge.parse_report_lines(text)
    expected = [
        CommandReport("first-rebuild", "build", PHASE_STARTED, None),
        CommandReport("first-rebuild", "build", PHASE_FINISHED, 3),
    ]
    assert reports == expected, (
        f"the parser must keep only well-formed report lines, got {reports}"
    )
    rendered = reports_text(reports)
    assert judge.parse_report_lines(rendered) == reports, (
        f"the rendered grammar must round-trip through the parser: {rendered!r}"
    )
    expected_lines = [
        "variant-admission-command: step=first-rebuild verb=build phase=started",
        (
            "variant-admission-command: step=first-rebuild verb=build "
            "phase=finished compiling=3"
        ),
    ]
    assert rendered.splitlines() == expected_lines, (
        f"the rendered grammar must keep the started/finished suffixes: {rendered!r}"
    )


@pytest.mark.parametrize(
    ("result", "expected_failure"),
    [
        pytest.param(
            a_result(returncode=101, stderr=f"run `{step.FOCUSED_REMEDY}` first"),
            None,
            id="actionable-refusal",
        ),
        pytest.param(
            a_result(returncode=0),
            "passed against an unprepared",
            id="unexpected-pass",
        ),
        pytest.param(
            a_result(returncode=1, stderr="no tests to run"),
            "selected no tests",
            id="drifted-filter",
        ),
        pytest.param(
            a_result(returncode=101, stderr="some other failure"),
            "did not name",
            id="unnamed-refusal",
        ),
    ],
)
def test_refusal_requires_an_actionable_failure(
    result: subprocess.CompletedProcess[str],
    expected_failure: str | None,
) -> None:
    """Only a non-zero refusal naming the focused command is accepted."""
    if expected_failure is None:
        judge.expect_refusal(result)
        return
    with pytest.raises(StepFailureError) as captured:
        judge.expect_refusal(result)
    assert expected_failure in str(captured.value), str(captured.value)


def test_preparation_requires_both_deliberate_rebuilds_and_the_clean(
    tmp_path: Path,
) -> None:
    """The preparation must run builds, one clean, and both compiling rebuilds."""
    write_reports(tmp_path, a_passing_preparation())
    final = judge.expect_preparation_commands(
        a_result(stdout=PREPARATION_PASSED),
        target_dir=tmp_path,
        reports_before=0,
    )
    assert final == 14, (
        f"all seven commands' attempts and completions must be counted, got {final}"
    )


def test_preparation_requires_its_case_to_report_passing(tmp_path: Path) -> None:
    """A zero exit without the preparation case's passing line must fail."""
    write_reports(tmp_path, a_passing_preparation())
    with pytest.raises(StepFailureError) as captured:
        judge.expect_preparation_commands(
            a_result(),
            target_dir=tmp_path,
            reports_before=0,
        )
    assert "no passing line" in str(captured.value), str(captured.value)


@pytest.mark.parametrize(
    ("reports", "expected_failure"),
    [
        pytest.param(
            commands(
                ("prepare-None", "build", 3),
                ('prepare-Some("variant-b")', "build", 2),
                ("first-rebuild", "build", 1),
                ("prepare-None", "build", 4),
                ("control-clean", "clean", 0),
                ("control-rebuild", "build", 2),
            ),
            "at least six",
            id="too-few-builds",
        ),
        pytest.param(
            commands(
                ("prepare-None", "build", 3),
                ('prepare-Some("variant-b")', "build", 2),
                ("first-rebuild", "build", 1),
                ("prepare-None", "build", 4),
                ("control-rebuild", "build", 1),
                ("prepare-None", "build", 1),
            ),
            "exactly one",
            id="no-clean",
        ),
        pytest.param(
            commands(
                ("prepare-None", "build", 3),
                ('prepare-Some("variant-b")', "build", 2),
                ("first-rebuild", "build", 0),
                ("prepare-None", "build", 3),
                ("control-clean", "clean", 0),
                ("control-rebuild", "build", 2),
                ("prepare-None", "build", 1),
            ),
            "evicted variant",
            id="rebuild-uncompiled",
        ),
        pytest.param(
            commands(
                ("prepare-None", "build", 3),
                ('prepare-Some("variant-b")', "build", 2),
                ("first-rebuild", "build", 1),
                ("prepare-None", "build", 3),
                ("control-clean", "clean", 0),
                ("control-rebuild", "build", 0),
                ("prepare-None", "build", 1),
            ),
            "clean control",
            id="clean-rebuild-uncompiled",
        ),
        pytest.param(
            [
                *a_command("prepare-None", "build", 3),
                CommandReport("prepare-None", "build", PHASE_STARTED, None),
            ],
            "no matching finished",
            id="unfinished-attempt",
        ),
        pytest.param(
            [
                CommandReport("prepare-None", "build", PHASE_FINISHED, 3),
                *a_passing_preparation()[2:],
            ],
            "no matching started",
            id="completion-without-attempt",
        ),
    ],
)
def test_preparation_rejects_missing_or_uncompiled_commands(
    tmp_path: Path,
    reports: list[CommandReport],
    expected_failure: str,
) -> None:
    """A preparation missing a command or a forced recompile must fail."""
    write_reports(tmp_path, reports)
    with pytest.raises(StepFailureError) as captured:
        judge.expect_preparation_commands(
            a_result(stdout=PREPARATION_PASSED),
            target_dir=tmp_path,
            reports_before=0,
        )
    assert expected_failure in str(captured.value), str(captured.value)


def test_assertion_runs_must_not_append_commands(tmp_path: Path) -> None:
    """A pass with no new report lines is accepted; a command is not."""
    write_reports(tmp_path, a_command("first-rebuild", "build", 1))
    before = len(judge.parse_report_lines(report_path(tmp_path).read_text("utf-8")))
    judge.expect_assertion_pass_without_commands(
        a_result(),
        target_dir=tmp_path,
        reports_before=before,
    )
    write_reports(tmp_path, a_command("control-clean", "clean", 0))
    with pytest.raises(StepFailureError) as captured:
        judge.expect_assertion_pass_without_commands(
            a_result(),
            target_dir=tmp_path,
            reports_before=before,
        )
    assert "zero fixture builds or cleans" in str(captured.value), str(captured.value)


def test_assertion_failure_is_reported_even_with_no_commands(tmp_path: Path) -> None:
    """A non-zero assertion run fails the judgement regardless of the report."""
    with pytest.raises(StepFailureError) as captured:
        judge.expect_assertion_pass_without_commands(
            a_result(returncode=101, stderr="boom"),
            target_dir=tmp_path,
            reports_before=0,
        )
    assert "assertion-only run failed" in str(captured.value), str(captured.value)


@pytest.mark.parametrize(
    "render",
    [
        pytest.param(passing_lines, id="nextest"),
        pytest.param(cargo_passing_lines, id="libtest"),
    ],
)
def test_assertion_pass_requires_every_expected_case_in_the_output(
    tmp_path: Path,
    render: cabc.Callable[[tuple[str, ...]], str],
) -> None:
    """A zero exit must report each expected case passing, not just one."""
    names = step.ASSERTION_CASES
    judge.expect_assertion_pass_without_commands(
        a_result(stdout=render(names)),
        target_dir=tmp_path,
        reports_before=0,
        expected_passes=names,
    )
    # Only the first case is reported passing, as a run that dropped the
    # second case would leave the output.
    with pytest.raises(StepFailureError) as captured:
        judge.expect_assertion_pass_without_commands(
            a_result(stdout=render(names[:1])),
            target_dir=tmp_path,
            reports_before=0,
            expected_passes=names,
        )
    assert "no passing line" in str(captured.value), str(captured.value)
    extended = render(tuple(f"{name}_extra" for name in names))
    with pytest.raises(StepFailureError) as captured:
        judge.expect_assertion_pass_without_commands(
            a_result(stdout=extended),
            target_dir=tmp_path,
            reports_before=0,
            expected_passes=names,
        )
    assert "no passing line" in str(captured.value), str(captured.value)
    failed = render(names).replace(" ok\n", " FAILED\n").replace("PASS [", "FAIL [")
    with pytest.raises(StepFailureError) as captured:
        judge.expect_assertion_pass_without_commands(
            a_result(stdout=failed),
            target_dir=tmp_path,
            reports_before=0,
            expected_passes=names,
        )
    assert "no passing line" in str(captured.value), str(captured.value)


#: The exact libtest selection: one ``--exact`` flag ahead of every case name,
#: because libtest rejects a repeated flag before running any test.
EXPECTED_PLAIN_CARGO_ARGV = [
    "cargo",
    "test",
    "--locked",
    "--offline",
    "-p",
    "rstest-bdd-harness",
    "--test",
    "variant_admission",
    "--",
    "--exact",
    *step.ASSERTION_CASES,
]


def test_the_selection_and_its_expectation_share_one_source() -> None:
    """Both selections name exactly the cases the judgement requires."""
    for name in step.ASSERTION_CASES:
        assert f"test(={name})" in step.ASSERTION_EXPR, name
    assert step.plain_cargo_argv() == EXPECTED_PLAIN_CARGO_ARGV, (
        f"unexpected plain Cargo selection: {step.plain_cargo_argv()}"
    )
    assert step.PREPARATION_CASE not in step.plain_cargo_argv(), (
        "the plain Cargo selection must not select the preparation case"
    )
