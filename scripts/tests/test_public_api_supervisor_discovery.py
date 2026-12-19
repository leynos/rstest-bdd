"""Regressions for supervisor cleanup when process discovery is impaired.

The child publishes its process group from its ``preexec`` hook, so a
stalled runner cannot hide the group. These cases simulate unavailable and
stalled discovery in the supervisor and, for the both-process case, in the
outer wrapper as well, and prove that the child and its descendant are still
reclaimed within a bounded time.
"""

import dataclasses
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - spawns fixed test argv; no shell.
import sys
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded_supervisor as supervisor
import public_api_process_groups as process_groups
from public_api_bounded_supervisor import SupervisedRun, run_supervised
from public_api_cargo_stand_in import kill_leftover, kill_process, wait_until_gone
from test_prepared_fixture_tree import group_is_empty


@dataclasses.dataclass(frozen=True, slots=True)
class _DiscoveryFixture:
    """Files and environment for a stalled runner with impaired discovery."""

    run: SupervisedRun
    observer_file: Path
    sleeper_file: Path
    stalled_marker: Path
    environment: dict[str, str]


def _discovery_sitecustomize(mode: str) -> str:
    """Return startup code that breaks supervisor process discovery."""
    tests_dir = str(Path(__file__).resolve().parent)
    return (
        "import sys, time\n"
        "from unittest import mock\n"
        "if len(sys.argv) > 1 and sys.argv[1] == 'supervise':\n"
        f"    sys.path.insert(0, {tests_dir!r})\n"
        "    import public_api_process_groups as groups\n"
        f"    mode = {mode!r}\n"
        "    def no_record(_path):\n"
        "        return None\n"
        "    mock.patch.object(groups, 'read_pid', no_record).start()\n"
        "    if mode == 'unavailable':\n"
        "        def unavailable(_parent_pid):\n"
        "            raise groups.ProcessDiscoveryError('unavailable')\n"
        "        mock.patch.object(\n"
        "            groups, 'child_process_groups', unavailable\n"
        "        ).start()\n"
        "    elif mode == 'stalled':\n"
        "        def stalled(_parent_pid):\n"
        "            time.sleep(120)\n"
        "        mock.patch.object(groups, 'child_process_groups', stalled).start()\n"
    )


def _observer_program(pid_file: Path, sleeper_file: Path) -> str:
    """Return a program that records its own PID and a descendant's PID."""
    return (
        "import os, subprocess, sys, time\n"
        "child = subprocess.Popen("
        "[sys.executable, '-c', 'import time; time.sleep(120)'])\n"
        f"open({str(sleeper_file)!r}, 'w').write(str(child.pid))\n"
        f"open({str(pid_file)!r}, 'w').write(str(os.getpid()))\n"
        "time.sleep(120)\n"
    )


def _environment(site_dir: Path, stalled_marker: Path) -> dict[str, str]:
    """Return the supervisor environment with discovery and runner seams."""
    return {
        **os.environ,
        "PYTHONPATH": str(site_dir),
        supervisor.RUNNER_STALL_ENV: str(stalled_marker),
    }


@dataclasses.dataclass(frozen=True, slots=True)
class _GraceSettings:
    """Scaled timing values for the outer-grace regression."""

    attempts: int = 10
    ps_timeout: float = 0.2
    cleanup: float = 0.25
    poll: float = 0.01
    slack: float = 0.5
    deadline: float = 0.15


def _apply_grace_settings(
    monkeypatch: pytest.MonkeyPatch, settings: _GraceSettings
) -> None:
    """Apply *settings* to the parent wrapper's grace calculation."""
    monkeypatch.setattr(process_groups, "DISCOVERY_ATTEMPTS", settings.attempts)
    monkeypatch.setattr(process_groups, "PS_TIMEOUT_SECONDS", settings.ps_timeout)
    monkeypatch.setattr(supervisor, "CLEANUP_SECONDS", settings.cleanup)
    monkeypatch.setattr(supervisor, "POLL_SECONDS", settings.poll)
    monkeypatch.setattr(supervisor, "STARTUP_SLACK_SECONDS", settings.slack)


def _slow_discovery_sitecustomize(
    *,
    attempts: int,
    ps_timeout: float,
    cleanup: float,
    poll: float,
) -> str:
    """Return startup code making supervisor discovery slow and empty."""
    tests_dir = str(Path(__file__).resolve().parent)
    return (
        "import sys, time\n"
        "from unittest import mock\n"
        "if len(sys.argv) > 1 and sys.argv[1] == 'supervise':\n"
        f"    sys.path.insert(0, {tests_dir!r})\n"
        "    import public_api_process_groups as groups\n"
        f"    groups.DISCOVERY_ATTEMPTS = {attempts!r}\n"
        f"    groups.PS_TIMEOUT_SECONDS = {ps_timeout!r}\n"
        "    original_end = groups.end_groups\n"
        "    def bounded_end(runner, run, *, cleanup_seconds, poll_seconds):\n"
        "        return original_end(\n"
        f"            runner, run, cleanup_seconds={cleanup!r},\n"
        f"            poll_seconds={poll!r},\n"
        "        )\n"
        "    mock.patch.object(groups, 'end_groups', bounded_end).start()\n"
        "    mock.patch.object(groups, 'read_pid', lambda _path: None).start()\n"
        "    def slow_empty(_parent_pid):\n"
        "        time.sleep(groups.PS_TIMEOUT_SECONDS)\n"
        "        return ()\n"
        "    mock.patch.object(\n"
        "        groups, 'child_process_groups', slow_empty\n"
        "    ).start()\n"
        "    def slow_await(_group, gone_by, poll_seconds):\n"
        "        time.sleep(max(0.0, gone_by - time.monotonic()))\n"
        "    mock.patch.object(groups, 'await_group_gone', slow_await).start()\n"
    )


def _fixture(
    tmp_path: Path, *, sitecustomize: str, deadline: float = 3.0
) -> _DiscoveryFixture:
    """Create a stalled-runner case with the selected discovery failure."""
    observer_file = tmp_path / "observed-child.pid"
    sleeper_file = tmp_path / "sleeper.pid"
    stalled_marker = tmp_path / "runner-stalled"
    site_dir = tmp_path / "site"
    site_dir.mkdir()
    (site_dir / "sitecustomize.py").write_text(sitecustomize, encoding="utf-8")
    run = SupervisedRun(
        program=_observer_program(observer_file, sleeper_file),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=observer_file,
        runner_timeout=120.0,
        deadline=deadline,
    )
    return _DiscoveryFixture(
        run=run,
        observer_file=observer_file,
        sleeper_file=sleeper_file,
        stalled_marker=stalled_marker,
        environment=_environment(site_dir, stalled_marker),
    )


def _assert_cleanup(fixture: _DiscoveryFixture) -> None:
    """Assert that the runner, child group, and sleeper are all gone."""
    runner_pid = int(fixture.run.runner_pid_file.read_text(encoding="utf-8"))
    assert wait_until_gone(runner_pid), "the stalled runner must be gone"
    child_group = int(fixture.observer_file.read_text(encoding="utf-8"))
    assert group_is_empty(child_group), (
        "the child group and its descendant must be gone"
    )
    sleeper_pid = int(fixture.sleeper_file.read_text(encoding="utf-8"))
    assert wait_until_gone(sleeper_pid), "the descendant sleeper must be gone"
    assert fixture.stalled_marker.read_text(encoding="utf-8") == str(child_group), (
        "the runner must stop after spawning the child"
    )
    assert not fixture.run.child_pid_file.read_text(encoding="utf-8"), (
        "the runner must not publish the child PID before stalling"
    )
    early_group = int(fixture.run.child_early_pid_file.read_text(encoding="utf-8"))
    assert early_group == child_group, (
        "the child's preexec hook must publish its process group first"
    )


def _cleanup(fixture: _DiscoveryFixture) -> None:
    """Kill independently observed processes if a case assertion fails."""
    kill_leftover(
        fixture.run.runner_pid_file,
        fixture.run.child_pid_file,
        fixture.observer_file,
    )
    kill_process(fixture.sleeper_file)


def test_a_stalled_runner_with_unavailable_discovery_is_reclaimed(
    tmp_path: Path,
) -> None:
    """An unavailable supervisor discovery leaves the outer wrapper to reclaim."""
    fixture = _fixture(tmp_path, sitecustomize=_discovery_sitecustomize("unavailable"))
    started_at = time.monotonic()
    try:
        outcome = run_supervised(fixture.run, environment=fixture.environment)
        elapsed = time.monotonic() - started_at
        assert outcome.outcome == "deadline-exceeded", (
            "the supervisor must enforce its deadline on the stalled runner"
        )
        assert elapsed < 10.0, f"the supervisor waited {elapsed:.1f} s"
        _assert_cleanup(fixture)
    finally:
        _cleanup(fixture)


def test_a_stalled_runner_with_stalled_discovery_is_reclaimed_after_abandon(
    tmp_path: Path,
) -> None:
    """A supervisor stuck in discovery is abandoned and its tree reclaimed."""
    fixture = _fixture(tmp_path, sitecustomize=_discovery_sitecustomize("stalled"))
    started_at = time.monotonic()
    try:
        with pytest.raises(RuntimeError, match="supervisor outlived its grace period"):
            run_supervised(fixture.run, environment=fixture.environment)
        elapsed = time.monotonic() - started_at
        bound = (
            fixture.run.deadline
            + supervisor.supervisor_grace_seconds()
            + supervisor.CLEANUP_SECONDS
            + 5.0
        )
        assert elapsed < bound, f"the supervisor waited {elapsed:.1f} s"
        _assert_cleanup(fixture)
    finally:
        _cleanup(fixture)


def test_a_stalled_runner_with_both_discovery_failures_is_reclaimed(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Unavailable discovery in both processes still reclaims the recorded tree."""
    fixture = _fixture(tmp_path, sitecustomize=_discovery_sitecustomize("unavailable"))

    def unavailable(_parent_pid: int) -> tuple[int, ...]:
        """Make the outer wrapper's process discovery fail as well."""
        message = "wrapper discovery unavailable"
        raise process_groups.ProcessDiscoveryError(message)

    monkeypatch.setattr(process_groups, "child_process_groups", unavailable)
    started_at = time.monotonic()
    try:
        outcome = run_supervised(fixture.run, environment=fixture.environment)
        elapsed = time.monotonic() - started_at
        assert outcome.outcome == "deadline-exceeded", (
            "the supervisor must enforce its deadline on the stalled runner"
        )
        assert elapsed < 10.0, f"the supervisor waited {elapsed:.1f} s"
        _assert_cleanup(fixture)
    finally:
        _cleanup(fixture)


def test_a_failed_early_child_publication_prevents_the_child_starting(
    tmp_path: Path,
) -> None:
    """A child that cannot publish its group aborts before running any program."""
    pid_file = tmp_path / "pid"
    run = SupervisedRun(
        program=(
            "import os, time\n"
            "from pathlib import Path\n"
            f"Path({str(pid_file)!r}).write_text("
            "str(os.getpid()), encoding='utf-8')\n"
            "time.sleep(120)\n"
        ),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=pid_file,
        runner_timeout=120.0,
        deadline=20.0,
    )
    environment = {
        **os.environ,
        process_groups.EARLY_PUBLICATION_FAILURE_ENV: "1",
    }
    try:
        outcome = run_supervised(run, environment=environment)
        assert outcome.outcome == "completed", (
            f"the runner must report the failed spawn, got {outcome.outcome!r}"
        )
        runner_outcome = outcome.runner_outcome or ""
        assert runner_outcome.startswith("error:SubprocessError"), (
            "the failed preexec publication must be reported by the runner, got "
            f"{runner_outcome!r}"
        )
        runner_pid = int(run.runner_pid_file.read_text(encoding="utf-8"))
        assert wait_until_gone(runner_pid), "the runner must be gone"
        assert not pid_file.exists(), (
            "the child program must not run after its publication hook fails"
        )
    finally:
        kill_leftover(run.runner_pid_file, run.child_pid_file, run.child_early_pid_file)


def test_slow_empty_discovery_is_covered_by_the_outer_grace(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Slow empty discovery plus cleanup waits still produces the deadline report."""
    settings = _GraceSettings()
    _apply_grace_settings(monkeypatch, settings)
    fixture = _fixture(
        tmp_path,
        sitecustomize=_slow_discovery_sitecustomize(
            attempts=settings.attempts,
            ps_timeout=settings.ps_timeout,
            cleanup=settings.cleanup,
            poll=settings.poll,
        ),
        deadline=settings.deadline,
    )
    started = time.monotonic()
    try:
        outcome = run_supervised(fixture.run, environment=fixture.environment)
        elapsed = time.monotonic() - started
        assert outcome.outcome == "deadline-exceeded", (
            "slow discovery plus cleanup must still write the supervisor report"
        )
        assert elapsed < 5.5, f"the outer wrapper waited {elapsed:.1f} s"
        runner_pid = int(fixture.run.runner_pid_file.read_text(encoding="utf-8"))
        assert wait_until_gone(runner_pid), "the supervisor must end the runner"
    finally:
        _cleanup(fixture)


def test_a_recorded_child_is_reclaimed_when_the_runner_is_gone(
    tmp_path: Path,
) -> None:
    """A recorded child group dies even when no runner process remains."""
    # The test owns the child's cleanup; this helper only starts it.
    # pylint: disable-next=consider-using-with
    child = subprocess.Popen(
        [sys.executable, "-c", "import time; time.sleep(120)"],
        start_new_session=True,
    )
    run = SupervisedRun(
        program="",
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=tmp_path / "pid",
        runner_timeout=120.0,
        deadline=1.0,
    )
    run.child_pid_file.write_text(f"{child.pid}\n", encoding="utf-8")
    try:
        process_groups.reclaim_leftover_runner(
            run, cleanup_seconds=0.2, poll_seconds=0.01
        )
        assert child.poll() is not None, "the recorded child group must be killed"
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
        child.wait()
