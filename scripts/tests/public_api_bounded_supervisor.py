"""Supervise a bounded-runner case from an outer process.

Interrupting a runner can unwind through an unbounded wait, so this module
enforces the deadline separately and kills the runner and descendant groups.
Cleanup uses the child group recorded by the runner and, when a stalled runner
has not published it, groups found in the process tree.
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
from public_api_process_groups import child_process_groups
from public_api_supervisor_report import (
    SupervisorOutcome,
    read_report,
    read_runner_outcome,
    write_report,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from public_api_windows import WindowsJob

#: The longest one process-group cleanup waits after ``SIGKILL``.
CLEANUP_SECONDS = 5.0

#: How often cleanup checks whether a process group has emptied.
POLL_SECONDS = 0.01

#: Extra time the test-side wrapper allows the supervisor beyond its deadline.
SUPERVISOR_GRACE_SECONDS = 5.0

#: Test seam naming a file where the runner stops before publishing its child.
RUNNER_STALL_ENV = "PUBLIC_API_TEST_STALL_RUNNER_BEFORE_CHILD_PID"


@dataclasses.dataclass(frozen=True, slots=True)
class SupervisedRun:
    """Inputs and file locations for one supervised bounded-runner case.

    ``report`` holds the supervisor's report with the runner's pid and report
    files beside it; ``descendant_pid_file`` is where the program records its
    own pid; the child group is recorded beside the report. ``runner_timeout``
    and ``deadline`` are the inner and outer bounds.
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

    @property
    def child_pid_file(self) -> Path:
        """The file the runner records the child's process-group id in."""
        return self.report.with_name(f"{self.report.name}.child.pid")


def _read_pid(path: Path) -> int | None:
    """Return the process id recorded in *path*, or ``None`` when absent."""
    try:
        return int(path.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return None


def _signal_group(pid: int, sig: int) -> None:
    """Send *sig* to the process group identified by *pid*."""
    with contextlib.suppress(OSError):
        os.killpg(pid, sig)


def _await_group_gone(group: int, deadline: float) -> None:
    """Wait until *deadline* for *group* to have no members."""
    while time.monotonic() < deadline:
        try:
            os.killpg(group, 0)
        except ProcessLookupError:
            return
        time.sleep(POLL_SECONDS)


def _end_groups(runner: subprocess.Popen[bytes], child_pid_file: Path) -> None:
    """Kill *runner*, its child groups, and any recorded child group."""
    _signal_group(runner.pid, signal.SIGSTOP)
    groups: set[int] = set()
    for _ in range(10):
        groups.update(child_process_groups(runner.pid))
        recorded = _read_pid(child_pid_file)
        if recorded is not None:
            groups.add(recorded)
        if groups or runner.poll() is not None:
            break
        time.sleep(POLL_SECONDS)
    _signal_group(runner.pid, signal.SIGKILL)
    groups.update(child_process_groups(runner.pid))
    recorded = _read_pid(child_pid_file)
    if recorded is not None:
        groups.add(recorded)
    for group in sorted(groups):
        _signal_group(group, signal.SIGKILL)
    with contextlib.suppress(subprocess.TimeoutExpired):
        runner.wait(timeout=CLEANUP_SECONDS)
    gone_by = time.monotonic() + CLEANUP_SECONDS
    for group in sorted(groups | {runner.pid}):
        _await_group_gone(group, gone_by)


@contextlib.contextmanager
def _record_child_start(pid_file: typ.TextIO) -> cabc.Generator[None]:
    """Record the bounded child's process-group id from the parent as it starts."""
    original_start = bounded._start_process

    def start(
        stack: contextlib.ExitStack,
        argv: cabc.Sequence[str],
        *,
        cwd: Path,
        env: cabc.Mapping[str, str],
    ) -> tuple[subprocess.Popen[str], WindowsJob | None]:
        """Start the child, publish its PID, and return it for the run."""
        process, job = original_start(stack, argv, cwd=cwd, env=env)
        # Test-only seam: let a regression stop the runner after spawning the
        # child and before it publishes the child's process-group id.
        stall_path = os.environ.get(RUNNER_STALL_ENV)
        if stall_path:
            Path(stall_path).write_text(str(process.pid), encoding="utf-8")
            os.kill(os.getpid(), signal.SIGSTOP)
        try:
            _publish_pid(pid_file, process.pid)
        except OSError:
            bounded._settle(stack, process, job)
            raise
        return process, job

    bounded._start_process = typ.cast("typ.Any", start)
    try:
        yield
    finally:
        bounded._start_process = original_start


def _run_case(argv: cabc.Sequence[str]) -> int:
    """Run the bounded child and write whether ``TimeoutExpired`` was raised."""
    if len(argv) != 5:  # ruff: ignore[magic-value-comparison] - fixed CLI arity.
        message = "usage: runner REPORT TIMEOUT CWD CHILD_PID PROGRAM"
        raise SystemExit(message)
    report_text, timeout_text, cwd_text, child_pid_text, program = argv
    try:
        with (
            Path(child_pid_text).open("w", encoding="utf-8") as pid_file,
            _record_child_start(pid_file),
        ):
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
        str(run.child_pid_file),
        run.program,
    ]


def _publish_pid(pid_file: typ.TextIO, pid: int) -> None:
    """Write *pid* to the open pid file and flush it."""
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
            _publish_pid(pid_file, runner.pid)
    except OSError:
        if runner is not None:
            _end_groups(runner, run.child_pid_file)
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
        _end_groups(runner, run.child_pid_file)
        write_report(
            run.report,
            SupervisorOutcome(
                outcome="deadline-exceeded",
                runner_outcome=None,
                runner_returncode=runner.returncode,
                elapsed=time.monotonic() - started,
            ),
        )
        return 1
    write_report(
        run.report,
        SupervisorOutcome(
            outcome="completed",
            runner_outcome=read_runner_outcome(run.runner_report),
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
    for pid_file in (run.runner_pid_file, run.child_pid_file):
        pid = _read_pid(pid_file)
        if pid is not None:
            _signal_group(pid, signal.SIGKILL)


def _abandon_supervisor(
    supervisor: subprocess.Popen[bytes], run: SupervisedRun
) -> None:
    """Kill a stuck supervisor and any recorded groups it left behind."""
    _signal_group(supervisor.pid, signal.SIGKILL)
    _cleanup_recorded(run)
    with contextlib.suppress(subprocess.TimeoutExpired):
        supervisor.wait(timeout=CLEANUP_SECONDS)


def run_supervised(
    run: SupervisedRun, *, environment: cabc.Mapping[str, str] | None = None
) -> SupervisorOutcome:
    """Run a bounded-runner case through a separate supervisor process.

    Parameters
    ----------
    run : SupervisedRun
        The case to run and its file locations.
    environment : collections.abc.Mapping[str, str] | None, default=None
        The environment for the supervisor; inherits this process when absent.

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
    run.child_pid_file.unlink(missing_ok=True)
    with subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        _supervisor_argv(run),
        cwd=run.cwd,
        env=environment,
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
        return read_report(run.report)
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
