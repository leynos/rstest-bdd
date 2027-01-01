"""Shared machinery for the variant-admission interruption controls.

An interruption control seeds a stand-in compiler through the scratch Cargo
configuration, starts the preparation, waits for the stand-in to announce the
awaited call, interrupts the preparation, and restores every file it seeded.
This module owns that lifecycle, including the failure path: once the
preparation has started, any raised error, including a failed assertion,
terminates the started process and its stand-in before the seeded files are
restored.

The stand-in is terminated and verified separately from the preparation's
Make group, because a stand-in that the bounded runner or an ambient compiler
wrapper starts in a group of its own is not reached by signalling Make's
group.
"""

import os
import time
import typing as typ

from prepared_fixture_tree import terminate_tree
from variant_admission_workflow_judgements import StepFailureError
from variant_admission_workflow_processes import terminate_recorded
from variant_admission_workflow_records import (
    INTERRUPTED_LOG_NAME,
    _write_scratch_config,
    find_record,
)
from variant_admission_workflow_standin import (
    COMPILE_STAND_IN_ACK_NAME,
    STAND_IN_ACK_NAME,
    StandInRecord,
    try_read_record,
    write_compile_stand_in,
    write_stand_in,
)
from variant_admission_workflow_step import (
    PREPARATION_TIMEOUT_SECONDS,
    preparation_argv,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess
    from pathlib import Path

    import check_variant_admission_workflow as driver

#: Bound on waiting for a stand-in compiler to announce its awaited call.
#:
#: The started preparation builds the outer test binary against the isolated
#: target root before a probe or fixture command reaches the stand-in, so the
#: bound is the preparation step's whole allowance rather than a warm-binary
#: figure.
ACK_TIMEOUT_SECONDS = float(PREPARATION_TIMEOUT_SECONDS)

#: How often the stand-in's acknowledgement record is polled.
ACK_POLL_SECONDS = 0.05


class StandInWait(typ.NamedTuple):
    """What a wait for a stand-in announcement is looking for."""

    ack: Path
    matches: cabc.Callable[[StandInRecord], bool]
    what: str


class StandInControl(typ.NamedTuple):
    """The files, report baseline, and process one interruption control owns."""

    record: Path
    original: bytes
    config: Path
    ack: Path
    script: Path
    before: int
    log_path: Path
    process: subprocess.Popen[str]
    what: str


class UnknownTerminationError(StepFailureError):
    """A preparation or stand-in process could not be confirmed gone.

    Raised when a control's cleanup cannot confirm that every process it
    started has exited. The driver keeps the isolated target root when it
    catches this, because a process that may still be running may still be
    writing into that tree.
    """


def log_tail(log_path: Path, limit: int = 4000) -> str:
    """Return the last *limit* characters of *log_path*, or a missing note."""
    try:
        return log_path.read_text(encoding="utf-8", errors="replace")[-limit:]
    except OSError as error:
        return f"<no log: {error}>"


def require_record_invalidated(record: Path, what: str) -> None:
    """Require the preparation to have discarded the previous record."""
    if record.exists():
        msg = (
            "the preparation had not invalidated the previous record when "
            f"the stand-in acknowledged the {what}"
        )
        raise StepFailureError(msg)


def await_stand_in(
    wait_for: StandInWait,
    process: subprocess.Popen[str],
    log_path: Path,
    *,
    bound: float | None = None,
) -> StandInRecord:
    """Wait until a stand-in record matches, or the preparation exits.

    The stand-in overwrites its record on every invocation, so a read made
    while it is being written may be incomplete; such a read is skipped in
    favour of the next poll. The output goes to *log_path*, not a pipe, so a
    failure quotes it without draining a buffer the running tree might fill.

    Returns
    -------
    StandInRecord
        The first acknowledgement matching ``wait_for.matches``.

    Raises
    ------
    StepFailureError
        If the preparation exits before the awaited call, or the bound
        expires.
    """
    limit = ACK_TIMEOUT_SECONDS if bound is None else bound
    waited = 0.0
    latest: StandInRecord | None = None
    while waited < limit:
        record = try_read_record(wait_for.ack)
        if record is not None:
            latest = record
            if wait_for.matches(record):
                return record
        if process.poll() is not None:
            msg = (
                "the preparation exited before the stand-in reached "
                f"{wait_for.what}: rc={process.returncode}, latest record "
                f"{latest!r}\noutput tail:\n{log_tail(log_path)}"
            )
            raise StepFailureError(msg)
        time.sleep(ACK_POLL_SECONDS)
        waited += ACK_POLL_SECONDS
    msg = (
        f"the stand-in compiler reached no {wait_for.what} within the "
        f"{limit:g} s bound; latest record {latest!r}; output tail:\n"
        f"{log_tail(log_path)}"
    )
    raise StepFailureError(msg)


def stop_tree(runner: driver.Runner, process: subprocess.Popen[str] | None) -> None:
    """Interrupt the started preparation, or confirm its group has emptied.

    Called on every path, including after an assertion failure, so a process
    the control started is never left behind when the files it read are
    restored. A leader that has already exited still has to be checked: a
    descendant may be left in its process group, and the driver would then
    remove the target root it is writing to. Once the leader is reaped its id
    may be reused, so that case is only probed, never signalled;
    [`terminate_tree`] owns that rule and reports a surviving group by raising
    ``TreeSurvivedError``, which the driver treats as a reason to keep the
    target root.
    """
    if process is not None and process.poll() is None:
        runner.interrupt(process)
    elif process is not None:
        # The leader is already reaped, so its group cannot be signalled;
        # terminate_tree will only probe it and report a member that remains.
        terminate_tree(process)


def require_stand_in_gone(record: StandInRecord, what: str) -> None:
    """Terminate and verify the recorded stand-in, failing if it survived.

    Raises
    ------
    UnknownTerminationError
        If the stand-in's process or its own process group outlived the
        bounded termination after ``SIGKILL``.
    """
    if not terminate_recorded(record):
        msg = (
            f"the stand-in compiler's {what} process {record.pid} (group "
            f"{record.pgid}) survived interruption; the preparation's Make group "
            "was terminated, so the stand-in group must be verified separately"
        )
        raise UnknownTerminationError(msg)


def stop_failed_control(
    runner: driver.Runner,
    process: subprocess.Popen[str],
    record: StandInRecord | None,
    what: str,
) -> None:
    """Stop a control that raised before its normal interruption.

    The started preparation is terminated first and the recorded stand-in is
    terminated and verified in a ``finally`` clause, so both terminations are
    attempted even when the first raises. A survivor raises
    ``UnknownTerminationError``, which the driver treats as a reason to keep
    the target root; the original error propagates unchanged when both
    terminations succeed.
    """
    try:
        stop_tree(runner, process)
    finally:
        if record is not None:
            require_stand_in_gone(record, what)


def _install_compile_stand_in(scratch: Path) -> tuple[Path, Path, Path]:
    """Write the compile stand-in and select it through the scratch config.

    Returns
    -------
    tuple[Path, Path, Path]
        The scratch config path, the stand-in script path, and the stand-in's
        acknowledgement path.
    """
    real_rustc = os.environ.get("RUSTC") or "rustc"
    script = write_compile_stand_in(scratch, real_rustc)
    config = scratch / ".cargo" / "config.toml"
    _write_scratch_config(config, f'[build]\nrustc = "{script.as_posix()}"\n')
    return config, script, scratch / COMPILE_STAND_IN_ACK_NAME


def begin_control(
    runner: driver.Runner,
    *,
    compile_stand_in: bool,
    what: str,
) -> StandInControl:
    """Install a stand-in and start the preparation for an interruption.

    Returns
    -------
    StandInControl
        The seeded files, report baseline, and started preparation.
    """
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    scratch = record.parent
    if compile_stand_in:
        config, script, ack = _install_compile_stand_in(scratch)
    else:
        script = write_stand_in(scratch)
        config = scratch / ".cargo" / "config.toml"
        _write_scratch_config(config, f'[build]\nrustc = "{script.as_posix()}"\n')
        ack = scratch / STAND_IN_ACK_NAME
    before = len(runner.reports())
    log_path = runner.target_dir / INTERRUPTED_LOG_NAME
    try:
        process = runner.start(preparation_argv(), log_path=log_path)
    except BaseException:
        for path in (config, ack, script):
            path.unlink(missing_ok=True)
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(original)
        raise
    return StandInControl(
        record, original, config, ack, script, before, log_path, process, what
    )


def await_control(
    runner: driver.Runner,
    control: StandInControl,
    matches: cabc.Callable[[StandInRecord], bool],
) -> StandInRecord:
    """Wait for the control's stand-in, cleaning up if anything raises.

    Returns
    -------
    StandInRecord
        The matching stand-in record.
    """
    wait_for = StandInWait(control.ack, matches, control.what)
    record: StandInRecord | None = None
    try:
        record = await_stand_in(wait_for, control.process, control.log_path)
        require_record_invalidated(control.record, control.what)
    except BaseException:
        stop_failed_control(
            runner,
            control.process,
            record or try_read_record(control.ack),
            control.what,
        )
        raise
    return record


def finish_control(
    runner: driver.Runner,
    control: StandInControl,
    stand_in: StandInRecord | None,
) -> None:
    """Stop the preparation and stand-in and restore the seeded files.

    The seeded files are restored on every path, including when a process
    cannot be confirmed gone. A survivor is reported as
    ``UnknownTerminationError`` instead of being suppressed, so the driver
    keeps the target root it may still be writing into. The stand-in is
    stopped in a ``finally`` clause so a failed preparation stop does not skip
    it.
    """
    try:
        stop_tree(runner, control.process)
    finally:
        _stop_stand_in_and_restore(control, stand_in)


def _stop_stand_in_and_restore(
    control: StandInControl,
    stand_in: StandInRecord | None,
) -> None:
    """Stop the recorded stand-in, then restore the seeded files."""
    try:
        if stand_in is not None:
            require_stand_in_gone(stand_in, control.what)
    finally:
        for path in (control.ack, control.config, control.script):
            path.unlink(missing_ok=True)
        control.record.parent.mkdir(parents=True, exist_ok=True)
        control.record.write_bytes(control.original)
