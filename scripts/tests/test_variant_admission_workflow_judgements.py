"""Unit tests for the variant-admission command-boundary judgements.

Every case drives a judgement with plain result objects and a temporary report
file. None spawns Cargo, and none waits out a deadline, so the suite is
deterministic and fast while still checking both directions of every rule.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - constructs results only.
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import check_variant_admission_workflow as driver
import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step
from variant_admission_workflow_judgements import StepFailureError


def a_result(
    returncode: int = 0, stderr: str = "", stdout: str = ""
) -> subprocess.CompletedProcess[str]:
    """Return a completed step carrying the given status and streams."""
    return subprocess.CompletedProcess(["step"], returncode, stdout, stderr)


def write_reports(target_dir: Path, reports: list[step.CommandReport]) -> None:
    """Append *reports* to the command-boundary report under *target_dir*."""
    path = step.report_path(target_dir)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        handle.write(judge.reports_text(reports))


def test_the_report_parser_reads_only_the_written_grammar() -> None:
    """A malformed line is skipped rather than counted as a fixture command."""
    text = (
        "noise\n"
        "variant-admission-command: step=first-rebuild verb=build compiling=3\n"
        "variant-admission-command: step=bad verb=build compiling=0oops\n"
    )
    reports = judge.parse_report_lines(text)
    assert reports == [
        step.CommandReport(step="first-rebuild", verb="build", compiling=3)
    ], f"the parser must keep only well-formed report lines, got {reports}"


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
    write_reports(
        tmp_path,
        [
            step.CommandReport("prepare-None", "build", 3),
            step.CommandReport('prepare-Some("variant-b")', "build", 2),
            step.CommandReport("first-rebuild", "build", 1),
            step.CommandReport("prepare-None", "build", 4),
            step.CommandReport("control-clean", "clean", 0),
            step.CommandReport("control-rebuild", "build", 2),
        ],
    )
    final = judge.expect_preparation_commands(
        a_result(),
        target_dir=tmp_path,
        reports_before=0,
    )
    assert final == 6, f"all six commands must be counted, got {final}"


@pytest.mark.parametrize(
    ("reports", "expected_failure"),
    [
        pytest.param(
            [
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("first-rebuild", "build", 0),
                step.CommandReport("control-rebuild", "build", 2),
                step.CommandReport("control-clean", "clean", 0),
            ],
            "at least five",
            id="too-few-builds",
        ),
        pytest.param(
            [
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("first-rebuild", "build", 1),
                step.CommandReport("prepare-None", "build", 4),
                step.CommandReport("control-rebuild", "build", 1),
            ],
            "exactly one",
            id="no-clean",
        ),
        pytest.param(
            [
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("first-rebuild", "build", 0),
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("control-clean", "clean", 0),
                step.CommandReport("control-rebuild", "build", 2),
            ],
            "evicted variant",
            id="rebuild-uncompiled",
        ),
        pytest.param(
            [
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("first-rebuild", "build", 1),
                step.CommandReport("prepare-None", "build", 3),
                step.CommandReport("control-clean", "clean", 0),
                step.CommandReport("control-rebuild", "build", 0),
            ],
            "clean control",
            id="clean-rebuild-uncompiled",
        ),
    ],
)
def test_preparation_rejects_missing_or_uncompiled_commands(
    tmp_path: Path,
    reports: list[step.CommandReport],
    expected_failure: str,
) -> None:
    """A preparation missing a command or a forced recompile must fail."""
    write_reports(tmp_path, reports)
    with pytest.raises(StepFailureError) as captured:
        judge.expect_preparation_commands(
            a_result(),
            target_dir=tmp_path,
            reports_before=0,
        )
    assert expected_failure in str(captured.value), str(captured.value)


def test_assertion_runs_must_not_append_commands(tmp_path: Path) -> None:
    """A pass with no new report lines is accepted; a command is not."""
    write_reports(tmp_path, [step.CommandReport("first-rebuild", "build", 1)])
    before = len(
        judge.parse_report_lines(step.report_path(tmp_path).read_text("utf-8"))
    )
    judge.expect_assertion_pass_without_commands(
        a_result(),
        target_dir=tmp_path,
        reports_before=before,
    )
    write_reports(tmp_path, [step.CommandReport("control-clean", "clean", 0)])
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


def test_the_driver_runs_every_route_and_requires_clean_refusals(
    tmp_path: Path,
) -> None:
    """The driver asks for nextest, plain Cargo and the focused preparation."""
    seen: list[list[str]] = []
    assertion_positions: list[int] = []

    class FakeRunner:
        """A stand-in runner that records argv and files fixed reports."""

        target_dir = tmp_path

        def step(
            self,
            argv: list[str],
            *,
            env_overrides: dict[str, str] | None = None,
        ) -> subprocess.CompletedProcess[str]:
            """Record *argv* and return a fixed result for the route it names."""
            del env_overrides
            seen.append(argv)
            if argv == step.preparation_argv() and seen.count(argv) == 1:
                write_reports(
                    tmp_path,
                    [
                        step.CommandReport("prepare-None", "build", 3),
                        step.CommandReport('prepare-Some("variant-b")', "build", 2),
                        step.CommandReport("first-rebuild", "build", 1),
                        step.CommandReport("prepare-None", "build", 4),
                        step.CommandReport("control-clean", "clean", 0),
                        step.CommandReport("control-rebuild", "build", 2),
                    ],
                )
                return a_result()
            if argv in (
                step.nextest_run_argv(),
                step.default_nextest_argv(),
                step.plain_cargo_argv(),
            ):
                assertion_positions.append(len(seen))
                # The first two assertion-only runs precede preparation and
                # must refuse; the later three pass; the corrupt/missing
                # controls at the end must refuse again.
                position = len(assertion_positions)
                if seen.count(step.preparation_argv()) == 0 or position >= 6:
                    return a_result(
                        returncode=101, stderr=f"run `{step.FOCUSED_REMEDY}`"
                    )
                return a_result()
            return a_result()

        def reports(self) -> list[step.CommandReport]:
            """Return the reports currently written under the target root."""
            path = step.report_path(tmp_path)
            return (
                judge.parse_report_lines(path.read_text("utf-8"))
                if path.exists()
                else []
            )

        def note(self, message: str) -> None:
            """Discard a progress line the real runner would print."""
            del message

    # The corrupt/missing step looks for the record; give it one beneath the
    # isolated target root where Cargo's integration-test scratch area lives.
    record_dir = tmp_path / "tmp"
    record_dir.mkdir(parents=True)
    (record_dir / ".variant-admission-record.json").write_text("{}", encoding="utf-8")

    driver.run_workflow(FakeRunner())  # type: ignore[arg-type] - duck-typed runner
    assert seen[0] == step.nextest_run_argv(), "the first step must be nextest-only"
    assert seen[1] == step.plain_cargo_argv(), "the second step must be plain Cargo"
    assert seen[2] == step.preparation_argv(), "the third step must be preparation"
    assert seen.count(step.preparation_argv()) == 2, "preparation must run twice"
