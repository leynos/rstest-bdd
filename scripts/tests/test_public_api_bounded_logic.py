"""Unit tests for the bounded-run termination rules, on every platform.

``test_public_api_bounded`` proves the termination against real process groups,
which only POSIX has. These cases state the same rules against a stand-in
process and a recorded operating system, so the signal order, the reap
boundary, and the cleanup failure are covered wherever the scripts run.
"""

import contextlib
import os
import signal
import sys
import typing as typ
from pathlib import Path

import pytest

if typ.TYPE_CHECKING:
    import collections.abc as cabc

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import public_api_bounded as bounded
import public_api_timeout as timeout_rules
from test_prepared_fixture_tree_logic import (
    GROUP,
    KILL,
    Leader,
    Owned,
    System,
    as_process,
)


@pytest.fixture
def system(monkeypatch: pytest.MonkeyPatch) -> System:
    """Replace the operating-system calls the termination makes.

    Every name is set whether or not the platform defines it, and ``os.name``
    is pinned to ``posix`` so the signal rules run on Windows too.

    Returns
    -------
    System
        The record a case inspects.
    """
    recorded = System()
    monkeypatch.setattr(os, "name", "posix")
    monkeypatch.setattr(os, "killpg", recorded.killpg, raising=False)
    monkeypatch.setattr(os, "waitid", lambda *_args: object(), raising=False)
    for name in ("P_PID", "WEXITED", "WNOHANG", "WNOWAIT"):
        monkeypatch.setattr(os, name, 0, raising=False)
    monkeypatch.setattr(signal, "SIGKILL", KILL, raising=False)
    monkeypatch.setattr(bounded, "REAP_SECONDS", 0.05)
    monkeypatch.setattr(bounded, "POLL_SECONDS", 0.01)
    return recorded


def test_both_signals_are_sent_before_the_reap_and_only_probes_after(
    system: System,
) -> None:
    """SIGTERM then SIGKILL while unreaped; signal zero afterwards."""
    system.leader = leader = Leader()
    bounded.terminate_tree(as_process(leader))
    expected = [(signal.SIGTERM, True), (KILL, True)]
    assert system.delivered() == expected, "the signals or their order drifted"
    probes = [unreaped for sig, unreaped in system.sent if sig == 0]
    assert probes == [False], "the group is probed once, after the reap"
    assert leader.returncode is not None, "the leader must be reaped"


def test_a_group_with_a_survivor_after_sigkill_is_reported(system: System) -> None:
    """A group that will not empty is a cleanup failure naming the group."""
    system.survivors = True
    system.leader = leader = Leader()
    with pytest.raises(bounded.TreeSurvivedError, match=str(GROUP)):
        bounded.terminate_tree(as_process(leader))


def test_a_leader_that_will_not_be_reaped_is_reported(system: System) -> None:
    """A wait that times out after SIGKILL is not suppressed."""
    system.leader = leader = Leader(reapable=False)
    with pytest.raises(bounded.TreeSurvivedError, match="did not exit"):
        bounded.terminate_tree(as_process(leader))
    assert leader.returncode is None, "the leader was not reaped"


@pytest.mark.parametrize(
    ("survivors", "raised"),
    [
        pytest.param(False, False, id="its group has emptied"),
        pytest.param(True, True, id="its group still has a member"),
    ],
)
def test_a_reaped_leaders_group_is_probed_and_never_signalled(
    system: System, *, survivors: bool, raised: bool
) -> None:
    """Once reaped, the id may be reused, so only signal zero is sent."""
    system.survivors = survivors
    system.leader = leader = Leader(returncode=0)
    if raised:
        with pytest.raises(bounded.TreeSurvivedError, match="already reaped"):
            bounded.terminate_tree(as_process(leader))
    else:
        bounded.terminate_tree(as_process(leader))
    assert not system.delivered(), "a reaped leader's group must not be signalled"
    assert system.sent, "the group must still be asked whether it exists"


class _FakeClock:
    """A deterministic clock and sleep pair for reap-bound tests."""

    def __init__(self) -> None:
        """Start at zero with no recorded sleeps."""
        self.now = 0.0
        self.sleeps: list[float] = []

    @property
    def monotonic(self) -> cabc.Callable[[], float]:
        """Zero-argument clock function reading the fake time."""
        return lambda: self.now

    def sleep(self, seconds: float) -> None:
        """Record *seconds* and advance the fake clock by it."""
        self.sleeps.append(seconds)
        self.now += seconds


def test_waiting_for_the_leader_stops_at_the_grace_period(
    monkeypatch: pytest.MonkeyPatch, system: System
) -> None:
    """A leader that never exits does not hold the escalation up for ever."""
    del system
    asked: list[int] = []
    clock = _FakeClock()

    def waitid(_kind: int, pid: int, _flags: int) -> None:
        """Report that the process has not exited."""
        asked.append(pid)

    monkeypatch.setattr(os, "waitid", waitid, raising=False)
    timing = timeout_rules.ReapBounds(
        0.05,
        0.01,
        monotonic=clock.monotonic,
        sleep=clock.sleep,
    )
    bounded._await_leader_exit(GROUP, timing)
    assert asked, "the leader must be asked whether it has exited"
    assert set(asked) == {GROUP}, "only the leader is asked"
    assert clock.sleeps == [0.01] * 5, "the poll interval must come from the bounds"
    assert clock.now == pytest.approx(0.05), "the wait must stop at the grace deadline"


def test_terminate_tree_uses_the_injected_clock(
    monkeypatch: pytest.MonkeyPatch, system: System
) -> None:
    """Termination polls with the injected clock rather than the real one."""
    clock = _FakeClock()
    system.leader = leader = Leader()
    monkeypatch.setattr(os, "waitid", lambda *_args: None, raising=False)
    timing = timeout_rules.ReapBounds(
        0.05,
        0.01,
        monotonic=clock.monotonic,
        sleep=clock.sleep,
    )
    bounded.terminate_tree(as_process(leader), timing=timing)
    assert clock.sleeps == [0.01] * 5, "the group wait must consume the injected clock"
    assert leader.returncode is not None, "the leader must still be reaped"


def test_a_confirmed_cleanup_leaves_the_process_in_its_stack(system: System) -> None:
    """A tree that has gone is left for the stack to close as usual."""
    system.leader = leader = Leader()
    owned = Owned()
    with contextlib.ExitStack() as stack:
        stack.enter_context(owned)
        bounded._settle(stack, as_process(leader))
    assert owned.exited, "a settled process is still closed by its stack"
    assert not leader.stdout.closed, "its pipes are the stack's to close"


def test_an_unconfirmed_cleanup_abandons_the_process(system: System) -> None:
    """A tree that survived is taken out of the stack with its pipes closed."""
    system.survivors = True
    system.leader = leader = Leader()
    owned = Owned()
    with contextlib.ExitStack() as stack:
        stack.enter_context(owned)
        with pytest.raises(bounded.TreeSurvivedError):
            bounded._settle(stack, as_process(leader))
    assert not owned.exited, "an abandoned process must not be waited for"
    closed = leader.stdout.closed and leader.stderr.closed
    assert closed, "an abandoned process's pipes must be closed"


def test_abandoning_a_process_without_pipes_is_harmless() -> None:
    """A process started without captured pipes has none to close."""
    leader = Leader()
    leader.stdout = typ.cast("typ.Any", None)
    leader.stderr = typ.cast("typ.Any", None)
    bounded._abandon_pipes(as_process(leader))
    assert leader.stdout is None, "there was nothing to close"


@pytest.mark.parametrize(
    "timeout",
    [float("inf"), float("-inf"), float("nan"), 0.0, -1.0, 86_401.0, 1e9],
    ids=[
        "infinity",
        "negative-infinity",
        "nan",
        "zero",
        "negative",
        "above-maximum",
        "huge-finite",
    ],
)
def test_timeout_outside_the_supported_range_is_rejected(timeout: float) -> None:
    """The shared validator rejects non-finite, non-positive, and huge bounds."""
    message = timeout_rules.timeout_error(timeout)
    assert message is not None, f"the unusable bound {timeout!r} must be rejected"
    assert "positive finite" in message, "the diagnostic must name the contract"
    assert "86400" in message, "the diagnostic must name the supported maximum"


@pytest.mark.parametrize("timeout", [0.5, 1.0, 86_400.0])
def test_timeout_within_the_supported_range_is_accepted(timeout: float) -> None:
    """A positive finite bound at or below the maximum is accepted."""
    assert timeout_rules.timeout_error(timeout) is None, (
        f"the supported bound {timeout!r} must be accepted"
    )


def test_run_bounded_rejects_an_unusable_timeout_before_spawning(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An overflowing bound is a ValueError, not a child left without a deadline."""
    spawned: list[object] = []

    def record_spawn(*_args: object, **_kwargs: object) -> object:
        """Fail if a child reaches the spawn step despite the invalid bound."""
        spawned.append(True)
        raise AssertionError("spawned")

    monkeypatch.setattr(bounded, "_start_process", record_spawn)
    with pytest.raises(ValueError, match="86400"):
        bounded.run_bounded(["cargo"], cwd=tmp_path, env={}, timeout=1e9)
    assert not spawned, "validation must run before any child is started"
