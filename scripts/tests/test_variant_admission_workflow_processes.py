"""Unit tests for terminating and verifying a recorded stand-in compiler.

The stand-in can lead a process group of its own (the bounded Rust runner
starts every probe and command in a new group) or share one with an ambient
compiler wrapper. The termination rule therefore signals the group only when
the stand-in leads it, and always verifies that the chosen process or group
emptied. These cases replace the operating-system calls so they run on every
platform and need no real process.
"""

import signal
import sys
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    import pytest
    from variant_admission_workflow_standin import StandInRecord

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_processes as processes
import variant_admission_workflow_standin as standin


class _Signals:
    """Record signals sent and answer existence probes from a script."""

    def __init__(self) -> None:
        """Start with an empty log and the target present until killed."""
        self.sent: list[tuple[str, int, int]] = []
        self.alive = True
        self.killable = True
        self.reaped: list[int] = []

    def pid(self, pid: int, sig: int) -> None:
        """Record a pid signal; SIGKILL ends the target when killable."""
        self.sent.append(("pid", pid, sig))
        if sig == signal.SIGKILL and self.killable:
            self.alive = False
        if sig == 0 and not self.alive:
            raise ProcessLookupError(pid)

    def group(self, group: int, sig: int) -> None:
        """Record a group signal; SIGKILL ends the target when killable."""
        self.sent.append(("group", group, sig))
        if sig == signal.SIGKILL and self.killable:
            self.alive = False
        if sig == 0 and not self.alive:
            raise ProcessLookupError(group)

    def await_target(
        self, predicate: cabc.Callable[[], bool], bound: float, pid: int
    ) -> bool:
        """Answer the predicate once and reap the pid, without polling."""
        del bound
        self.reaped.append(pid)
        return predicate()


def _install(monkeypatch: pytest.MonkeyPatch, signals: _Signals) -> None:
    """Route the module's seams to *signals* and stop real polling."""
    monkeypatch.setattr(processes, "_signal_pid", signals.pid)
    monkeypatch.setattr(processes, "_signal_group", signals.group)
    monkeypatch.setattr(processes, "_reap", signals.reaped.append)
    monkeypatch.setattr(processes, "_await", signals.await_target)


def _record(pid: int, pgid: int) -> StandInRecord:
    """Return a record with *pid*, *pgid* and a distinct session."""
    return standin.StandInRecord("-vV", pid, pgid, 9)


def _signals_sent(signals: _Signals) -> list[tuple[str, int, int]]:
    """Return *signals*' log without the zero-signal existence probes."""
    return [entry for entry in signals.sent if entry[2] != 0]


def test_a_group_leader_is_terminated_as_a_group(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A stand-in that leads its group is killed through the group."""
    signals = _Signals()
    _install(monkeypatch, signals)
    assert processes.terminate_recorded(_record(123, 123), bound=0.0), (
        "a leader must be reported gone only after its group empties"
    )
    assert _signals_sent(signals) == [
        ("group", 123, signal.SIGTERM),
        ("group", 123, signal.SIGKILL),
    ], f"a leader must be signalled through its own group: {_signals_sent(signals)}"


def test_a_non_leader_is_terminated_by_pid_only(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A stand-in sharing a wrapper's group must not signal that group."""
    signals = _Signals()
    _install(monkeypatch, signals)
    assert processes.terminate_recorded(_record(123, 456), bound=0.0), (
        "a non-leader must be reported gone only after its process exits"
    )
    assert _signals_sent(signals) == [
        ("pid", 123, signal.SIGTERM),
        ("pid", 123, signal.SIGKILL),
    ], f"a wrapper's group must never be signalled: {_signals_sent(signals)}"


def test_a_survivor_is_reported_not_gone(monkeypatch: pytest.MonkeyPatch) -> None:
    """A process that outlives SIGKILL is reported as not gone."""
    signals = _Signals()
    _install(monkeypatch, signals)
    monkeypatch.setattr(signals, "killable", False)
    assert not processes.terminate_recorded(_record(123, 456), bound=0.0), (
        "a surviving process must not be reported gone"
    )
    assert _signals_sent(signals) == [
        ("pid", 123, signal.SIGTERM),
        ("pid", 123, signal.SIGKILL),
    ], f"both signals must have been tried: {_signals_sent(signals)}"


def test_an_already_gone_process_is_reported_gone(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A process that exited before TERM is reported gone without SIGKILL."""
    signals = _Signals()
    signals.alive = False
    _install(monkeypatch, signals)
    assert processes.terminate_recorded(_record(123, 456), bound=0.0), (
        "an already exited process must be reported gone"
    )
    assert _signals_sent(signals) == [("pid", 123, signal.SIGTERM)], (
        f"no SIGKILL is needed for an exited process: {_signals_sent(signals)}"
    )


def test_a_vanished_process_answers_no_signal(monkeypatch: pytest.MonkeyPatch) -> None:
    """A TERM refused with ProcessLookupError ends the wait immediately."""
    signals = _Signals()
    _install(monkeypatch, signals)

    def gone(pid: int, sig: int) -> None:
        """Refuse every signal as a vanished process would."""
        del pid, sig
        raise ProcessLookupError

    monkeypatch.setattr(processes, "_signal_pid", gone)
    assert processes.terminate_recorded(_record(123, 456), bound=0.0), (
        "a vanished process must be reported gone"
    )
    assert not signals.sent, "no existence probe is needed after a vanished TERM"
