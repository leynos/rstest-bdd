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
3. Run the whole variant-admission binary under the default nextest profile,
   with no filter and no activation marker, and require the same refusal and
   zero fixture commands with no record published.
4. Run the whole binary under plain ``cargo test`` and require the same refusal
   and zero fixture commands with no record published.
5. Run ``make prepare-nested-fixtures PREPARE_FLAGS='-p rstest-bdd-harness
   --test variant_admission'`` and require the real builds, the ``cargo clean
   -p`` and both forced recompiles to occur there.
6. Run the assertion-only selection under ``make nextest-run`` again and require
   a pass, with a passing line for every case in
   ``variant_admission_workflow_step.ASSERTION_CASES`` and zero fixture
   commands.
7. Run the same selection under the default nextest profile and require a pass
   with every assertion case reported and zero fixture commands.
8. Run it under plain ``cargo test --locked --offline -p rstest-bdd-harness
   --test variant_admission -- --exact <case> <case>`` (one per case in
   ``ASSERTION_CASES``) with the same effective environment and require a pass
   with every assertion case reported and zero fixture commands.
9. Run the whole variant-admission binary under the default nextest profile
   again: both assertion cases must pass, the preparation hook must be an
   inactive no-op that still reports passing, zero fixture commands may be
   recorded, and the record bytes must be unchanged.
10. Run the whole binary under plain ``cargo test`` and require the same warm
    pass, zero fixture commands and unchanged record bytes.
11. Repeat the focused preparation and require it to reuse the record: the
    preparation case reports passing, with zero fixture commands.
12. Make the record stale through a real scratch Cargo configuration change
    (``[build] jobs = 1``) with its JSON bytes unchanged, corrupt it, then
    delete it, and require every reader route to refuse after each change with
    zero fixture commands; removing the scratch configuration must make the
    unchanged record accepted again. This proves the record is load-bearing,
    not merely present.
13. Make the key probe fail through an unparsable Cargo configuration at the
    scratch root and require the failed preparation to leave no current record
    and record zero fixture commands.
14. Seed a current record, select a stand-in compiler that acknowledges
    ``-vV`` and blocks, interrupt the preparation once the acknowledgement
    arrives, and require no published record or fixture commands; after
    restoring the configuration both direct readers must refuse. The stand-in
    leads its own probe process group, so that group is terminated and verified
    separately from the preparation's Make group.
15. Seed a current record and select a compile-gating stand-in compiler that
    delegates queries and blocks only on the fixture crate's compilation.
    Interrupt the preparation once that compilation is announced and require
    the command-boundary report to carry its ``phase=started`` attempt and no
    ``phase=finished`` completion, the previous record to be discarded and not
    republished, the stand-in process to be gone, and every reader route to
    refuse after the configuration is restored.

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

from prepared_fixture_tree import TreeSurvivedError, abandon_pipes, terminate_tree
from variant_admission_workflow_controls import UnknownTerminationError
from variant_admission_workflow_execution import run_step, start_step
from variant_admission_workflow_interrupt import (
    _require_interrupted_fixture_command_leaves_attempt,
    _require_interrupted_preparation_leaves_no_record,
)
from variant_admission_workflow_judgements import (
    StepFailureError,
    expect_assertion_pass_without_commands,
    expect_preparation_commands,
    expect_refusal,
)
from variant_admission_workflow_records import (
    _require_failed_preparation_leaves_no_record,
    _require_record_guards_refuse,
    find_record,
)
from variant_admission_workflow_report import CommandReport, read_reports
from variant_admission_workflow_routes import (
    require_assertion_routes_pass,
    require_empty_tree_refusals,
    require_preparation_runs_commands,
    require_second_preparation_reuses,
    require_unfiltered_refusals,
    require_unfiltered_warm_routes_pass,
)
from variant_admission_workflow_step import (
    FOCUSED_REMEDY,
    PREPARATION_TIMEOUT_SECONDS,
    STEP_TIMEOUT_SECONDS,
    step_timeout_seconds,
)

__all__ = [
    "FOCUSED_REMEDY",
    "Runner",
    "StepFailureError",
    "UnknownTerminationError",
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
        return run_step(
            argv,
            target_dir=self.target_dir,
            env_overrides=env_overrides,
            timeout_seconds=step_timeout_seconds(argv),
        )

    def start(
        self, argv: list[str], *, log_path: Path | None = None
    ) -> subprocess.Popen[str]:
        """Start one step without waiting, for the interrupted-preparation control.

        Parameters
        ----------
        argv : list[str]
            The command and its arguments.
        log_path : Path | None
            When given, the file that receives the step's combined output.

        Returns
        -------
        subprocess.Popen[str]
            The running step in its own process group.
        """
        return start_step(argv, target_dir=self.target_dir, log_path=log_path)

    @staticmethod
    def interrupt(process: subprocess.Popen[str]) -> None:
        """Terminate a started step's whole process tree and reap it within a bound.

        [`terminate_tree`] sends ``SIGTERM`` and then ``SIGKILL`` to the step's
        group and reaps the leader within its grace period. When it cannot
        confirm the tree gone it raises [`TreeSurvivedError`]; waiting for the
        process again here would be the unbounded wait that error exists to
        avoid, so the process is abandoned instead: its pipes are released and
        the error reaches the driver, which keeps the target root.

        Parameters
        ----------
        process : subprocess.Popen[str]
            The process group to terminate.

        Raises
        ------
        TreeSurvivedError
            If the tree could not be confirmed gone; the process is left
            unreaped.
        """
        try:
            terminate_tree(process)
        except TreeSurvivedError:
            abandon_pipes(process)
            raise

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
    require_empty_tree_refusals(runner)
    require_unfiltered_refusals(runner)
    reports_before = require_preparation_runs_commands(runner)
    require_assertion_routes_pass(runner, reports_before)
    require_unfiltered_warm_routes_pass(runner, reports_before)
    require_second_preparation_reuses(runner)
    _require_record_guards_refuse(runner)
    _require_failed_preparation_leaves_no_record(runner)
    _require_interrupted_preparation_leaves_no_record(runner)
    _require_interrupted_fixture_command_leaves_attempt(runner)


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
    except UnknownTerminationError as error:
        keep = True
        report(
            sys.stderr,
            f"FAILED: a started process could not be confirmed gone, so the "
            f"isolated target root is kept: {error}",
        )
        return 1
    except (StepFailureError, RuntimeError) as error:
        report(sys.stderr, f"FAILED: {error}")
        return 1
    except subprocess.TimeoutExpired as error:
        report(
            sys.stderr,
            f"FAILED: a step exceeded its {STEP_TIMEOUT_SECONDS} s or "
            f"{PREPARATION_TIMEOUT_SECONDS} s bound: {error}",
        )
        return 1
    except TreeSurvivedError as error:
        keep = True
        report(
            sys.stderr,
            f"FAILED: a step exceeded its bound and its "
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
