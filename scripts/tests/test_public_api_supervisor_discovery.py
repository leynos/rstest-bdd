"""Regressions for supervisor cleanup when process discovery is impaired.

The supervisor discovers an unpublished runner's child groups from the
process table. These cases simulate unavailable and stalled discovery in the
supervisor process while keeping discovery available to the outer wrapper,
and prove that the child and its descendant are still reclaimed within a
bounded time.
"""

import dataclasses
import os
import sys
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded_supervisor as supervisor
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
        "if len(sys.argv) > 1 and sys.argv[1] == 'supervise':\n"
        f"    sys.path.insert(0, {tests_dir!r})\n"
        "    import public_api_process_groups as groups\n"
        f"    mode = {mode!r}\n"
        "    if mode == 'unavailable':\n"
        "        def unavailable(_parent_pid):\n"
        "            raise groups.ProcessDiscoveryError('unavailable')\n"
        "        groups.child_process_groups = unavailable\n"
        "    elif mode == 'stalled':\n"
        "        def stalled(_parent_pid):\n"
        "            time.sleep(120)\n"
        "        groups.child_process_groups = stalled\n"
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


def _fixture(tmp_path: Path, mode: str) -> _DiscoveryFixture:
    """Create a stalled-runner case with the selected discovery failure."""
    observer_file = tmp_path / "observed-child.pid"
    sleeper_file = tmp_path / "sleeper.pid"
    stalled_marker = tmp_path / "runner-stalled"
    site_dir = tmp_path / "site"
    site_dir.mkdir()
    (site_dir / "sitecustomize.py").write_text(
        _discovery_sitecustomize(mode), encoding="utf-8"
    )
    run = SupervisedRun(
        program=_observer_program(observer_file, sleeper_file),
        cwd=tmp_path,
        report=tmp_path / "supervisor.json",
        descendant_pid_file=observer_file,
        runner_timeout=120.0,
        deadline=3.0,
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
    fixture = _fixture(tmp_path, "unavailable")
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
    fixture = _fixture(tmp_path, "stalled")
    started_at = time.monotonic()
    try:
        with pytest.raises(RuntimeError, match="supervisor outlived its grace period"):
            run_supervised(fixture.run, environment=fixture.environment)
        elapsed = time.monotonic() - started_at
        assert elapsed < 15.0, f"the supervisor waited {elapsed:.1f} s"
        _assert_cleanup(fixture)
    finally:
        _cleanup(fixture)
