"""Failure-path tests for the interrupted-preparation controls.

The controls start a real preparation, so their success path is exercised by
``check_variant_admission_workflow``. These cases drive the controls with a
stand-in runner that starts no process: they prove that a control whose
assertion fails after the acknowledgement still terminates the started process
and the recorded stand-in before restoring the files it seeded, and that
``Runner.interrupt`` returns promptly when termination cannot be confirmed.
"""

import subprocess  # ruff: ignore[suspicious-subprocess-import] - constructs results only.
import sys
import time
import typing as typ
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

if typ.TYPE_CHECKING:
    from variant_admission_workflow_report import CommandReport

import check_variant_admission_workflow as driver
import prepared_fixture_tree as tree
import variant_admission_workflow_controls as controls
import variant_admission_workflow_interrupt as interrupt
import variant_admission_workflow_judgements as judge
import variant_admission_workflow_standin as standin
import variant_admission_workflow_step as step

RECORD_CONTENT = '{"format":2,"key":"k","observed":{}}\n'


class _FakeProcess:
    """A started preparation that is still running until interrupted."""

    def __init__(self) -> None:
        """Start with the preparation running."""
        self.running = True

    def poll(self) -> int | None:
        """Report whether the preparation has been stopped."""
        return None if self.running else 0


class _ControlRunner:
    """A runner driving one interruption control with scripted stand-in state."""

    def __init__(
        self,
        target_dir: Path,
        *,
        ack_name: str,
        ack_text: str,
        leave_record: bool = False,
    ) -> None:
        """Bind the runner to *target_dir* and the stand-in state to write."""
        self.target_dir = target_dir
        self._ack_name = ack_name
        self._ack_text = ack_text
        self._leave_record = leave_record
        self.record = target_dir / "tmp" / ".variant-admission-record.json"
        self.interrupted = False
        self.started = False
        self.steps: list[list[str]] = []
        self.reports_list: list[CommandReport] = []

    def start(
        self, argv: list[str], *, log_path: Path | None = None
    ) -> subprocess.Popen[str]:
        """Seed the stand-in record and return a running process."""
        del argv
        self.started = True
        if log_path is not None:
            log_path.parent.mkdir(parents=True, exist_ok=True)
            log_path.write_text("the stand-in blocks\n", encoding="utf-8")
        scratch = self.record.parent
        if not self._leave_record:
            self.record.unlink(missing_ok=True)
        (scratch / self._ack_name).write_text(self._ack_text, encoding="utf-8")
        return typ.cast("subprocess.Popen[str]", _FakeProcess())

    def interrupt(self, process: subprocess.Popen[str]) -> None:
        """Mark the preparation as terminated."""
        del process
        self.interrupted = True

    def step(
        self,
        argv: list[str],
        *,
        env_overrides: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """Refuse every reader step, since no record is current."""
        del env_overrides
        self.steps.append(argv)
        return subprocess.CompletedProcess(
            argv,
            returncode=101,
            stdout="",
            stderr=f"run `{step.FOCUSED_REMEDY}` first",
        )

    def reports(self) -> list[CommandReport]:
        """Return the reports seeded for this control."""
        return list(self.reports_list)

    def note(self, message: str) -> None:
        """Discard a progress line the real runner would print."""
        del message


def _seed_record(target_dir: Path) -> Path:
    """Write the record the controls read and restore."""
    record = target_dir / "tmp" / ".variant-admission-record.json"
    record.parent.mkdir(parents=True, exist_ok=True)
    record.write_text(RECORD_CONTENT, encoding="utf-8")
    return record


def test_a_control_that_fails_after_acknowledgement_still_stops_the_process(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A failed invalidation assertion must not leave the preparation running."""
    _seed_record(tmp_path)
    ack = "-vV\npid=999999999\npgid=999999999\nsid=999999999\n"
    runner = _ControlRunner(
        tmp_path,
        ack_name=standin.STAND_IN_ACK_NAME,
        ack_text=ack,
        leave_record=True,
    )
    monkeypatch.setattr(controls, "terminate_recorded", lambda _record: True)
    with pytest.raises(judge.StepFailureError) as caught:
        interrupt._require_interrupted_preparation_leaves_no_record(
            typ.cast("driver.Runner", runner)
        )
    message = str(caught.value)
    assert "not invalidated" in message, f"the failure must name the cause: {message}"
    assert runner.interrupted, (
        "the started preparation must be interrupted even when the assertion fails"
    )
    assert (tmp_path / "tmp" / ".variant-admission-record.json").read_text(
        encoding="utf-8"
    ) == RECORD_CONTENT, "the seeded record must be restored after the failure"
    assert not (tmp_path / "tmp" / ".cargo" / "config.toml").exists(), (
        "the scratch configuration must be removed"
    )


def test_a_control_that_meets_an_unexpected_invocation_stops_everything(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An acknowledgement naming another invocation fails and still cleans up."""
    monkeypatch.setattr(controls, "ACK_TIMEOUT_SECONDS", 0.05)
    monkeypatch.setattr(controls, "ACK_POLL_SECONDS", 0.01)
    monkeypatch.setattr(controls, "terminate_recorded", lambda _record: True)
    _seed_record(tmp_path)
    runner = _ControlRunner(
        tmp_path,
        ack_name=standin.STAND_IN_ACK_NAME,
        ack_text="--version\npid=999999999\npgid=999999999\nsid=999999999\n",
    )
    with pytest.raises(judge.StepFailureError) as caught:
        interrupt._require_interrupted_preparation_leaves_no_record(
            typ.cast("driver.Runner", runner)
        )
    message = str(caught.value)
    assert "no `-vV` probe" in message, (
        f"the failure must name the bound/call: {message}"
    )
    assert runner.interrupted, "a mismatched invocation must still stop the process"


def test_a_failed_stop_still_attempts_the_stand_in_termination(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A preparation that will not stop must not skip the stand-in check."""
    stopped: list[str] = []

    class _RefusingRunner:
        """A runner whose preparation interrupt raises after a survivor."""

        def interrupt(self, process: subprocess.Popen[str]) -> None:
            """Record the attempt and raise as a surviving tree would."""
            del process
            stopped.append("preparation")
            msg = "process group 7 still has a member"
            raise tree.TreeSurvivedError(msg)

    def terminate_recorded(record: standin.StandInRecord) -> bool:
        """Record that the stand-in was checked and report it gone."""
        stopped.append(f"stand-in {record.pid}")
        return True

    monkeypatch.setattr(controls, "terminate_recorded", terminate_recorded)
    with pytest.raises(tree.TreeSurvivedError):
        controls.stop_failed_control(
            typ.cast("driver.Runner", _RefusingRunner()),
            typ.cast("subprocess.Popen[str]", _FakeProcess()),
            standin.StandInRecord("-vV", 4242, 4242, 1),
            "`-vV` probe",
        )
    assert stopped == ["preparation", "stand-in 4242"], (
        f"both terminations must be attempted: {stopped}"
    )


def test_a_reaped_leader_with_a_surviving_group_is_probed_and_kept(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An exited Make leader's group must still be checked before deletion.

    Once the leader has been reaped its group id may be reused, so the check
    only probes the group and reports a member that remains; the driver keeps
    the target root when it does.
    """
    removed: list[Path] = []
    probed: list[subprocess.Popen[str]] = []
    reaped = _FakeProcess()
    reaped.running = False

    def rmtree(path: Path, *, ignore_errors: bool = False) -> None:
        """Record a removal attempt instead of deleting anything."""
        del ignore_errors
        removed.append(path)

    def terminate_tree(process: subprocess.Popen[str]) -> None:
        """Probe only the reaped leader's group, and report it still populated."""
        probed.append(process)
        msg = "process group 7 still has a member; the group cannot be signalled"
        raise tree.TreeSurvivedError(msg)

    def run_workflow(runner: object) -> None:
        """Stop the reaped control's tree the way the driver's cleanup does."""
        del runner
        controls.stop_tree(
            typ.cast("driver.Runner", object()),
            typ.cast("subprocess.Popen[str]", reaped),
        )

    isolated = tmp_path / "isolated"
    isolated.mkdir()
    monkeypatch.setattr(controls, "terminate_tree", terminate_tree)
    monkeypatch.setattr(driver, "run_workflow", run_workflow)
    monkeypatch.setattr(driver.shutil, "rmtree", rmtree)
    monkeypatch.setattr(driver.tempfile, "mkdtemp", lambda **kwargs: str(isolated))
    assert driver.main([]) == 1, "a surviving group must fail the check"
    assert probed == [reaped], "the reaped leader's group must be probed anyway"
    assert not removed, "the target root must not be removed while a member remains"
    assert isolated.is_dir(), "the isolated root must be kept for inspection"


def test_a_surviving_stand_in_is_not_suppressed_and_keeps_its_files_restored(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A stand-in that outlives SIGKILL fails the control and restores files."""
    record = _seed_record(tmp_path)
    config = tmp_path / "tmp" / ".cargo" / "config.toml"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text("[build]\n", encoding="utf-8")
    ack = tmp_path / "tmp" / standin.STAND_IN_ACK_NAME
    ack.write_text("-vV\n", encoding="utf-8")
    script = tmp_path / "tmp" / standin.STAND_IN_SCRIPT_NAME
    script.write_text("#!/bin/sh\n", encoding="utf-8")
    monkeypatch.setattr(controls, "terminate_recorded", lambda record: False)
    runner = _ControlRunner(
        tmp_path,
        ack_name=standin.STAND_IN_ACK_NAME,
        ack_text="-vV\npid=999999999\npgid=999999999\nsid=1\n",
    )
    control = controls.StandInControl(
        record,
        record.read_bytes(),
        config,
        ack,
        script,
        0,
        tmp_path / "log",
        typ.cast("subprocess.Popen[str]", _FakeProcess()),
        "`-vV` probe",
    )
    with pytest.raises(controls.UnknownTerminationError):
        controls.finish_control(
            typ.cast("driver.Runner", runner),
            control,
            standin.StandInRecord("-vV", 4242, 4242, 1),
        )
    assert not config.exists(), "the seeded config must be removed"
    assert not ack.exists(), "the seeded acknowledgement must be removed"
    assert not script.exists(), "the seeded stand-in script must be removed"


def test_an_unconfirmed_termination_does_not_wait_for_the_process(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """``Runner.interrupt`` abandons a survivor rather than waiting forever."""
    survivors: list[typ.Any] = []

    class _Pipe:
        """A recordable stream stand-in that flags its own close."""

        def __init__(self) -> None:
            """Start open."""
            self.closed = False

        def close(self) -> None:
            """Record that the stream was closed."""
            self.closed = True

    class _Survivor:
        """A process stand-in whose wait records that it was called."""

        pid = 424242

        def __init__(self) -> None:
            """Start with open pipes and an unwaited process."""
            self.stdout = _Pipe()
            self.stderr = _Pipe()
            self.waited = False

        def wait(self) -> int:
            """Record the wait and report success."""
            self.waited = True
            return 0

    survivor = _Survivor()

    def terminate_tree(process: subprocess.Popen[str]) -> None:
        """Refuse to confirm the tree empty."""
        survivors.append(process)
        msg = f"process group {process.pid} still has a member"
        raise tree.TreeSurvivedError(msg)

    monkeypatch.setattr(driver, "terminate_tree", terminate_tree)
    started = time.monotonic()
    with pytest.raises(tree.TreeSurvivedError):
        driver.Runner.interrupt(typ.cast("subprocess.Popen[str]", survivor))
    elapsed = time.monotonic() - started
    assert elapsed < 5.0, f"interrupt waited {elapsed:.1f} s after an unconfirmed kill"
    assert not survivor.waited, "a surviving process must not be waited for"
    assert survivor.stdout.closed, "the survivor's pipes must be released"
    assert survivors, "termination must have been attempted"
