"""Real-process tests for the gate's bounded subprocess execution.

``test_public_api_bounded_logic`` states the termination rules against a
recorded operating system on every platform. These cases prove the same rules
against real process groups: a timed-out run ends its child and descendant
even while they hold the captured pipes open, ``SIGKILL`` follows a child that
ignores ``SIGTERM``, an interrupted run ends its tree before re-raising, and a
tree that cannot be confirmed gone is reported rather than waited for. They
signal process groups, so ``conftest`` leaves this module uncollected where the
platform has none.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - spawns fixed interpreter argv; no shell.
import sys
import time
import typing as typ
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded as bounded
import public_api_bounded_supervisor as supervisor
from public_api_bounded_supervisor import SupervisedRun, run_supervised
from public_api_cargo_stand_in import kill_leftover, wait_until_gone
from test_prepared_fixture_abandon import Interrupter
from test_prepared_fixture_tree import (
    POLITE_CHILD,
    STUBBORN_TREE,
    group_is_empty,
    spawned,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

#: The longest a case may take when no wait is unbounded.
PROMPT_SECONDS = 20.0


def _interrupt(signum: int, frame: object) -> typ.NoReturn:
    """Turn the waiter's signal into the interrupt under test."""
    del signum, frame
    raise KeyboardInterrupt


@pytest.fixture
def interrupt_once_ready() -> cabc.Iterator[cabc.Callable[..., None]]:
    """Provide ``arm(pid_file, *, after_exit)`` for a run about to start.

    The interrupt arrives as a signal, the way a real one does; see
    [`Interrupter`] for what it waits to observe first.

    Yields
    ------
    collections.abc.Callable[..., None]
        The function that starts the waiter; call it before the run starts.
    """
    interrupter = Interrupter()
    previous_handler = signal.signal(signal.SIGALRM, _interrupt)
    previous_profile = sys.getprofile()
    sys.setprofile(interrupter.note_the_wait)
    try:
        yield interrupter.arm
    finally:
        sys.setprofile(previous_profile)
        interrupter.join()
        signal.signal(signal.SIGALRM, previous_handler)


def _run_sleeper(program: str, tmp_path: Path, *, timeout: float) -> None:
    """Run *program* under the gate's bounded runner and report its failure."""
    bounded.run_bounded(
        [sys.executable, "-c", program],
        cwd=tmp_path,
        env=os.environ.copy(),
        timeout=timeout,
    )


def _run_script(tmp_path: Path, script: str) -> subprocess.CompletedProcess[str]:
    """Run *script* under the gate's bounded runner and return its result."""
    return bounded.run_bounded(
        [sys.executable, "-c", script],
        cwd=tmp_path,
        env=os.environ.copy(),
        timeout=30.0,
    )


def _reap_survivors(survivors: cabc.Sequence[subprocess.Popen[typ.Any]]) -> None:
    """Kill and reap any process a failed termination left behind."""
    for survivor in survivors:
        with contextlib.suppress(ProcessLookupError):
            os.killpg(survivor.pid, signal.SIGKILL)
        survivor.wait()


@pytest.fixture(autouse=True)
def short_bounds(monkeypatch: pytest.MonkeyPatch) -> None:
    """Shorten the grace period so escalation costs a moment, not ten seconds."""
    monkeypatch.setattr(bounded, "REAP_SECONDS", 0.5)
    monkeypatch.setattr(bounded, "POLL_SECONDS", 0.01)


def test_a_tree_that_ignores_sigterm_is_killed_as_a_group() -> None:
    """Parent and descendant both outlast SIGTERM and both get SIGKILL."""
    with spawned(STUBBORN_TREE) as process:
        bounded.terminate_tree(process)
        killed = process.returncode == -signal.SIGKILL
        assert killed, f"the parent should need SIGKILL, got {process.returncode}"
        assert group_is_empty(process.pid), "the descendant must be gone as well"


def test_a_polite_child_is_not_escalated() -> None:
    """A child that exits on SIGTERM is never sent SIGKILL."""
    with spawned(POLITE_CHILD) as process:
        bounded.terminate_tree(process)
        polite = process.returncode == -signal.SIGTERM
        assert polite, f"expected SIGTERM, got status {process.returncode}"


def test_a_finished_process_is_left_alone() -> None:
    """An already-reaped process whose group is empty is a no-op."""
    with subprocess.Popen(
        [sys.executable, "-c", "pass"], start_new_session=True, text=True
    ) as process:
        process.wait()
        bounded.terminate_tree(process)
        assert process.returncode == 0, "a finished process keeps its status"


def test_a_reaped_leaders_surviving_group_is_reported() -> None:
    """A descendant left alive by a reaped leader is reported, not signalled.

    The leader's id is no longer tied to the group once it is reaped, so a
    signal sent through it could reach a stranger; the survivor is therefore
    reported rather than killed.
    """
    program = (
        "import subprocess, sys\n"
        "child = subprocess.Popen("
        "[sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        "print(child.pid, flush=True)\n"
    )
    with subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        [sys.executable, "-c", program],
        stdout=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as process:
        try:
            assert process.stdout is not None, "the leader must have a stdout pipe"
            assert process.stdout.readline().strip(), "the descendant must exist"
            process.wait()
            with pytest.raises(bounded.TreeSurvivedError, match="already reaped"):
                bounded.terminate_tree(process)
        finally:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(process.pid, signal.SIGKILL)


def _tree_program(pid_file: Path) -> str:
    """Return a program that records its pid and holds a descendant open."""
    return (
        "import os, subprocess, sys, time\n"
        "child = subprocess.Popen("
        "[sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "time.sleep(120)\n"
    )


def _supervised_run(
    tmp_path: Path, *, runner_timeout: float, deadline: float
) -> tuple[SupervisedRun, Path]:
    """Return a supervised run and the file its tree records its pid in."""
    pid_file = tmp_path / "pid"
    run = SupervisedRun(
        program=_tree_program(pid_file),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=pid_file,
        runner_timeout=runner_timeout,
        deadline=deadline,
    )
    return run, pid_file


def test_a_timed_out_run_ends_a_tree_holding_the_pipes_open(
    tmp_path: Path,
) -> None:
    """A tree holding the captured pipes ends before the supervised deadline."""
    run, pid_file = _supervised_run(
        tmp_path, runner_timeout=1.0, deadline=PROMPT_SECONDS
    )
    try:
        outcome = run_supervised(run)
        assert outcome.outcome == "completed", (
            f"the runner must finish in time, got {outcome.outcome!r}"
        )
        assert outcome.runner_outcome == "timeout-expired", (
            "run_bounded must raise TimeoutExpired for the stalled tree, got "
            f"{outcome.runner_outcome!r} (exit {outcome.runner_returncode})"
        )
        group = int(pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(group), "the child and descendant must be gone"
    finally:
        kill_leftover(run.runner_pid_file, pid_file)


def test_a_stalled_runner_is_failed_by_the_supervisor(tmp_path: Path) -> None:
    """A runner stuck past its deadline is ended with its descendants."""
    run, pid_file = _supervised_run(tmp_path, runner_timeout=120.0, deadline=3.0)
    started = time.monotonic()
    try:
        outcome = run_supervised(run)
        elapsed = time.monotonic() - started
        assert outcome.outcome == "deadline-exceeded", (
            "the supervisor must enforce its deadline on a stalled runner"
        )
        assert elapsed < 10.0, f"the supervisor waited {elapsed:.1f} s"
        runner_pid = int(run.runner_pid_file.read_text(encoding="utf-8"))
        assert wait_until_gone(runner_pid), "the stalled runner must be gone"
        group = int(pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(group), "the stalled runner's descendant must be gone"
    finally:
        kill_leftover(run.runner_pid_file, pid_file)


def test_a_pid_publication_failure_after_spawning_cleans_up(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A failure writing the runner's pid still ends and reaps its tree."""
    run, pid_file = _supervised_run(
        tmp_path, runner_timeout=120.0, deadline=PROMPT_SECONDS
    )
    started: list[subprocess.Popen[bytes]] = []
    start = typ.cast(
        "cabc.Callable[..., subprocess.Popen[bytes]]", supervisor.subprocess.Popen
    )

    def start_runner(*args: object, **kwargs: object) -> subprocess.Popen[bytes]:
        """Start the real runner and keep it for the cleanup checks."""
        # The supervisor helper itself owns the runner; this wrapper only records it.
        runner = start(*args, **kwargs)  # pylint: disable=consider-using-with
        started.append(runner)
        return runner

    def fail_publish(_pid_file: object, _pid: int) -> None:
        """Wait until the child is recorded, then fail the publication."""
        deadline = time.monotonic() + PROMPT_SECONDS
        while not pid_file.exists() and time.monotonic() < deadline:
            time.sleep(0.01)
        message = "forced pid publication failure"
        raise OSError(message)

    monkeypatch.setattr(supervisor.subprocess, "Popen", start_runner)
    monkeypatch.setattr(supervisor, "_publish_runner_pid", fail_publish)
    monkeypatch.setattr(supervisor, "CLEANUP_SECONDS", 2.0)
    started_at = time.monotonic()
    try:
        with pytest.raises(OSError, match="forced pid publication failure"):
            supervisor._start_runner(run)
        elapsed = time.monotonic() - started_at
        assert elapsed < 10.0, f"startup cleanup waited {elapsed:.1f} s"
        (runner,) = started
        assert runner.poll() is not None, "the runner must be reaped"
        assert wait_until_gone(runner.pid), "the runner's group must be gone"
        group = int(pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(group), "the descendant's group must be gone"
    finally:
        _reap_survivors(started)
        kill_leftover(run.runner_pid_file, pid_file)


def test_an_interrupted_run_ends_the_tree_before_reraising(
    tmp_path: Path, interrupt_once_ready: cabc.Callable[..., None]
) -> None:
    """A KeyboardInterrupt is re-raised only once the whole tree has gone."""
    pid_file = tmp_path / "pid"
    program = (
        "import os, time\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "time.sleep(120)\n"
    )
    interrupt_once_ready(pid_file, after_exit=False)
    try:
        with pytest.raises(KeyboardInterrupt):
            _run_sleeper(program, tmp_path, timeout=60.0)
        group = int(pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(group), "the interrupted tree must be gone"
    finally:
        kill_leftover(pid_file)


def test_an_interrupt_after_the_leader_exited_reports_the_survivor(
    tmp_path: Path, interrupt_once_ready: cabc.Callable[..., None]
) -> None:
    """A descendant of a reaped leader is reported instead of silently dropped."""
    pid_file = tmp_path / "pid"
    program = (
        "import os, subprocess, sys\n"
        "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
    )
    interrupt_once_ready(pid_file, after_exit=True)
    started = time.monotonic()
    try:
        with pytest.raises(bounded.TreeSurvivedError, match="already reaped"):
            _run_sleeper(program, tmp_path, timeout=60.0)
        elapsed = time.monotonic() - started
        assert elapsed < PROMPT_SECONDS, f"the run waited {elapsed:.1f} s"
    finally:
        kill_leftover(pid_file)


def test_a_group_that_cannot_be_confirmed_gone_is_reported(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An unconfirmed cleanup replaces the timeout with its own error."""
    pid_file = tmp_path / "pid"
    monkeypatch.setattr(bounded, "_group_exited", lambda _group, _timing: False)
    program = (
        "import os, time\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "time.sleep(120)\n"
    )
    try:
        with pytest.raises(bounded.TreeSurvivedError):
            _run_sleeper(program, tmp_path, timeout=0.5)
        gone = wait_until_gone(int(pid_file.read_text(encoding="utf-8")))
        assert gone, "the child must still have been killed"
    finally:
        kill_leftover(pid_file)


def test_a_surviving_tree_is_abandoned_with_its_pipes_closed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A tree that cannot be confirmed gone is not waited for or left attached."""
    survivors: list[subprocess.Popen[str]] = []

    def terminate_tree(
        process: subprocess.Popen[str],
        _job: object = None,
        *,
        timing: object = None,
    ) -> None:
        """Fail the cleanup without touching the process."""
        del timing
        survivors.append(process)
        message = f"process group {process.pid} still has a member"
        raise bounded.TreeSurvivedError(message)

    monkeypatch.setattr(bounded, "terminate_tree", terminate_tree)
    program = "import time\ntime.sleep(120)\n"
    started = time.monotonic()
    try:
        with pytest.raises(bounded.TreeSurvivedError):
            _run_sleeper(program, tmp_path, timeout=0.5)
        elapsed = time.monotonic() - started
        assert elapsed < PROMPT_SECONDS, f"the run waited {elapsed:.1f} s"
        (leader,) = survivors
        assert leader.poll() is None, "the leader must not have been waited for"
        released = (
            leader.stdout is not None
            and leader.stdout.closed
            and leader.stderr is not None
            and leader.stderr.closed
        )
        assert released, "an abandoned process's pipes must be closed"
    finally:
        _reap_survivors(survivors)


def test_a_successful_run_returns_its_captured_output(tmp_path: Path) -> None:
    """A zero-status run returns both captured streams."""
    result = _run_script(
        tmp_path,
        "import sys; print('out'); print('err', file=sys.stderr)",
    )
    assert result.returncode == 0, "the child's success status must be returned"
    assert result.stdout == "out\n", "standard output must be captured"
    assert result.stderr == "err\n", "standard error must be captured"


def test_a_finished_run_returns_its_completed_process(tmp_path: Path) -> None:
    """A non-zero status is returned with both captured streams, not raised."""
    result = _run_script(
        tmp_path,
        "import sys; print('out'); print('err', file=sys.stderr); sys.exit(3)",
    )
    assert result.returncode == 3, "the child's status must be returned"
    assert result.stdout == "out\n", "standard output must be captured"
    assert result.stderr == "err\n", "standard error must be captured"
