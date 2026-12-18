"""Real POSIX process-group timeout tests for the warm-up driver."""

import os
import sys
import time
from pathlib import Path

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_execution import run_command
from warm_fixture_recipe_model import CommandSpec

_PARENT_SCRIPT = "\n".join([
    "import os, pathlib, subprocess, sys, time",
    "parent_file, child_file = sys.argv[1], sys.argv[2]",
    "child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])",
    "pathlib.Path(parent_file).write_text(str(os.getpid()), encoding='utf-8')",
    "pathlib.Path(child_file).write_text(str(child.pid), encoding='utf-8')",
    "time.sleep(60)",
])


def _is_alive(pid: int) -> bool:
    """Return whether *pid* is a live process, excluding zombies."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    stat = Path(f"/proc/{pid}/stat")
    try:
        text = stat.read_text(encoding="utf-8")
    except OSError:
        return True
    try:
        state = text.rsplit(")", 1)[1].split()[0]
    except IndexError, ValueError:
        return True
    return state not in {"Z", "X"}


def test_timeout_kills_parent_and_descendant_in_process_group(
    tmp_path: Path,
) -> None:
    """A timed-out command's whole process group is terminated, leaving no orphan."""
    parent_file = tmp_path / "parent.pid"
    child_file = tmp_path / "child.pid"
    spec = CommandSpec(
        argv=(
            sys.executable,
            "-c",
            _PARENT_SCRIPT,
            str(parent_file),
            str(child_file),
        ),
        cwd=tmp_path,
        env=dict(os.environ),
        timeout=2.0,
    )
    with pytest.raises(WarmupError, match="command timed out"):
        run_command(spec)
    assert parent_file.is_file(), "the parent pid file must be written"
    assert child_file.is_file(), (
        "the timed-out command must have spawned its descendant before the deadline"
    )
    parent_pid = int(parent_file.read_text(encoding="utf-8"))
    child_pid = int(child_file.read_text(encoding="utf-8"))
    assert parent_pid != child_pid, "parent and descendant must be distinct"
    deadline = time.monotonic() + 5.0
    while time.monotonic() < deadline and (
        _is_alive(parent_pid) or _is_alive(child_pid)
    ):
        time.sleep(0.05)
    assert not _is_alive(parent_pid), "the timed-out parent must be terminated"
    assert not _is_alive(child_pid), (
        "the descendant in the process group must also be terminated"
    )
