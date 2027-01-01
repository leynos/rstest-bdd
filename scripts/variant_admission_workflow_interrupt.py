"""Interrupt controls proving a stopped preparation leaves no testable state.

Two controls interrupt a running preparation. The first stops it while the
key's compiler probe is blocked, proving the previous record is discarded
before any probe starts and is not republished. The second stops it while a
fixture Cargo command is running, proving the command-boundary report records
the attempted command before the bounded wait: a report showing zero started
lines must mean no command was tried, not that the process died before it
could report.

The shared lifecycle lives in ``variant_admission_workflow_controls``: each
control's cleanup runs on every failure path, terminating the started process
and the recorded stand-in before restoring the files it seeded.
"""

import typing as typ

from variant_admission_workflow_controls import (
    await_control,
    begin_control,
    finish_control,
    require_stand_in_gone,
)
from variant_admission_workflow_judgements import StepFailureError, expect_refusal
from variant_admission_workflow_records import (
    _direct_reader_routes,
    _remove_scratch_config,
    _require_refusal_without_commands,
)
from variant_admission_workflow_standin import (
    StandInRecord,
    is_compile_record,
    is_probe_record,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

    import check_variant_admission_workflow as driver
    from variant_admission_workflow_report import CommandReport


def _assert_no_new_reports(runner: driver.Runner, before: int, message: str) -> None:
    """Fail with *message* when the boundary recorded commands after *before*."""
    if len(runner.reports()) != before:
        raise StepFailureError(message)


def _require_unpublished_after_fixture_interruption(record: Path) -> None:
    """Require the interrupted fixture command to have left no current record."""
    if record.exists():
        msg = (
            "an interrupted preparation left a current record behind; a "
            "preparation interrupted during a fixture command must leave none"
        )
        raise StepFailureError(msg)


def _require_unpaired_fixture_attempt(added: list[CommandReport]) -> None:
    """Require *added* reports to hold a started attempt and no completion."""
    started = [report for report in added if report.phase == "started"]
    finished = [report for report in added if report.phase == "finished"]
    if not started:
        msg = (
            "an interrupted fixture command left no started attempt in the "
            f"command report; the report read {added}"
        )
        raise StepFailureError(msg)
    if finished:
        msg = (
            "a fixture command interrupted while running must not carry a "
            f"finished line; the report read {added}"
        )
        raise StepFailureError(msg)


def _require_interrupted_fixture_command_leaves_attempt(
    runner: driver.Runner,
) -> None:
    """Require an interrupted fixture command to leave its started attempt.

    A current record is seeded and the compile stand-in is selected. The
    activated preparation is started in its own session; the control waits
    until the stand-in announces that it is compiling the fixture crate, then
    interrupts the preparation while that command is still running. The
    command-boundary report must carry a ``phase=started`` line and no
    ``phase=finished`` line for that command, and the previous record must
    have been discarded and not republished. The stand-in's own process is
    terminated and verified separately, because the preparation's Make group
    does not include it when an ambient compiler wrapper launched it.
    """
    runner.note(
        "step 15/15: an interrupted fixture command must leave its started attempt"
    )
    what = "fixture compilation"
    control = begin_control(runner, compile_stand_in=True, what=what)
    stand_in: StandInRecord | None = None
    try:
        stand_in = await_control(runner, control, is_compile_record)
        runner.interrupt(control.process)
        require_stand_in_gone(stand_in, what)
        _require_unpublished_after_fixture_interruption(control.record)
        _require_unpaired_fixture_attempt(runner.reports()[control.before :])
        _remove_scratch_config(control.config)
        _require_refusal_without_commands(
            runner,
            "readers after an interrupted fixture command must record no commands",
        )
    finally:
        finish_control(runner, control, stand_in)


def _require_interrupted_preparation_leaves_no_record(runner: driver.Runner) -> None:
    """Require an interrupted preparation to leave no current record.

    A current record is seeded, the scratch Cargo configuration selects a
    stand-in compiler that acknowledges ``-vV`` and blocks, and the activated
    preparation is started in its own session. Once the acknowledgement
    arrives the record must already have been invalidated (the preparation
    discards it before probing the key); the process tree is then terminated
    and reaped, and the stand-in's own probe group is terminated and verified
    separately. No record may be published and zero fixture commands may be
    recorded. After restoring the scratch configuration both direct readers
    must refuse.

    Raises
    ------
    StepFailureError
        If the stand-in never acknowledges, invalidation did not occur, the
        stand-in group survived, or a record is published or a command
        recorded.
    """
    runner.note("step 14/15: an interrupted preparation must leave no current record")
    what = "`-vV` probe"
    control = begin_control(runner, compile_stand_in=False, what=what)
    probe: StandInRecord | None = None
    try:
        probe = await_control(runner, control, is_probe_record)
        runner.interrupt(control.process)
        require_stand_in_gone(probe, what)
        if control.record.exists():
            msg = (
                "an interrupted preparation left a current record behind; a "
                "preparation interrupted before publication must leave none"
            )
            raise StepFailureError(msg)
        _assert_no_new_reports(
            runner,
            control.before,
            "an interrupted preparation must record zero fixture commands",
        )
        _remove_scratch_config(control.config)
        for argv, env_overrides in _direct_reader_routes():
            expect_refusal(runner.step(argv, env_overrides=env_overrides))
        _assert_no_new_reports(
            runner,
            control.before,
            "the readers after an interrupted preparation must record zero commands",
        )
    finally:
        finish_control(runner, control, probe)
