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

import pytest

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from variant_admission_workflow_standin import StandInRecord

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_processes as processes
import variant_admission_workflow_standin as standin

#: The ``SIGKILL`` value, which Windows does not define as a signal name.
KILL = 9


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
        if sig == KILL and self.killable:
            self.alive = False
        if sig == 0 and not self.alive:
            raise ProcessLookupError(pid)

    def group(self, group: int, sig: int) -> None:
        """Record a group signal; SIGKILL ends the target when killable."""
        self.sent.append(("group", group, sig))
        if sig == KILL and self.killable:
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
    monkeypatch.setattr(signal, "SIGKILL", KILL, raising=False)


def _record(pid: int, pgid: int) -> StandInRecord:
    """Return a record with *pid*, *pgid* and a distinct session."""
    return standin.StandInRecord("-vV", pid, pgid, 9)


def _signals_sent(signals: _Signals) -> list[tuple[str, int, int]]:
    """Return *signals*' log without the zero-signal existence probes."""
    return [entry for entry in signals.sent if entry[2] != 0]


@pytest.mark.parametrize(
    ("pgid", "kind", "description"),
    [
        (123, "group", "a leader must be signalled through its own group"),
        (456, "pid", "a wrapper's group must never be signalled"),
    ],
)
def test_a_stand_in_is_terminated_by_the_process_it_owns(
    monkeypatch: pytest.MonkeyPatch,
    pgid: int,
    kind: str,
    description: str,
) -> None:
    """A leader is killed through its group; a wrapper's child by pid alone."""
    signals = _Signals()
    _install(monkeypatch, signals)
    assert processes.terminate_recorded(_record(123, pgid), bound=0.0), (
        f"{description}: a stand-in must be reported gone only after its "
        f"{kind} is confirmed empty"
    )
    expected = [
        (kind, 123, signal.SIGTERM),
        (kind, 123, KILL),
    ]
    assert _signals_sent(signals) == expected, (
        f"{description}: {_signals_sent(signals)}"
    )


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
        ("pid", 123, KILL),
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
