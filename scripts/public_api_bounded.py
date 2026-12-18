"""Bounded execution of the gate's `cargo public-api` children.

`cargo public-api` builds rustdoc JSON, which can access the network, and for
the published comparison can download a crate from the registry. Either can
stall on something outside this repository's control. Without a deadline the
gate would wait forever and never reach its documented gate-error status, so
this module gives one fixed child a wall-clock bound and, when it expires or
the gate is interrupted, ends the child's whole process tree.

The termination rules are the ones :mod:`prepared_fixture_tree` already uses for
a nested build: the child starts in a group of its own, `SIGTERM` goes to the
group first, `SIGKILL` follows, and the group is confirmed empty. That module
is about a workflow's fixture target directory; this one is about one gate
check, so the shared rules live here rather than being borrowed through a name
that would misdescribe the caller.

On Windows there is no POSIX process group to signal. A child start can be
resolved through an intermediate shell that owns the real launcher, and
descendants inherit the captured pipes, so ending only the direct child can
leave a writer alive while ``Popen`` cleanup waits on its pipe. The Windows
path therefore owns the child in a Job Object through :mod:`public_api_windows`
and ends every member of that job, waiting boundedly for each one and for the
captured pipes to reach end of file.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs and signals a fixed-argv child; spawns no shell.
import typing as typ

import public_api_windows
from public_api_timeout import CHILD_TIMEOUT_SECONDS, ReapBounds, timeout_error

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

#: How long a terminated tree is given to exit before it is killed outright.
REAP_SECONDS = 10.0

#: How often the group is asked whether it has emptied.
POLL_SECONDS = 0.05


def _default_timing() -> ReapBounds:
    """Return timing built from the module's current grace and poll bounds."""
    return ReapBounds(REAP_SECONDS, POLL_SECONDS)


class TreeSurvivedError(RuntimeError):
    """A child's process tree or pipe cleanup could not be confirmed.

    Raised in place of the timeout or interrupt so the caller does not mistake
    a child that may still be writing, or a pipe reader that may still be
    draining, for a stopped child. It changes what may happen next, which a
    bare timeout does not.
    """


def _is_posix() -> bool:
    """Return whether this process can signal POSIX process groups."""
    return typ.cast("str", os.name) == "posix"


def terminate_tree(
    process: subprocess.Popen[str],
    job: public_api_windows.WindowsJob | None = None,
    *,
    timing: ReapBounds | None = None,
) -> None:
    """Kill *process* and its descendants before returning.

    The direct child on POSIX is `cargo`, whose `rustc` descendants are
    separate processes in the same group. Killing only `cargo` leaves those
    compilers running, so the group is signalled instead. Both signals are sent
    before the child is reaped: an unreaped leader keeps the group id bound to
    this tree, so neither call can reach an unrelated group.

    A leader that `Popen.communicate` already reaped before re-raising an
    interrupt has released its id: the group may have been reused, so it is
    only asked whether it still exists. A descendant left behind is reported
    as a surviving tree rather than signalled through a possibly reused id.

    On Windows the child is owned by *job*. The job's members are terminated
    and waited for, the direct child is reaped within the grace period, and the
    captured pipe readers are given the remaining grace period to finish. A
    tree or reader that cannot be confirmed gone is reported instead of being
    waited for.

    Parameters
    ----------
    process : subprocess.Popen[str]
        The direct child whose tree is ended. On POSIX it must have been
        started with a session of its own so that its process group id is its
        process id.
    job : public_api_windows.WindowsJob | None, default=None
        The Job Object owning the Windows tree, or ``None`` on POSIX.
    timing : ReapBounds | None, default=None
        The grace period, poll interval, clock, and sleep to use; defaults to
        the module's current bounds and the real clock.

    Raises
    ------
    TreeSurvivedError
        When the group still has a member after `SIGKILL`, the child cannot be
        reaped within the grace period, an already-reaped leader's group still
        has a member, or the Windows job or its captured pipe readers cannot
        be confirmed ended.
    """
    active_timing = timing if timing is not None else _default_timing()
    if not _is_posix():
        failure = _end_windows_tree(process, job, active_timing)
    elif process.returncode is not None:
        failure = _reaped_leader_failure(process.pid, active_timing)
    else:
        failure = _end_group(process, active_timing)
    if failure is not None:
        raise TreeSurvivedError(failure)


def _end_windows_tree(
    process: subprocess.Popen[str],
    job: public_api_windows.WindowsJob | None,
    timing: ReapBounds,
) -> str | None:
    """End the Windows job's tree and wait boundedly for its pipes to close."""
    if job is None:
        return (
            f"process {process.pid} is not owned by a Windows job; "
            "its process tree cannot be confirmed gone"
        )
    deadlined = timing.deadline()
    failure = job.terminate(deadlined)
    if failure is not None:
        return failure
    if process.returncode is None:
        remaining = max(0.0, deadlined - timing.monotonic())
        try:
            process.wait(timeout=remaining)
        except subprocess.TimeoutExpired:
            return f"process {process.pid} did not exit after job termination"
    return _await_reader_threads(process, deadlined, timing)


def _await_reader_threads(
    process: subprocess.Popen[str],
    deadline: float,
    timing: ReapBounds,
) -> str | None:
    """Wait until *deadline* for Windows pipe readers to finish."""
    for name in ("stdout_thread", "stderr_thread"):
        thread = getattr(process, name, None)
        if thread is None:
            continue
        remaining = max(0.0, deadline - timing.monotonic())
        thread.join(remaining)
        if thread.is_alive():
            return f"the {name} did not finish after the process tree ended"
    return None


def _reaped_leader_failure(group: int, timing: ReapBounds) -> str | None:
    """Return why a reaped leader's group cannot be left as it is."""
    if _group_exited(group, timing):
        return None
    return (
        f"process {group} was already reaped and its group still has a "
        "member; the group cannot be signalled once its id may be reused"
    )


def _end_group(process: subprocess.Popen[str], timing: ReapBounds) -> str | None:
    """Signal an unreaped leader's group, reporting a surviving group."""
    group = process.pid
    os.killpg(group, signal.SIGTERM)
    _await_leader_exit(group, timing)
    os.killpg(group, signal.SIGKILL)
    failure = _reap(process, timing)
    if failure is not None:
        return failure
    if not _group_exited(group, timing):
        return f"process group {group} still has a member after SIGKILL"
    return None


def _reap(process: subprocess.Popen[str], timing: ReapBounds) -> str | None:
    """Reap *process* within the grace period, or report that it survived."""
    try:
        process.wait(timeout=timing.grace_seconds)
    except subprocess.TimeoutExpired:
        return f"process {process.pid} did not exit after SIGKILL"
    return None


def _await_leader_exit(pid: int, timing: ReapBounds) -> None:
    """Wait up to ``grace_seconds`` for *pid* to exit, without reaping it.

    Reaping the leader here would release the id that names the group while a
    signal is still to be sent to that group.
    """
    deadline = timing.deadline()
    flags = os.WEXITED | os.WNOHANG | os.WNOWAIT
    while timing.monotonic() < deadline:
        if os.waitid(os.P_PID, pid, flags) is not None:
            return
        timing.sleep(timing.poll_seconds)


def _group_exited(group: int, timing: ReapBounds) -> bool:
    """Wait up to ``grace_seconds`` for every process in *group* to exit."""
    deadline = timing.deadline()
    while timing.monotonic() < deadline:
        try:
            os.killpg(group, 0)
        except ProcessLookupError:
            return True
        timing.sleep(timing.poll_seconds)
    return False


def _settle(
    stack: contextlib.ExitStack,
    process: subprocess.Popen[str],
    job: public_api_windows.WindowsJob | None = None,
    *,
    timing: ReapBounds | None = None,
) -> None:
    """Terminate a timed-out or interrupted tree, abandoning it if it will not go.

    *stack* owns *process*, and leaving it waits for the process with no bound,
    which a process that survived `SIGKILL` will not allow. So when the tree
    cannot be confirmed gone the process is taken out of the stack and its
    pipes are released as the platform allows before the error reaches the
    caller: closed on POSIX, or left to interpreter exit on Windows where a
    reader thread may still be blocked in them.

    Parameters
    ----------
    stack : contextlib.ExitStack
        The stack that owns *process* and its Windows job, when there is one.
    process : subprocess.Popen[str]
        The timed-out or interrupted child.
    job : public_api_windows.WindowsJob | None, default=None
        The Job Object owning the Windows tree, or ``None`` on POSIX.
    timing : ReapBounds | None, default=None
        The grace period, poll interval, clock, and sleep to use; defaults to
        the module's current bounds and the real clock.

    Raises
    ------
    TreeSurvivedError
        When [`terminate_tree`] could not confirm the tree gone. The process
        has been abandoned, not reaped, when this is raised.
    """
    active_timing = timing if timing is not None else _default_timing()
    try:
        terminate_tree(process, job, timing=active_timing)
    except TreeSurvivedError:
        stack.pop_all()
        _abandon_pipes(process)
        if job is not None:
            job.close()
        raise


def _abandon_pipes(process: subprocess.Popen[str]) -> None:
    """Release this side of *process*'s pipes without waiting for it.

    On POSIX the pipes are read on the calling thread, so closing them here
    cannot block. On Windows ``communicate`` reads the captured pipes on daemon
    threads, and closing a pipe while a reader is blocked in it can wait for
    that reader, so the pipes are left to interpreter exit instead.
    """
    if not _is_posix():
        return
    for pipe in (process.stdout, process.stderr):
        if pipe is not None:
            pipe.close()


def _start_process(
    stack: contextlib.ExitStack,
    argv: cabc.Sequence[str],
    *,
    cwd: Path,
    env: cabc.Mapping[str, str],
) -> tuple[subprocess.Popen[str], public_api_windows.WindowsJob | None]:
    """Start *argv* owned by *stack*.

    On Windows the child starts suspended inside a Job Object, so the job
    callback is registered before the process's ``Popen`` cleanup runs. That
    way an unexpected unwind closes the job first and terminates the tree
    before ``Popen`` waits for it.

    Returns
    -------
    tuple[subprocess.Popen[str], public_api_windows.WindowsJob | None]
        The started child, and the Job Object owning its tree on Windows or
        ``None`` on POSIX.
    """
    if not _is_posix():
        bounds = _default_timing()
        process, job = public_api_windows.start_process(
            argv, cwd=cwd, env=env, bounds=bounds
        )
        stack.enter_context(process)
        stack.callback(job.close)
        return process, job
    # The caller's stack owns the child, not this function's scope.
    # pylint: disable-next=consider-using-with
    process = subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
        tuple(argv),
        cwd=cwd,
        env=dict(env),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        # POSIX gives the child a group of its own so a timeout can signal
        # the tree.
        start_new_session=True,
    )
    stack.enter_context(process)
    return process, None


def run_bounded(
    argv: cabc.Sequence[str],
    *,
    cwd: Path,
    env: cabc.Mapping[str, str],
    timeout: float = CHILD_TIMEOUT_SECONDS,
) -> subprocess.CompletedProcess[str]:
    """
    Run *argv* to completion under a wall-clock bound.

    Parameters
    ----------
    argv : collections.abc.Sequence[str]
        The fixed command and its arguments. No shell is involved.
    cwd : pathlib.Path
        The working directory for the child.
    env : collections.abc.Mapping[str, str]
        The complete environment for the child.
    timeout : float, default=CHILD_TIMEOUT_SECONDS
        The wall-clock bound in seconds.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The captured result, with UTF-8-decoded text streams. A non-zero exit
        is returned, not raised: the caller decides what a status means.

    Raises
    ------
    ValueError
        When *timeout* is not a positive finite value within the supported
        maximum. Validation happens before any child starts.
    subprocess.TimeoutExpired
        When the child outlives *timeout*. Its tree has been terminated first.
    KeyboardInterrupt
        When the caller is interrupted while the child runs. Its tree has been
        terminated first, then the interrupt is re-raised.

    Notes
    -----
    The tree has been terminated when either is raised. If it could not be
    confirmed gone, [`_settle`] raises `TreeSurvivedError` in their place,
    because the child must then be abandoned rather than waited for.
    """
    invalid_timeout = timeout_error(timeout)
    if invalid_timeout is not None:
        raise ValueError(invalid_timeout)
    with contextlib.ExitStack() as stack:
        process, job = _start_process(stack, argv, cwd=cwd, env=env)
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired, KeyboardInterrupt:
            _settle(stack, process, job)
            raise
        return subprocess.CompletedProcess(
            args=tuple(argv),
            returncode=typ.cast("int", process.returncode),
            stdout=stdout,
            stderr=stderr,
        )
