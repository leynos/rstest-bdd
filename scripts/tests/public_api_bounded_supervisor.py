"""Supervise a bounded-runner case from an outer process.

Interrupting a runner can unwind through an unbounded wait, so this module
enforces the deadline separately and kills the runner and descendant groups.
"""

import contextlib
import dataclasses
import json
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - starts this fixed test helper argv.
import sys
import time
import typing as typ
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded as bounded

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: The longest one process-group cleanup waits after ``SIGKILL``.
CLEANUP_SECONDS = 5.0

#: How often cleanup checks whether a process group has emptied.
POLL_SECONDS = 0.01

#: Extra time the test-side wrapper allows the supervisor beyond its deadline.
SUPERVISOR_GRACE_SECONDS = 5.0


@dataclasses.dataclass(frozen=True, slots=True)
class SupervisorOutcome:
    """What the supervisor recorded about one supervised run.

    ``outcome`` is ``"completed"`` or ``"deadline-exceeded"``; the remaining
    fields describe the runner and elapsed cleanup time.
    """

    outcome: str
    runner_outcome: str | None
    runner_returncode: int | None
    elapsed: float


@dataclasses.dataclass(frozen=True, slots=True)
class SupervisedRun:
    """Inputs and file locations for one supervised bounded-runner case.

    ``report`` holds the supervisor's report with the runner's pid and report
    files beside it; ``descendant_pid_file`` is where the program records its
    own pid; ``runner_timeout`` and ``deadline`` are the inner and outer
    bounds.
    """

    program: str
    cwd: Path
    report: Path
    descendant_pid_file: Path
    runner_timeout: float
    deadline: float

    @property
    def runner_pid_file(self) -> Path:
        """The runner process-id file beside the report."""
        return self.report.with_name(f"{self.report.name}.runner.pid")

    @property
    def runner_report(self) -> Path:
        """The runner's own report file beside the report."""
        return self.report.with_name(f"{self.report.name}.runner.json")


def _write_report(path: Path, report: SupervisorOutcome) -> None:
    """Write *report* as JSON to *path*."""
    payload: dict[str, object] = dataclasses.asdict(report)
    path.write_text(json.dumps(payload), encoding="utf-8")


def _report_object(path: Path) -> dict[str, typ.Any]:
    """Read *path* and return its JSON object, rejecting other shapes."""
    try:
        raw = path.read_text(encoding="utf-8")
    except OSError as error:
        message = "the supervisor wrote no report"
        raise RuntimeError(message) from error
    try:
        data = json.loads(raw)
    except json.JSONDecodeError as error:
        message = "the supervisor report is unreadable"
        raise RuntimeError(message) from error
    if not isinstance(data, dict):
        message = "the supervisor report is not an object"
        raise TypeError(message)
    return data


def _read_report(path: Path) -> SupervisorOutcome:
    """Read and validate the supervisor report at *path*."""
    data = _report_object(path)
    outcome = data.get("outcome")
    elapsed = data.get("elapsed")
    runner_outcome = data.get("runner_outcome")
    runner_returncode = data.get("runner_returncode")
    malformed = (
        not isinstance(outcome, str)
        or not isinstance(elapsed, int | float)
        or (runner_outcome is not None and not isinstance(runner_outcome, str))
        or (runner_returncode is not None and not isinstance(runner_returncode, int))
    )
    if malformed:
        message = "the supervisor report is malformed"
        raise TypeError(message)
    return SupervisorOutcome(
        outcome=outcome,
        runner_outcome=runner_outcome,
        runner_returncode=runner_returncode,
        elapsed=float(elapsed),
    )


def _read_runner_outcome(path: Path) -> str | None:
    """Return what the runner reported, or ``None`` when it wrote nothing."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except OSError, json.JSONDecodeError:
        return None
    outcome = data.get("outcome") if isinstance(data, dict) else None
    return outcome if isinstance(outcome, str) else None


def _read_pid(path: Path) -> int | None:
    """Return the process id recorded in *path*, or ``None`` when absent."""
    try:
        return int(path.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return None


def _kill_group(pid: int) -> None:
    """Send ``SIGKILL`` to the process group identified by *pid*."""
    with contextlib.suppress(OSError):
        os.killpg(pid, signal.SIGKILL)


def _await_group_gone(group: int, deadline: float) -> None:
    """Wait until *deadline* for *group* to have no members."""
    while time.monotonic() < deadline:
        try:
            os.killpg(group, 0)
        except ProcessLookupError:
            return
        time.sleep(POLL_SECONDS)


def _wait_for_pid(path: Path, deadline: float) -> int | None:
    """Wait until *deadline* for *path* to name a process id."""
    while time.monotonic() < deadline:
        pid = _read_pid(path)
        if pid is not None:
            return pid
        time.sleep(POLL_SECONDS)
    return _read_pid(path)


def _end_groups(runner: subprocess.Popen[bytes], descendant_pid_file: Path) -> None:
    """Kill *runner* and the recorded descendant group, and reap the runner."""
    _kill_group(runner.pid)
    descendant = _wait_for_pid(descendant_pid_file, time.monotonic() + CLEANUP_SECONDS)
    if descendant is not None:
        _kill_group(descendant)
    with contextlib.suppress(subprocess.TimeoutExpired):
        runner.wait(timeout=CLEANUP_SECONDS)
    gone_by = time.monotonic() + CLEANUP_SECONDS
    for group in (runner.pid, descendant):
        if group is not None:
            _await_group_gone(group, gone_by)


def _run_case(argv: cabc.Sequence[str]) -> int:
    """Run the bounded child and write whether ``TimeoutExpired`` was raised."""
    if len(argv) != 4:  # ruff: ignore[magic-value-comparison] - fixed CLI arity.
        message = "usage: runner REPORT TIMEOUT CWD PROGRAM"
        raise SystemExit(message)
    report_text, timeout_text, cwd_text, program = argv
    try:
        bounded.run_bounded(
            [sys.executable, "-c", program],
            cwd=Path(cwd_text),
            env=os.environ.copy(),
            timeout=float(timeout_text),
        )
    except subprocess.TimeoutExpired:
        outcome = "timeout-expired"
    except (bounded.TreeSurvivedError, OSError, ValueError) as error:
        outcome = f"error:{type(error).__name__}:{error}"
    else:
        outcome = "returned"
    Path(report_text).write_text(json.dumps({"outcome": outcome}), encoding="utf-8")
    return 0


def _parse_supervise(argv: cabc.Sequence[str]) -> SupervisedRun:
    """Parse the ``supervise`` arguments into a validated run."""
    if len(argv) != 6:  # ruff: ignore[magic-value-comparison] - fixed CLI arity.
        message = "usage: supervise REPORT DEADLINE DESCENDANT_PID TIMEOUT CWD PROGRAM"
        raise SystemExit(message)
    report_text, deadline_text, descendant_text, timeout_text, cwd_text, program = argv
    return SupervisedRun(
        program=program,
        cwd=Path(cwd_text),
        report=Path(report_text),
        descendant_pid_file=Path(descendant_text),
        runner_timeout=float(timeout_text),
        deadline=float(deadline_text),
    )


def _runner_argv(run: SupervisedRun) -> list[str]:
    """Return the argv that starts the runner child for *run*."""
    return [
        sys.executable,
        str(Path(__file__).resolve()),
        "runner",
        str(run.runner_report),
        str(run.runner_timeout),
        str(run.cwd),
        run.program,
    ]


def _publish_runner_pid(pid_file: typ.TextIO, pid: int) -> None:
    """Write *pid* to the open runner pid file and flush it."""
    pid_file.write(f"{pid}\n")
    pid_file.flush()


def _start_runner(run: SupervisedRun) -> subprocess.Popen[bytes]:
    """Start the runner in its own session and record its process id.

    The pid file is opened before the runner starts, so a path or permission
    failure cannot leave an unidentified runner behind. If writing or closing
    the open file fails, the runner's group is killed and reaped before the
    error propagates.

    Returns
    -------
    subprocess.Popen[bytes]
        The started runner.

    Raises
    ------
    OSError
        When the pid file cannot be opened or written; the runner is cleaned
        up when it has already started.
    """
    runner: subprocess.Popen[bytes] | None = None
    try:
        with run.runner_pid_file.open("w", encoding="utf-8") as pid_file:
            # The caller's scope owns the runner; this helper only starts it.
            # pylint: disable-next=consider-using-with
            runner = subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
                _runner_argv(run),
                cwd=run.cwd,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                start_new_session=True,
            )
            _publish_runner_pid(pid_file, runner.pid)
    except OSError:
        if runner is not None:
            _end_groups(runner, run.descendant_pid_file)
        raise
    return runner


def _supervise(argv: cabc.Sequence[str]) -> int:
    """Run the runner under a deadline and report what happened."""
    run = _parse_supervise(argv)
    runner = _start_runner(run)
    started = time.monotonic()
    try:
        returncode = runner.wait(timeout=run.deadline)
    except subprocess.TimeoutExpired:
        _end_groups(runner, run.descendant_pid_file)
        _write_report(
            run.report,
            SupervisorOutcome(
                outcome="deadline-exceeded",
                runner_outcome=None,
                runner_returncode=runner.returncode,
                elapsed=time.monotonic() - started,
            ),
        )
        return 1
    _write_report(
        run.report,
        SupervisorOutcome(
            outcome="completed",
            runner_outcome=_read_runner_outcome(run.runner_report),
            runner_returncode=returncode,
            elapsed=time.monotonic() - started,
        ),
    )
    return 0


def _supervisor_argv(run: SupervisedRun) -> list[str]:
    """Return the argv that starts the supervisor child for *run*."""
    run_arguments = [
        str(run.report),
        str(run.deadline),
        str(run.descendant_pid_file),
        str(run.runner_timeout),
        str(run.cwd),
        run.program,
    ]
    return [sys.executable, str(Path(__file__).resolve()), "supervise", *run_arguments]


def _cleanup_recorded(run: SupervisedRun) -> None:
    """Kill any process groups recorded for a run whose report failed."""
    for pid_file in (run.runner_pid_file, run.descendant_pid_file):
        pid = _read_pid(pid_file)
        if pid is not None:
            _kill_group(pid)


def _abandon_supervisor(
    supervisor: subprocess.Popen[bytes], run: SupervisedRun
) -> None:
    """Kill a stuck supervisor and any recorded groups it left behind."""
    _kill_group(supervisor.pid)
    _cleanup_recorded(run)
    with contextlib.suppress(subprocess.TimeoutExpired):
        supervisor.wait(timeout=CLEANUP_SECONDS)


def run_supervised(run: SupervisedRun) -> SupervisorOutcome:
    """Run a bounded-runner case through a separate supervisor process.

    Returns
    -------
    SupervisorOutcome
        What the supervisor recorded.

    Raises
    ------
    RuntimeError
        When the supervisor outlives its grace period or writes no valid
        report.
    TypeError
        When the supervisor report is not an object or is malformed.
    """
    run.report.unlink(missing_ok=True)
    run.runner_report.unlink(missing_ok=True)
    run.runner_pid_file.unlink(missing_ok=True)
    with subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        _supervisor_argv(run),
        cwd=run.cwd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        start_new_session=True,
    ) as supervisor:
        try:
            supervisor.wait(timeout=run.deadline + SUPERVISOR_GRACE_SECONDS)
        except subprocess.TimeoutExpired:
            _abandon_supervisor(supervisor, run)
            message = "the supervisor outlived its grace period"
            raise RuntimeError(message) from None
    try:
        return _read_report(run.report)
    except RuntimeError, TypeError:
        _cleanup_recorded(run)
        raise


def main(argv: cabc.Sequence[str] | None = None) -> int:
    """Dispatch the supervisor and runner roles selected by *argv*."""
    arguments = list(sys.argv[1:] if argv is None else argv)
    if not arguments:
        message = "usage: supervisor.py ROLE ..."
        raise SystemExit(message)
    role, *rest = arguments
    if role == "supervise":
        return _supervise(rest)
    if role == "runner":
        return _run_case(rest)
    message = "unknown role"
    raise SystemExit(message)


if __name__ == "__main__":
    raise SystemExit(main())
