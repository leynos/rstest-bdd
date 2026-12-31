"""Unit tests for the interrupted-preparation acknowledgement wait.

The wait is the one bound the interrupt control relies on: it must succeed as
soon as the stand-in writes its acknowledgement, report a preparation that
exited without acknowledging, and report a bound that expired with the tail of
the preparation's log. Each case drives the wait with a stand-in process and a
small bound, so none spawns a compiler or waits out a real timeout.
"""

import sys
import types
import typing as typ
from pathlib import Path

import pytest

if typ.TYPE_CHECKING:
    import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_records as records
import variant_admission_workflow_step as step
from variant_admission_workflow_judgements import StepFailureError


def _as_process(returncode: int | None) -> subprocess.Popen[str]:
    """Return a process-shaped object that reports *returncode*."""
    return typ.cast(
        "subprocess.Popen[str]",
        types.SimpleNamespace(returncode=returncode, poll=lambda: returncode),
    )


def test_the_default_bound_covers_the_whole_preparation_step() -> None:
    """A slow outer build must not expire the acknowledgement wait early."""
    assert records.ACK_TIMEOUT_SECONDS == step.PREPARATION_TIMEOUT_SECONDS, (
        "the acknowledgement bound must cover the preparation step's whole "
        f"allowance, got {records.ACK_TIMEOUT_SECONDS} against "
        f"{step.PREPARATION_TIMEOUT_SECONDS}"
    )


def test_an_acknowledgement_returns_immediately(tmp_path: Path) -> None:
    """An acknowledgement file written before the wait ends it at once."""
    ack = tmp_path / "ack"
    ack.write_text("-vV\n", encoding="utf-8")
    records._await_acknowledgement(ack, _as_process(None), tmp_path / "log", bound=5.0)


def test_an_exit_before_acknowledgement_names_the_status_and_output(
    tmp_path: Path,
) -> None:
    """A preparation that exited without acknowledging reports its status."""
    log = tmp_path / "log"
    log.write_text("error: the key probe failed\n", encoding="utf-8")
    with pytest.raises(StepFailureError) as caught:
        records._await_acknowledgement(
            tmp_path / "ack", _as_process(101), log, bound=5.0
        )
    message = str(caught.value)
    assert "rc=101" in message, f"the exit status must be named, got {message!r}"
    assert "the key probe failed" in message, (
        f"the captured output must be quoted, got {message!r}"
    )


def test_an_expired_bound_names_it_and_quotes_the_log(tmp_path: Path) -> None:
    """A still-running preparation that never acknowledges fails on the bound."""
    log = tmp_path / "log"
    log.write_text("waiting for a compile slot\n", encoding="utf-8")
    with pytest.raises(StepFailureError) as caught:
        records._await_acknowledgement(
            tmp_path / "ack", _as_process(None), log, bound=0.05
        )
    message = str(caught.value)
    assert "0.05 s bound" in message, f"the bound must be named, got {message!r}"
    assert "waiting for a compile slot" in message, (
        f"the log tail must be quoted, got {message!r}"
    )
