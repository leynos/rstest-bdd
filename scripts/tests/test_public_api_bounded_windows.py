"""Unit tests for the Windows branches of the bounded runner, on every platform.

``test_public_api_bounded`` proves the POSIX group rules against real process
groups. These cases replace the operating system with Windows and substitute a
job stand-in and reader threads, so the platform dispatch, the job deadline,
the pipe-reader wait, and the abandonment boundary are covered on the Linux
coverage lane as well as on Windows.
"""

import contextlib
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - types the process stand-in only.
import sys
import typing as typ
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded as bounded
import public_api_process_start
from public_api_timeout import ReapBounds
from public_api_windows_support import FakeClock
from test_prepared_fixture_tree_logic import GROUP, Leader, Owned, as_process

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    import public_api_windows as windows

_WORK_DIR = Path("work")


@pytest.fixture(autouse=True)
def windows_platform(monkeypatch: pytest.MonkeyPatch) -> None:
    """Pin the recorded OS to Windows and shorten the grace period."""
    monkeypatch.setattr(os, "name", "nt")
    monkeypatch.setattr(bounded, "REAP_SECONDS", 0.05)
    monkeypatch.setattr(bounded, "POLL_SECONDS", 0.01)


class _FakeJob:
    """A Windows job stand-in recording its deadline, failure, and close."""

    def __init__(
        self,
        failure: str | None = None,
        events: list[str] | None = None,
    ) -> None:
        """Record the configured failure and optional event log."""
        self.failure = failure
        self.events = events
        self.closed = False
        self.deadline: float | None = None

    def terminate(self, deadline: float) -> str | None:
        """Record the deadline and report the configured failure."""
        self.deadline = deadline
        if self.events is not None:
            self.events.append("job-terminate")
        return self.failure

    def close(self) -> None:
        """Record that the job handle was closed."""
        self.closed = True
        if self.events is not None:
            self.events.append("job-close")


class _ReaderThread:
    """A pipe-reader thread stand-in recording its join timeout."""

    def __init__(self, *, alive: bool) -> None:
        """Record whether the thread remains alive after joining."""
        self.alive = alive
        self.joins = 0
        self.liveness_checks = 0
        self.timeouts: list[float] = []

    def join(self, timeout: float) -> None:
        """Record the bounded join timeout and count the join."""
        self.timeouts.append(timeout)
        self.joins += 1

    def is_alive(self) -> bool:
        """Record the liveness check and report the configured liveness."""
        self.liveness_checks += 1
        return self.alive


class _WindowsProcess:
    """A Popen stand-in with an optional event log and reader threads."""

    def __init__(
        self,
        *,
        pid: int = 4242,
        returncode: int | None = None,
        events: list[str] | None = None,
    ) -> None:
        """Record the pid, return state, and optional event log."""
        self.pid = pid
        self.returncode = returncode
        self.events = events
        self.wait_error: Exception | None = None
        self.stdout_thread: object | None = None
        self.stderr_thread: object | None = None
        self.waited: list[float] = []

    def wait(self, timeout: float) -> int:
        """Record the bounded wait and finish or raise the configured failure."""
        self.waited.append(timeout)
        if self.wait_error is not None:
            raise self.wait_error
        self.returncode = 0
        return 0

    def __enter__(self) -> _WindowsProcess:
        """Enter the process's context manager."""
        return self

    def __exit__(self, *_exc: object) -> bool:
        """Record the stack exit and do not suppress the exception."""
        if self.events is not None:
            self.events.append("process-exit")
        return False


def _as_popen(process: _WindowsProcess) -> subprocess.Popen[str]:
    """Return *process* typed as the Popen the runner expects."""
    return typ.cast("subprocess.Popen[str]", process)


def _as_job(job: _FakeJob) -> windows.WindowsJob:
    """Return *job* typed as the Windows job the runner expects."""
    return typ.cast("windows.WindowsJob", job)


def test_a_windows_tree_without_a_job_is_reported() -> None:
    """A Windows process not owned by a job cannot be confirmed gone."""
    process = _WindowsProcess(pid=GROUP)
    with pytest.raises(bounded.TreeSurvivedError, match="not owned by a Windows job"):
        bounded.terminate_tree(_as_popen(process))
    assert not process.waited, "an unowned process must not be waited for"


def test_a_failed_windows_job_reports_its_failure() -> None:
    """The job's failure message becomes the surviving-tree error."""
    job = _FakeJob(failure="the job still has a member")
    process = _WindowsProcess()
    with pytest.raises(bounded.TreeSurvivedError, match="still has a member"):
        bounded.terminate_tree(_as_popen(process), _as_job(job))
    assert job.deadline is not None, "termination must be given a deadline"
    assert not process.waited, "a failed job must not be waited on"


def test_a_windows_reap_timeout_is_reported() -> None:
    """A direct child still unreaped at the deadline is reported."""
    job = _FakeJob()
    process = _WindowsProcess()
    process.wait_error = subprocess.TimeoutExpired(["cargo"], 1.0)
    with pytest.raises(bounded.TreeSurvivedError, match="did not exit"):
        bounded.terminate_tree(_as_popen(process), _as_job(job))
    assert process.waited, "the child must be reaped within the remaining grace"
    assert 0.0 <= process.waited[0] <= bounded.REAP_SECONDS, (
        "the reap must stay within the grace period"
    )


def test_a_windows_tree_uses_the_injected_clock() -> None:
    """The job deadline and remaining waits come from the injected clock."""
    clock = FakeClock()
    job = _FakeJob()
    stdout = _ReaderThread(alive=False)
    stderr = _ReaderThread(alive=False)
    process = _WindowsProcess()
    process.stdout_thread = stdout
    process.stderr_thread = stderr
    timing = ReapBounds(
        1.0,
        0.01,
        monotonic=clock.monotonic,
        sleep=clock.sleep,
    )
    bounded.terminate_tree(_as_popen(process), _as_job(job), timing=timing)
    assert job.deadline == pytest.approx(1.0), (
        "the job deadline must use the injected clock"
    )
    assert process.waited == [pytest.approx(1.0)], (
        "the remaining reap wait must be measured on the injected clock"
    )
    assert stdout.timeouts == [pytest.approx(1.0)], (
        "the reader join must share the injected deadline"
    )


def test_a_windows_tree_finishes_when_the_child_and_readers_exit() -> None:
    """A confirmed job waits for its child and both captured pipe readers."""
    job = _FakeJob()
    stdout = _ReaderThread(alive=False)
    stderr = _ReaderThread(alive=False)
    process = _WindowsProcess()
    process.stdout_thread = stdout
    process.stderr_thread = stderr
    bounded.terminate_tree(_as_popen(process), _as_job(job))
    assert process.returncode == 0, "the child must be reaped"
    assert len(stdout.timeouts) == 1, "the stdout reader must be joined once"
    assert len(stderr.timeouts) == 1, "the stderr reader must be joined once"
    assert stderr.timeouts[0] <= bounded.REAP_SECONDS, (
        "the reader wait must share the grace deadline"
    )


def test_a_windows_reader_that_outlives_the_tree_is_reported() -> None:
    """A pipe reader that does not finish within the grace period is reported."""
    job = _FakeJob()
    stderr = _ReaderThread(alive=True)
    process = _WindowsProcess(returncode=0)
    process.stderr_thread = stderr
    with pytest.raises(bounded.TreeSurvivedError, match="stderr_thread"):
        bounded.terminate_tree(_as_popen(process), _as_job(job))
    assert len(stderr.timeouts) == 1, "the live reader must still be joined"
    assert not process.waited, "an already-reaped child must not be waited for"


def test_abandoning_pipes_on_windows_leaves_them_open() -> None:
    """Closing a captured pipe on Windows could block on its reader thread."""
    leader = Leader()
    bounded._abandon_pipes(as_process(leader))
    assert not leader.stdout.closed, "stdout must be left to interpreter exit"
    assert not leader.stderr.closed, "stderr must be left to interpreter exit"


def test_a_settled_windows_tree_stays_owned_by_its_stack() -> None:
    """A tree confirmed gone is left to the stack for normal cleanup."""
    job = _FakeJob()
    leader = Leader()
    owned = Owned()
    with contextlib.ExitStack() as stack:
        stack.enter_context(owned)
        bounded._settle(stack, as_process(leader), _as_job(job))
    assert owned.exited, "a settled process is still closed by its stack"
    assert not job.closed, "the stack still owns the job handle"
    assert not leader.stdout.closed, "its pipes are the stack's to close"


def test_an_unconfirmed_windows_job_is_abandoned_and_closed() -> None:
    """A surviving job is taken out of the stack, its pipes left open, job closed."""
    job = _FakeJob(failure="the job survived")
    leader = Leader()
    owned = Owned()
    with contextlib.ExitStack() as stack:
        stack.enter_context(owned)
        with pytest.raises(bounded.TreeSurvivedError):
            bounded._settle(stack, as_process(leader), _as_job(job))
    assert not owned.exited, "an abandoned process must not be waited for"
    assert job.closed, "an abandoned job handle must be closed as a backstop"
    assert not leader.stdout.closed, "Windows pipes must stay open when abandoned"
    assert not leader.stderr.closed, "Windows pipes must stay open when abandoned"


def test_start_process_on_windows_closes_the_job_before_the_child(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Windows bounds are built and job close runs before Popen cleanup."""
    events: list[str] = []
    process = _WindowsProcess(pid=77, events=events)
    job = _FakeJob(events=events)
    captured: dict[str, object] = {}

    def fake_start(
        argv: cabc.Sequence[str],
        *,
        cwd: Path,
        env: cabc.Mapping[str, str],
        bounds: ReapBounds,
    ) -> tuple[subprocess.Popen[str], windows.WindowsJob]:
        """Record the start request and return the stand-ins."""
        captured.update(argv=argv, cwd=cwd, env=env, bounds=bounds)
        return _as_popen(process), _as_job(job)

    monkeypatch.setattr(
        public_api_process_start.public_api_windows, "start_process", fake_start
    )
    with contextlib.ExitStack() as stack:
        started, returned_job = bounded._start_process(
            stack,
            bounded.ProcessStart(
                argv=["cargo", "--version"],
                cwd=_WORK_DIR,
                env={"A": "B"},
            ),
            bounds=ReapBounds(0.05, 0.01),
        )
        assert started is process, "the started process must be returned"
        assert returned_job is job, "the owning job must be returned"
        assert not events, "cleanup must wait for the stack to unwind"
        with pytest.raises(RuntimeError, match="unwind"):
            raise RuntimeError("unwind")
    assert events == ["job-close", "process-exit"], (
        "the job must close before Popen cleanup runs"
    )
    assert captured["argv"] == ["cargo", "--version"], "the argv must be forwarded"
    assert captured["cwd"] == _WORK_DIR, "the working directory must be forwarded"
    assert captured["env"] == {"A": "B"}, "the environment must be forwarded"
    assert captured["bounds"] == ReapBounds(0.05, 0.01), (
        "the configured bounds must reach the Windows starter"
    )
