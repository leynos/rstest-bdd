"""Real-process tests for the gate's bounded subprocess execution.

``test_public_api_bounded_logic`` states the termination rules against a
recorded operating system on every platform. These cases prove the same rules
against real process groups: a tree that ignores ``SIGTERM`` is killed,
an interrupted run ends its tree before re-raising, and a tree that cannot be
confirmed gone is reported rather than waited for. They signal process groups,
so ``conftest`` leaves this module uncollected where the platform has none.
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
import public_api_process_start as process_start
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


def test_an_interrupt_after_start_ends_the_tree(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A KeyboardInterrupt after spawn and before communicate still ends the tree."""
    original = bounded._start_process
    started: list[int] = []

    def interrupt_after_start(
        stack: contextlib.ExitStack,
        start: bounded.ProcessStart,
        *,
        bounds: bounded.ReapBounds,
        on_unwind: cabc.Callable[[subprocess.Popen[str], typ.Any], None] | None = None,
    ) -> tuple[subprocess.Popen[str], typ.Any]:
        """Start the child, then interrupt before the caller's wait begins."""
        process, _job = original(stack, start, bounds=bounds, on_unwind=on_unwind)
        started.append(process.pid)
        raise KeyboardInterrupt

    monkeypatch.setattr(bounded, "_start_process", interrupt_after_start)
    try:
        with pytest.raises(KeyboardInterrupt):
            _run_sleeper("import time; time.sleep(120)\n", tmp_path, timeout=60.0)
        assert started, "the child must have started before the interrupt"
        assert wait_until_gone(started[0]), "the started child group must be gone"
    finally:
        for pid in started:
            with contextlib.suppress(ProcessLookupError):
                os.killpg(pid, signal.SIGKILL)


def test_an_interrupt_while_registering_the_guard_ends_the_tree(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An interrupt between ownership and guard registration still ends the tree."""
    pid_file = tmp_path / "pid"
    program = (
        "import os, time\n"
        "from pathlib import Path\n"
        f"pid_path = Path({str(pid_file)!r})\n"
        "temporary = pid_path.with_name(pid_path.name + '.tmp')\n"
        "temporary.write_text(str(os.getpid()), encoding='utf-8')\n"
        "temporary.replace(pid_path)\n"
        "time.sleep(120)\n"
    )

    def interrupt(_unwind: object) -> typ.NoReturn:
        """Interrupt while the unwind guard is being registered."""
        deadline = time.monotonic() + PROMPT_SECONDS
        while not pid_file.exists() and time.monotonic() < deadline:
            time.sleep(0.01)
        raise KeyboardInterrupt

    monkeypatch.setattr(process_start, "_terminate_on_unwind", interrupt)
    try:
        with pytest.raises(KeyboardInterrupt):
            _run_sleeper(program, tmp_path, timeout=60.0)
        group = int(pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(group), "the child must end when guard registration fails"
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
