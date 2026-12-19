"""Find and reclaim the process groups of a supervised runner's children.

The supervisor starts its runner in one session, and the runner starts the
bounded child in another. If the runner stalls before publishing the child's
process-group id, consulting the operating system's process table gives the
supervisor an independent way to find that group. The outer test wrapper uses
the same discovery when the supervisor's own discovery fails, stalls, or is
abandoned at its grace deadline.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs a fixed ps listing.
import time
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    from public_api_bounded_supervisor import SupervisedRun

#: How long the fallback POSIX ``ps`` listing may take.
PS_TIMEOUT_SECONDS = 1.0


class ProcessDiscoveryError(RuntimeError):
    """Process-table discovery could not be completed."""


def read_pid(path: Path) -> int | None:
    """Return the process id recorded in *path*, or ``None`` when absent."""
    try:
        return int(path.read_text(encoding="utf-8"))
    except OSError, ValueError:
        return None


def signal_group(pid: int, sig: int) -> None:
    """Send *sig* to the process group identified by *pid*."""
    with contextlib.suppress(OSError):
        os.killpg(pid, sig)


def group_exists(group: int) -> bool:
    """Return whether process group *group* still has a member."""
    try:
        os.killpg(group, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def await_group_gone(group: int, deadline: float, poll_seconds: float) -> None:
    """Wait until *deadline* for *group* to have no members."""
    while time.monotonic() < deadline:
        if not group_exists(group):
            return
        time.sleep(poll_seconds)


def await_groups(
    groups: set[int], *, cleanup_seconds: float, poll_seconds: float
) -> None:
    """Wait boundedly for every group in *groups* to have no members."""
    gone_by = time.monotonic() + cleanup_seconds
    for group in sorted(groups):
        await_group_gone(group, gone_by, poll_seconds)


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


def _parse_ps_groups(output: str, parent_pid: int) -> tuple[int, ...]:
    """Return child groups parsed from POSIX ``ps`` *output*."""
    groups: set[int] = set()
    for line in output.splitlines():
        fields = line.split()
        try:
            _pid, parent, group = (int(field) for field in fields)
        except ValueError:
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
    except subprocess.TimeoutExpired as error:
        message = f"discovering child groups of {parent_pid} timed out"
        raise ProcessDiscoveryError(message) from error
    except OSError as error:
        message = f"could not run ps to discover child groups of {parent_pid}"
        raise ProcessDiscoveryError(message) from error
    if completed.returncode != 0:
        message = (
            f"ps could not discover child groups of {parent_pid}: "
            f"status {completed.returncode}"
        )
        raise ProcessDiscoveryError(message)
    return _parse_ps_groups(completed.stdout, parent_pid)


def child_process_groups(parent_pid: int) -> tuple[int, ...]:
    """Return process groups led by direct children of *parent_pid*."""
    if Path("/proc").is_dir():
        try:
            return _proc_child_groups(parent_pid)
        except OSError:
            pass
    return _ps_child_groups(parent_pid)


def cleanup_recorded(run: SupervisedRun) -> None:
    """Kill any process groups recorded for a run whose report failed."""
    for pid_file in (run.runner_pid_file, run.child_pid_file):
        pid = read_pid(pid_file)
        if pid is not None:
            signal_group(pid, signal.SIGKILL)


def kill_tree(leader_pid: int, child_pid_file: Path) -> set[int]:
    """Stop *leader_pid*, kill its child groups, and return every group."""
    signal_group(leader_pid, signal.SIGSTOP)
    children: set[int] = set()
    with contextlib.suppress(ProcessDiscoveryError):
        children.update(child_process_groups(leader_pid))
    recorded = read_pid(child_pid_file)
    if recorded is not None:
        children.add(recorded)
    for group in sorted(children):
        signal_group(group, signal.SIGKILL)
    signal_group(leader_pid, signal.SIGKILL)
    return children | {leader_pid}


def reclaim_leftover_runner(
    run: SupervisedRun,
    *,
    cleanup_seconds: float,
    poll_seconds: float,
) -> None:
    """Reclaim a runner left alive after its supervisor exited."""
    runner_pid = read_pid(run.runner_pid_file)
    if runner_pid is None or not group_exists(runner_pid):
        return
    groups = kill_tree(runner_pid, run.child_pid_file)
    await_groups(groups, cleanup_seconds=cleanup_seconds, poll_seconds=poll_seconds)


def _reclaim_supervisor_children(supervisor_pid: int, run: SupervisedRun) -> set[int]:
    """Reclaim the supervisor's child groups and return every found group."""
    groups: set[int] = set()
    runner_pid = read_pid(run.runner_pid_file)
    if runner_pid is not None and group_exists(runner_pid):
        groups.update(kill_tree(runner_pid, run.child_pid_file))
    try:
        direct = child_process_groups(supervisor_pid)
    except ProcessDiscoveryError:
        direct = ()
    for group in direct:
        if group == supervisor_pid or group in groups:
            continue
        if group_exists(group):
            groups.update(kill_tree(group, run.child_pid_file))
    return groups


def abandon_supervisor(
    supervisor: subprocess.Popen[bytes],
    run: SupervisedRun,
    *,
    cleanup_seconds: float,
    poll_seconds: float,
) -> None:
    """Stop *supervisor* and reclaim runner, child, and recorded groups."""
    signal_group(supervisor.pid, signal.SIGSTOP)
    groups = _reclaim_supervisor_children(supervisor.pid, run)
    for group in sorted(groups - {supervisor.pid}):
        signal_group(group, signal.SIGKILL)
    signal_group(supervisor.pid, signal.SIGKILL)
    cleanup_recorded(run)
    with contextlib.suppress(subprocess.TimeoutExpired):
        supervisor.wait(timeout=cleanup_seconds)
    await_groups(
        groups | {supervisor.pid},
        cleanup_seconds=cleanup_seconds,
        poll_seconds=poll_seconds,
    )
