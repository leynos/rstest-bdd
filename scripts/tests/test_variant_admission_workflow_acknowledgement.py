"""Unit tests for the interrupted-preparation acknowledgement wait.

The wait is the one bound the interrupt controls rely on: it must succeed as
soon as the stand-in writes its acknowledgement, report a preparation that
exited without acknowledging, and report a bound that expired with the tail of
the preparation's log. It also recognises the probe and compile invocations
that select the two controls. Each case drives the wait with a stand-in
process and a small bound, so none spawns a compiler or waits out a real
timeout.
"""

import sys
import types
import typing as typ
from pathlib import Path

import pytest

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import variant_admission_workflow_controls as controls
import variant_admission_workflow_standin as standin
import variant_admission_workflow_step as step
from variant_admission_workflow_judgements import StepFailureError


def _as_process(returncode: int | None) -> subprocess.Popen[str]:
    """Return a process-shaped object that reports *returncode*."""
    return typ.cast(
        "subprocess.Popen[str]",
        types.SimpleNamespace(returncode=returncode, poll=lambda: returncode),
    )


def _probe_record_text() -> str:
    """Return a complete probe-stand-in record naming ``-vV``."""
    return "-vV\npid=1234\npgid=1234\nsid=5678\n"


def _probe_wait(ack: Path) -> controls.StandInWait:
    """Return the probe wait for *ack*."""
    return controls.StandInWait(ack, standin.is_probe_record, "`-vV` probe")


def test_the_default_bound_covers_the_whole_preparation_step() -> None:
    """A slow outer build must not expire the acknowledgement wait early."""
    assert controls.ACK_TIMEOUT_SECONDS == step.PREPARATION_TIMEOUT_SECONDS, (
        "the acknowledgement bound must cover the preparation step's whole "
        f"allowance, got {controls.ACK_TIMEOUT_SECONDS} against "
        f"{step.PREPARATION_TIMEOUT_SECONDS}"
    )


def test_an_acknowledgement_returns_immediately(tmp_path: Path) -> None:
    """An acknowledgement file written before the wait ends it at once."""
    ack = tmp_path / "ack"
    ack.write_text(_probe_record_text(), encoding="utf-8")
    record = controls.await_stand_in(
        _probe_wait(ack), _as_process(None), tmp_path / "log", bound=5.0
    )
    assert record.pid == 1234, f"the record must be returned: {record!r}"


def test_a_partial_record_does_not_satisfy_the_wait(tmp_path: Path) -> None:
    """An incomplete record is skipped rather than read as an acknowledgement."""
    ack = tmp_path / "ack"
    ack.write_text("-vV\n", encoding="utf-8")
    with pytest.raises(StepFailureError) as caught:
        controls.await_stand_in(
            _probe_wait(ack), _as_process(101), tmp_path / "log", bound=0.05
        )
    message = str(caught.value)
    assert "rc=101" in message, f"the exit status must be named, got {message!r}"


def test_an_exit_before_acknowledgement_names_the_status_and_output(
    tmp_path: Path,
) -> None:
    """A preparation that exited without acknowledging reports its status."""
    log = tmp_path / "log"
    log.write_text("error: the key probe failed\n", encoding="utf-8")
    with pytest.raises(StepFailureError) as caught:
        controls.await_stand_in(
            _probe_wait(tmp_path / "ack"),
            _as_process(101),
            log,
            bound=5.0,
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
        controls.await_stand_in(
            _probe_wait(tmp_path / "ack"), _as_process(None), log, bound=0.05
        )
    message = str(caught.value)
    assert "0.05 s bound" in message, f"the bound must be named, got {message!r}"
    assert "waiting for a compile slot" in message, (
        f"the log tail must be quoted, got {message!r}"
    )


@pytest.mark.parametrize(
    "write_ack",
    [
        pytest.param(lambda ack: ack.unlink(), id="missing"),
        pytest.param(lambda ack: ack.write_text("", encoding="utf-8"), id="empty"),
        pytest.param(
            lambda ack: ack.write_text("-vV\npid=12\nsid=9\n", encoding="utf-8"),
            id="no-pgid",
        ),
        pytest.param(
            lambda ack: ack.write_text("-vV\npgid=12\nsid=9\n", encoding="utf-8"),
            id="no-pid",
        ),
        pytest.param(
            lambda ack: ack.write_text("-vV\npid=12\npgid=12\n", encoding="utf-8"),
            id="no-sid",
        ),
    ],
)
def test_an_incomplete_record_cannot_satisfy_the_probe_wait(
    tmp_path: Path,
    write_ack: cabc.Callable[[Path], object],
) -> None:
    """A missing or partial record is never read as an acknowledgement."""
    ack = tmp_path / "ack"
    ack.write_text(_probe_record_text(), encoding="utf-8")
    write_ack(ack)
    assert standin.try_read_record(ack) is None, (
        "a partial record must not be readable as a stand-in identity"
    )
    with pytest.raises(StepFailureError) as caught:
        controls.await_stand_in(
            _probe_wait(ack), _as_process(101), tmp_path / "log", bound=0.05
        )
    message = str(caught.value)
    assert "rc=101" in message, f"the exit status must be named, got {message!r}"


def test_a_compile_record_is_not_mistaken_for_a_probe_record() -> None:
    """Only a invocation naming ``-vV`` satisfies the probe matcher."""
    ack_compile = standin.StandInRecord(
        "--crate-name variant_fixture --crate-type lib", 7, 7, 9
    )
    ack_probe = standin.StandInRecord("-vV", 8, 8, 9)
    assert not standin.is_probe_record(ack_compile), (
        "a fixture compilation must not satisfy the probe matcher"
    )
    assert standin.is_probe_record(ack_probe), "a -vV invocation is a probe"
    assert not standin.is_compile_record(ack_probe), (
        "a -vV probe must not satisfy the compile matcher"
    )
    assert standin.is_compile_record(ack_compile), (
        "a fixture compilation must satisfy the compile matcher"
    )
