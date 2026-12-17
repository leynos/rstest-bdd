"""Bounded execution of the gate's `cargo public-api` children.

`cargo public-api` builds rustdoc JSON and, for the published comparison, can
download a crate from the registry. Either can stall on something outside this
repository's control. Without a deadline the gate would wait forever and never
reach its documented gate-error status, so this module gives one fixed child a
wall-clock bound and, when it expires or the gate is interrupted, ends the
child's whole process tree.

The termination rules are the ones :mod:`prepared_fixture_tree` already uses for
a nested build: the child starts in a group of its own, `SIGTERM` goes to the
group first, `SIGKILL` follows, and the group is confirmed empty. That module
is about a workflow's fixture target directory; this one is about one gate
check, so the shared rules live here rather than being borrowed through a name
that would misdescribe the caller.

On Windows there is no POSIX process group to signal, so the timeout path kills
the direct child only. `cargo` is the direct child there too, and the gate runs
on Windows for its own tests rather than as a release gate, so that weaker
guarantee is acceptable and is stated rather than implied.
"""

import contextlib
import os
import signal
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs and signals a fixed-argv child; spawns no shell.
import time
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

#: How long one `cargo public-api` child may run before its tree is ended.
#:
#: A cold listing builds the whole crate's rustdoc JSON; the published diff can
#: additionally fetch a crate. Both finish well inside this bound on a hosted
#: runner, and the hosted `lint` job's own timeout is larger still. This exists
#: to turn a stall into a named gate error, not to pace a healthy build.
CHILD_TIMEOUT_SECONDS = 900.0

#: How long a terminated tree is given to exit before it is killed outright.
REAP_SECONDS = 10.0

#: How often the group is asked whether it has emptied.
POLL_SECONDS = 0.05


class TreeSurvivedError(RuntimeError):
    """A timed-out child's process tree could not be confirmed gone.

    Raised in place of the timeout so the caller does not mistake a child that
    may still be writing for one that has stopped. It changes what may happen
    next, which a bare timeout does not.
    """


def terminate_tree(process: subprocess.Popen[str]) -> None:
    """Kill *process* and, on POSIX, every descendant before returning.

    The direct child on POSIX is `cargo`, whose `rustc` descendants are
    separate processes in the same group. Killing only `cargo` leaves those
    compilers running, so the group is signalled instead. Both signals are sent
    before the child is reaped: an unreaped leader keeps the group id bound to
    this tree, so neither call can reach an unrelated group.

    A leader that `Popen.communicate` already reaped before re-raising an
    interrupt has released its id: the group may have been reused, so it is
    only asked whether it still exists. A descendant left behind is reported
    as a surviving tree rather than signalled through a possibly reused id.

    Windows has no POSIX group to signal, so only the direct child is killed.
    That is a weaker guarantee, stated in the module documentation; the gate's
    release lane is Linux.

    Parameters
    ----------
    process : subprocess.Popen[str]
        The direct child whose group is ended. On POSIX it must have been
        started with a session of its own so that its process group id is its
        process id.

    Raises
    ------
    TreeSurvivedError
        When the group still has a member after `SIGKILL`, the child cannot be
        reaped within the grace period, or an already-reaped leader's group
        still has a member.
    """
    if os.name != "posix":
        failure = _kill_direct_child(process)
    elif process.returncode is not None:
        failure = _reaped_leader_failure(process.pid)
    else:
        failure = _end_group(process)
    if failure is not None:
        raise TreeSurvivedError(failure)


def _kill_direct_child(process: subprocess.Popen[str]) -> str | None:
    """Kill and reap the direct child, reporting a reap failure."""
    if process.returncode is not None:
        return None
    process.kill()
    return _reap(process)


def _reaped_leader_failure(group: int) -> str | None:
    """Return why a reaped leader's group cannot be left as it is."""
    if _group_exited(group):
        return None
    return (
        f"process {group} was already reaped and its group still has a "
        "member; the group cannot be signalled once its id may be reused"
    )


def _end_group(process: subprocess.Popen[str]) -> str | None:
    """Signal an unreaped leader's group, reporting a surviving group."""
    group = process.pid
    os.killpg(group, signal.SIGTERM)
    _await_leader_exit(group)
    os.killpg(group, signal.SIGKILL)
    failure = _reap(process)
    if failure is not None:
        return failure
    if not _group_exited(group):
        return f"process group {group} still has a member after SIGKILL"
    return None


def _reap(process: subprocess.Popen[str]) -> str | None:
    """Reap *process* within the grace period, or report that it survived."""
    try:
        process.wait(timeout=REAP_SECONDS)
    except subprocess.TimeoutExpired:
        return f"process {process.pid} did not exit after SIGKILL"
    return None


def _await_leader_exit(pid: int) -> None:
    """Wait up to ``REAP_SECONDS`` for *pid* to exit, without reaping it.

    Reaping the leader here would release the id that names the group while a
    signal is still to be sent to that group.
    """
    deadline = time.monotonic() + REAP_SECONDS
    flags = os.WEXITED | os.WNOHANG | os.WNOWAIT
    while time.monotonic() < deadline:
        if os.waitid(os.P_PID, pid, flags) is not None:
            return
        time.sleep(POLL_SECONDS)


def _group_exited(group: int) -> bool:
    """Wait up to ``REAP_SECONDS`` for every process in *group* to exit."""
    deadline = time.monotonic() + REAP_SECONDS
    while time.monotonic() < deadline:
        try:
            os.killpg(group, 0)
        except ProcessLookupError:
            return True
        time.sleep(POLL_SECONDS)
    return False


def _settle(stack: contextlib.ExitStack, process: subprocess.Popen[str]) -> None:
    """Terminate a timed-out or interrupted tree, abandoning it if it will not go.

    *stack* owns *process*, and leaving it waits for the process with no bound,
    which a process that survived `SIGKILL` will not allow. So when the tree
    cannot be confirmed gone the process is taken out of the stack and its
    pipes are closed before the error reaches the caller.

    Raises
    ------
    TreeSurvivedError
        When [`terminate_tree`] could not confirm the tree gone. The process
        has been abandoned, not reaped, when this is raised.
    """
    try:
        terminate_tree(process)
    except TreeSurvivedError:
        stack.pop_all()
        _abandon_pipes(process)
        raise


def _abandon_pipes(process: subprocess.Popen[str]) -> None:
    """Close this side of *process*'s pipes without waiting for it."""
    for pipe in (process.stdout, process.stderr):
        if pipe is not None:
            pipe.close()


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
    with contextlib.ExitStack() as stack:
        process = stack.enter_context(
            subprocess.Popen(  # ruff: ignore[subprocess-without-shell-equals-true] - fixed argv, no shell.
                tuple(argv),
                cwd=cwd,
                env=dict(env),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="replace",
                # POSIX gives the child a group of its own so a timeout can
                # signal the tree. Windows has no such group and rejects it.
                start_new_session=os.name == "posix",
            )
        )
        try:
            stdout, stderr = process.communicate(timeout=timeout)
        except subprocess.TimeoutExpired, KeyboardInterrupt:
            _settle(stack, process)
            raise
        return subprocess.CompletedProcess(
            args=tuple(argv),
            returncode=typ.cast("int", process.returncode),
            stdout=stdout,
            stderr=stderr,
        )
