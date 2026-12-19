"""Find process groups led by direct children of a supervised process.

The supervisor starts its runner in one session, and the runner starts the
bounded child in another. If the runner stalls before publishing the child's
process-group id, consulting the operating system's process table gives the
supervisor an independent way to find that group.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs a fixed ps listing.
from pathlib import Path

#: How long the fallback POSIX ``ps`` listing may take.
PS_TIMEOUT_SECONDS = 5.0


def _proc_child_groups(parent_pid: int) -> tuple[int, ...]:
    """Return child process groups discovered from Linux ``/proc``."""
    groups: set[int] = set()
    for entry in Path("/proc").iterdir():
        if not entry.name.isdigit():
            continue
        try:
            stat = (entry / "stat").read_text(encoding="utf-8")
            tail = stat.rsplit(")", 1)[1].split()
            parent = int(tail[1])
            group = int(tail[2])
        except OSError, IndexError, ValueError:
            continue
        if parent == parent_pid and group not in {0, parent_pid}:
            groups.add(group)
    return tuple(sorted(groups))


def _ps_child_groups(parent_pid: int) -> tuple[int, ...]:
    """Return child process groups discovered with POSIX ``ps``."""
    try:
        completed = subprocess.run(
            ["ps", "-A", "-o", "pid=,ppid=,pgid="],  # ruff: ignore[start-process-with-partial-path] - ps comes from PATH.
            capture_output=True,
            text=True,
            timeout=PS_TIMEOUT_SECONDS,
            check=False,
        )
    except OSError, subprocess.TimeoutExpired:
        return ()
    groups: set[int] = set()
    for line in completed.stdout.splitlines():
        fields = line.split()
        try:
            _pid, parent, group = (int(field) for field in fields)
        except ValueError:
            continue
        if parent == parent_pid and group not in {0, parent_pid}:
            groups.add(group)
    return tuple(sorted(groups))


def child_process_groups(parent_pid: int) -> tuple[int, ...]:
    """Return process groups led by direct children of *parent_pid*."""
    if Path("/proc").is_dir():
        try:
            return _proc_child_groups(parent_pid)
        except OSError:
            pass
    return _ps_child_groups(parent_pid)
