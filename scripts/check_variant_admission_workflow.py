#!/usr/bin/env python3
"""Prove the variant-admission cold and warm preparation paths end to end.

The variant-admission binary compiles its scratch fixtures only inside its
``nested_fixture_preparation`` test. This script drives an isolated target root
through the real routes and counts fixture build and clean invocations at the
command boundary, so it distinguishes fixture compilation from compilation of
the outer test binary:

1. Run the assertion-only selection under ``make nextest-run`` against an empty
   preparation location and require an actionable refusal naming the focused
   preparation command, with zero fixture commands recorded.
2. Run the same assertion-only selection under plain ``cargo test`` and require
   the same refusal and zero fixture commands.
3. Run ``make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness
   --test variant_admission'`` and require the real builds, the ``cargo clean
   -p`` and both forced recompiles to occur there.
4. Run the assertion-only selection under ``make nextest-run`` again and require
   a pass, with a passing line for every case in
   ``variant_admission_workflow_step.ASSERTION_CASES`` and zero fixture
   commands.
5. Run the same selection under the default nextest profile and require a pass
   with every assertion case reported and zero fixture commands.
6. Run it under plain ``cargo test --locked --offline -p rstest-bdd-harness
   --test variant_admission -- --exact <case> --exact <case>`` (one per case in
   ``ASSERTION_CASES``) with the same effective environment and require a pass
   with every assertion case reported and zero fixture commands.
7. Repeat the focused preparation and require it to reuse the record: the
   preparation case reports passing, with zero fixture commands.
8. Corrupt the record and require the assertion-only selection to refuse,
   then delete the record and require refusal again before restoring the
   original bytes. This proves the record is load-bearing, not merely present.

The check is deliberately not part of ``make test``: it starts from an empty
private target root and pays for the outer build and the tiny fixture builds.
It belongs in its own release-and-PR or scheduled check.

Usage: ``python3 scripts/check_variant_admission_workflow.py [--keep]``.

Exit codes: 0 when every step holds, 1 when any step does not.
"""

import argparse
import shutil
import subprocess  # ruff: ignore[suspicious-subprocess-import] - only catches TimeoutExpired.
import sys
import tempfile
import typing as typ
from pathlib import Path

from prepared_fixture_tree import TreeSurvivedError
from variant_admission_workflow_judgements import (
    StepFailureError,
    expect_assertion_pass_without_commands,
    expect_preparation_commands,
    expect_refusal,
)
from variant_admission_workflow_step import (
    ASSERTION_CASES,
    FOCUSED_REMEDY,
    STEP_TIMEOUT_SECONDS,
    CommandReport,
    default_nextest_argv,
    nextest_run_argv,
    pinned_build_env,
    plain_cargo_argv,
    preparation_argv,
    read_reports,
    run_step,
)

__all__ = [
    "FOCUSED_REMEDY",
    "Runner",
    "StepFailureError",
    "expect_assertion_pass_without_commands",
    "expect_preparation_commands",
    "expect_refusal",
    "find_record",
    "main",
    "run_workflow",
]


class Runner:
    """The step runner and progress stream the driver drives.

    Kept behind a small object so the driver's sequence can be unit-tested
    with a stand-in that records each step instead of spawning Cargo.
    """

    def __init__(self, target_dir: Path) -> None:
        """Bind the runner to one isolated target root.

        Parameters
        ----------
        target_dir : Path
            The isolated target root every step shares.
        """
        self.target_dir = target_dir

    def step(
        self,
        argv: list[str],
        *,
        env_overrides: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """Run one step and return its completed result.

        Parameters
        ----------
        argv : list[str]
            The command and its arguments.
        env_overrides : dict[str, str] | None
            Extra environment values for the step.

        Returns
        -------
        subprocess.CompletedProcess[str]
            The captured result.
        """
        return run_step(argv, target_dir=self.target_dir, env_overrides=env_overrides)

    def reports(self) -> list[CommandReport]:
        """Return the command-boundary reports recorded so far.

        Returns
        -------
        list[CommandReport]
            The reports under the runner's target root.
        """
        return read_reports(self.target_dir)

    @staticmethod
    def note(message: str) -> None:
        """Write one progress line.

        Parameters
        ----------
        message : str
            The progress line to print.
        """
        report(sys.stderr, message)


def _assert_no_reports(runner: Runner, message: str) -> None:
    """Fail with *message* when the command boundary recorded any command."""
    if runner.reports():
        raise StepFailureError(message)


def _assert_no_new_reports(runner: Runner, before: int, message: str) -> None:
    """Fail with *message* when the boundary recorded commands after *before*."""
    if len(runner.reports()) != before:
        raise StepFailureError(message)


def find_record(target_dir: Path) -> Path:
    """Locate the published variant-admission record under *target_dir*.

    Parameters
    ----------
    target_dir : Path
        The isolated target root to search.

    Returns
    -------
    Path
        The first published record found.

    Raises
    ------
    StepFailureError
        If the preparation published no record.
    """
    candidates = list(target_dir.rglob(".variant-admission-record.json"))
    if not candidates:
        msg = (
            "the preparation did not publish a variant-admission record under "
            f"{target_dir}"
        )
        raise StepFailureError(msg)
    return candidates[0]


def _require_empty_tree_refusals(runner: Runner) -> None:
    """Require both assertion routes to refuse before any preparation."""
    runner.note("step 1/8: nextest assertion-only must refuse an empty tree")
    expect_refusal(runner.step(nextest_run_argv()))
    _assert_no_reports(
        runner,
        "an assertion-only nextest run must record zero fixture commands",
    )
    runner.note("step 2/8: plain cargo assertion-only must refuse an empty tree")
    expect_refusal(runner.step(plain_cargo_argv(), env_overrides=pinned_build_env()))
    _assert_no_reports(
        runner,
        "an assertion-only plain Cargo run must record zero fixture commands",
    )


def _require_preparation_runs_commands(runner: Runner) -> int:
    """Run the focused preparation and return the report count it left."""
    runner.note("step 3/8: focused preparation must run the real fixture commands")
    before = len(runner.reports())
    return expect_preparation_commands(
        runner.step(preparation_argv()),
        target_dir=runner.target_dir,
        reports_before=before,
    )


class AssertionRoute(typ.NamedTuple):
    """One way a direct test run selects the assertion cases.

    Attributes
    ----------
    note : str
        The progress line naming the step.
    argv : list[str]
        The command selecting the assertion cases.
    uses_pinned_env : bool
        Whether the route bypasses the Makefile and needs the Makefile's
        effective build flags passed explicitly.
    """

    note: str
    argv: list[str]
    uses_pinned_env: bool


ASSERTION_ROUTES = (
    AssertionRoute(
        "step 4/8: nextest assertion-only must pass with zero commands",
        nextest_run_argv(),
        uses_pinned_env=False,
    ),
    AssertionRoute(
        "step 5/8: default nextest assertion-only must pass with zero commands",
        default_nextest_argv(),
        uses_pinned_env=True,
    ),
    AssertionRoute(
        "step 6/8: plain cargo assertion-only must pass with zero commands",
        plain_cargo_argv(),
        uses_pinned_env=True,
    ),
)


def _require_assertion_routes_pass(runner: Runner, reports_before: int) -> None:
    """Require every assertion route to pass without fixture commands."""
    pinned = pinned_build_env()
    for route in ASSERTION_ROUTES:
        runner.note(route.note)
        env_overrides = pinned if route.uses_pinned_env else None
        expect_assertion_pass_without_commands(
            runner.step(route.argv, env_overrides=env_overrides),
            target_dir=runner.target_dir,
            reports_before=reports_before,
            expected_passes=ASSERTION_CASES,
        )


def _require_second_preparation_reuses(runner: Runner) -> None:
    """Require a repeat preparation to reuse the record without commands."""
    runner.note("step 7/8: a second preparation must reuse the record")
    before = len(runner.reports())
    expect_assertion_pass_without_commands(
        runner.step(preparation_argv()),
        target_dir=runner.target_dir,
        reports_before=before,
    )


def _require_refusal_without_commands(runner: Runner, message: str) -> None:
    """Require an assertion route to refuse and record zero commands."""
    before = len(runner.reports())
    expect_refusal(runner.step(nextest_run_argv()))
    _assert_no_new_reports(runner, before, message)


def _require_record_guards_refuse(runner: Runner) -> None:
    """Require corrupt and missing records to refuse without commands."""
    runner.note("step 8/8: corrupt and missing records must refuse")
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    try:
        record.write_bytes(b'{"format":1,')
        _require_refusal_without_commands(
            runner,
            "a corrupt-record refusal must record zero fixture commands",
        )
        record.unlink()
        _require_refusal_without_commands(
            runner,
            "a missing-record refusal must record zero fixture commands",
        )
    finally:
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(original)


def run_workflow(runner: Runner) -> None:
    """Drive the workflow's steps through *runner*.

    Parameters
    ----------
    runner : Runner
        The step runner and report reader for the isolated target root.

    Notes
    -----
    Each judgement raises [`StepFailureError`] when a step produces the wrong
    outcome.
    """
    _require_empty_tree_refusals(runner)
    reports_before = _require_preparation_runs_commands(runner)
    _require_assertion_routes_pass(runner, reports_before)
    _require_second_preparation_reuses(runner)
    _require_record_guards_refuse(runner)


def report(stream: typ.TextIO, message: str) -> None:
    """Write one progress line to *stream*."""
    print(message, file=stream, flush=True)


def main(argv: list[str] | None = None) -> int:
    """Drive the workflow steps and report the outcome.

    Parameters
    ----------
    argv : list[str] | None
        Command-line arguments, or None to read ``sys.argv``.

    Returns
    -------
    int
        Zero when every step held, one otherwise.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--keep",
        action="store_true",
        help="leave the isolated target root in place for inspection",
    )
    args = parser.parse_args(argv)
    target_dir = Path(tempfile.mkdtemp(prefix="variant-admission-workflow-"))
    report(sys.stderr, f"isolated target root: {target_dir}")
    keep = args.keep
    try:
        run_workflow(Runner(target_dir))
    except (StepFailureError, RuntimeError) as error:
        report(sys.stderr, f"FAILED: {error}")
        return 1
    except subprocess.TimeoutExpired as error:
        report(sys.stderr, f"FAILED: a step exceeded {STEP_TIMEOUT_SECONDS} s: {error}")
        return 1
    except TreeSurvivedError as error:
        keep = True
        report(
            sys.stderr,
            f"FAILED: a step exceeded {STEP_TIMEOUT_SECONDS} s and its "
            f"processes could not be confirmed gone: {error}",
        )
        return 1
    finally:
        if not keep:
            shutil.rmtree(target_dir, ignore_errors=True)
        else:
            report(sys.stderr, f"kept {target_dir}")
    report(sys.stderr, "the variant-admission preparation workflow holds end to end")
    return 0


if __name__ == "__main__":
    sys.exit(main())
