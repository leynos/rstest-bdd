"""Supervised real-process tests for the gate's bounded subprocess execution.

The supervisor process enforces an outer deadline and reaps the runner and its
separately grouped bounded child. These cases prove a timed-out tree ends, a
stalled runner is killed, a runner stalled before publishing its child's PID
loses the child group, a runner whose PID publication fails is cleaned up, a
failed child PID publication still leaves the child group reclaimable, and a
child stalled before it can publish its PID is reclaimed too. They signal
process groups, so ``conftest`` leaves this module uncollected where the
platform has none.
"""

import contextlib
import dataclasses
import os
import signal
import sys
import time
import typing as typ
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded_supervisor as supervisor
from public_api_bounded_supervisor import SupervisedRun, run_supervised
from public_api_cargo_stand_in import kill_leftover, kill_process, wait_until_gone
from test_prepared_fixture_tree import group_is_empty

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess

#: The longest a case may take when no wait is unbounded.
PROMPT_SECONDS = 20.0


def _tree_program(pid_file: Path, sleeper_file: Path | None = None) -> str:
    """Return a program that records its pid and holds a descendant open."""
    sleeper = (
        f"open({str(sleeper_file)!r}, 'w').write(str(child.pid))\n"
        if sleeper_file is not None
        else ""
    )
    return (
        "import os, subprocess, sys, time\n"
        "child = subprocess.Popen("
        "[sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        f"{sleeper}"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "time.sleep(120)\n"
    )


def _stalled_sitecustomize(
    observed_child: Path, sleeper_file: Path, stopped_marker: Path
) -> str:
    """Return startup code that stalls a child before its program writes a PID."""
    return (
        "import os, pathlib, signal, subprocess, sys\n"
        "if (sys.argv and sys.argv[0] == '-c' "
        "and not os.environ.get('PUBLIC_API_CHILD_STALLED')):\n"
        "    os.environ['PUBLIC_API_CHILD_STALLED'] = '1'\n"
        f"    pathlib.Path({str(observed_child)!r}).write_text("
        "str(os.getpid()), encoding='utf-8')\n"
        "    child = subprocess.Popen("
        "[sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        f"    pathlib.Path({str(sleeper_file)!r}).write_text("
        "str(child.pid), encoding='utf-8')\n"
        f"    pathlib.Path({str(stopped_marker)!r}).write_text("
        "'stopped', encoding='utf-8')\n"
        "    os.kill(os.getpid(), signal.SIGSTOP)\n"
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


def _reap_survivors(survivors: cabc.Sequence[subprocess.Popen[typ.Any]]) -> None:
    """Kill and reap any process a failed termination left behind."""
    for survivor in survivors:
        with contextlib.suppress(ProcessLookupError):
            os.killpg(survivor.pid, signal.SIGKILL)
        survivor.wait()


def _run_to_deadline(
    run: SupervisedRun,
    *,
    failure: str,
    environment: dict[str, str] | None = None,
) -> None:
    """Assert the supervisor enforces *run*'s deadline within the test bound."""
    started_at = time.monotonic()
    outcome = run_supervised(run, environment=environment)
    elapsed = time.monotonic() - started_at
    assert outcome.outcome == "deadline-exceeded", failure
    assert elapsed < 10.0, f"the supervisor waited {elapsed:.1f} s"


def _assert_tree_reclaimed(
    run: SupervisedRun,
    child_group_file: Path,
    sleeper_file: Path,
    *,
    child_group_failure: str,
) -> int:
    """Assert the runner, child group, and sleeper are gone; return the group."""
    runner_pid = int(run.runner_pid_file.read_text(encoding="utf-8"))
    assert wait_until_gone(runner_pid), "the runner must be gone"
    child_group = int(child_group_file.read_text(encoding="utf-8"))
    assert group_is_empty(child_group), child_group_failure
    sleeper_pid = int(sleeper_file.read_text(encoding="utf-8"))
    assert wait_until_gone(sleeper_pid), "the sleeper must be gone"
    return child_group


def _cleanup_tree(run: SupervisedRun, sleeper_file: Path, *extra_files: Path) -> None:
    """Kill records left behind when a stalled-tree assertion fails."""
    kill_leftover(run.runner_pid_file, run.child_pid_file, *extra_files)
    kill_process(sleeper_file)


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
        kill_leftover(run.runner_pid_file, run.child_pid_file, pid_file)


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
        kill_leftover(run.runner_pid_file, run.child_pid_file, pid_file)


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
    monkeypatch.setattr(supervisor, "_publish_pid", fail_publish)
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
        kill_leftover(run.runner_pid_file, run.child_pid_file, pid_file)


@dataclasses.dataclass(frozen=True, slots=True)
class _RunnerStallFixture:
    """Files and environment for a runner stalled before child PID publication."""

    run: SupervisedRun
    observer_file: Path
    sleeper_file: Path
    stalled_marker: Path
    environment: dict[str, str]


def _runner_stall_fixture(tmp_path: Path) -> _RunnerStallFixture:
    """Create a run whose runner stops after spawning before publishing its child."""
    observer_file = tmp_path / "observed-child.pid"
    sleeper_file = tmp_path / "sleeper.pid"
    stalled_marker = tmp_path / "runner-stalled"
    run = SupervisedRun(
        program=_tree_program(observer_file, sleeper_file),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=observer_file,
        runner_timeout=120.0,
        deadline=3.0,
    )
    environment = {
        **os.environ,
        supervisor.RUNNER_STALL_ENV: str(stalled_marker),
    }
    return _RunnerStallFixture(
        run=run,
        observer_file=observer_file,
        sleeper_file=sleeper_file,
        stalled_marker=stalled_marker,
        environment=environment,
    )


def test_a_runner_stalled_before_child_pid_publication_is_reclaimed(
    tmp_path: Path,
) -> None:
    """A runner stopped before publishing its child PID still loses its tree."""
    fixture = _runner_stall_fixture(tmp_path)
    try:
        _run_to_deadline(
            fixture.run,
            failure="the supervisor must enforce its deadline on the stalled runner",
            environment=fixture.environment,
        )
        child_group = _assert_tree_reclaimed(
            fixture.run,
            fixture.observer_file,
            fixture.sleeper_file,
            child_group_failure="the child group and its descendant must be gone",
        )
        assert fixture.stalled_marker.read_text(encoding="utf-8") == str(child_group), (
            "the runner must stop after spawning the child"
        )
        assert not fixture.run.child_pid_file.read_text(encoding="utf-8"), (
            "the runner must not publish the child PID before stalling"
        )
    finally:
        _cleanup_tree(fixture.run, fixture.sleeper_file, fixture.observer_file)


def test_a_failed_child_pid_publication_still_cleans_up_the_tree(
    tmp_path: Path,
) -> None:
    """The supervisor reclaims the child group when its program cannot publish."""
    pid_file = tmp_path / "pid"
    pid_file.mkdir()
    sleeper_file = tmp_path / "sleeper.pid"
    run = SupervisedRun(
        program=_tree_program(pid_file, sleeper_file),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=pid_file,
        runner_timeout=120.0,
        deadline=3.0,
    )
    started_at = time.monotonic()
    try:
        outcome = run_supervised(run)
        elapsed = time.monotonic() - started_at
        assert outcome.outcome == "deadline-exceeded", (
            "the supervisor must enforce its deadline on the unpublished child"
        )
        assert elapsed < 10.0, f"the supervisor waited {elapsed:.1f} s"
        runner_pid = int(run.runner_pid_file.read_text(encoding="utf-8"))
        assert wait_until_gone(runner_pid), "the runner must be gone"
        child_group = int(run.child_pid_file.read_text(encoding="utf-8"))
        assert group_is_empty(child_group), "the child group must be gone"
        sleeper_pid = int(sleeper_file.read_text(encoding="utf-8"))
        assert wait_until_gone(sleeper_pid), "the sleeper must be gone"
        assert pid_file.is_dir(), "the child PID publication target was a directory"
    finally:
        _cleanup_tree(run, sleeper_file)


@dataclasses.dataclass(frozen=True, slots=True)
class _StalledChildFixture:
    """Files and environment for a bounded child that stalls at startup."""

    run: SupervisedRun
    observed_child: Path
    sleeper_file: Path
    stopped_marker: Path
    publication_file: Path
    environment: dict[str, str]


def _stalled_child_fixture(tmp_path: Path) -> _StalledChildFixture:
    """Create a run whose child stops before it writes its own PID."""
    observed_child = tmp_path / "observed-child.pid"
    sleeper_file = tmp_path / "sleeper.pid"
    stopped_marker = tmp_path / "stopped"
    publication_file = tmp_path / "published.pid"
    site_dir = tmp_path / "site"
    site_dir.mkdir()
    (site_dir / "sitecustomize.py").write_text(
        _stalled_sitecustomize(observed_child, sleeper_file, stopped_marker),
        encoding="utf-8",
    )
    run = SupervisedRun(
        program="import time; time.sleep(120)\n",
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=publication_file,
        runner_timeout=120.0,
        deadline=3.0,
    )
    return _StalledChildFixture(
        run=run,
        observed_child=observed_child,
        sleeper_file=sleeper_file,
        stopped_marker=stopped_marker,
        publication_file=publication_file,
        environment={**os.environ, "PYTHONPATH": str(site_dir)},
    )


def test_a_child_stalled_before_pid_publication_is_reclaimed(
    tmp_path: Path,
) -> None:
    """A child stopped before publishing its PID still has its tree reclaimed."""
    fixture = _stalled_child_fixture(tmp_path)
    try:
        _run_to_deadline(
            fixture.run,
            failure="the supervisor must enforce its deadline on the stalled child",
            environment=fixture.environment,
        )
        child_group = _assert_tree_reclaimed(
            fixture.run,
            fixture.run.child_pid_file,
            fixture.sleeper_file,
            child_group_failure="the stalled child's group must be gone",
        )
        observed_pid = int(fixture.observed_child.read_text(encoding="utf-8"))
        assert child_group == observed_pid, (
            "the runner's recorded group must identify the stalled child"
        )
        assert fixture.stopped_marker.read_text(encoding="utf-8") == "stopped", (
            "the child must have stalled before publishing its PID"
        )
        assert not fixture.publication_file.exists(), (
            "the stalled child must not have reached its own PID publication"
        )
    finally:
        _cleanup_tree(
            fixture.run,
            fixture.sleeper_file,
            fixture.observed_child,
            fixture.publication_file,
        )
