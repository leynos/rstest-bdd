"""Driver-route tests for the variant-admission cold-path validation.

The driver composes the steps; a stand-in runner files fixed reports and
results so the route order, the preparation runs and the refusal positions are
checked without starting a compiler or waiting out a deadline.
"""

import sys
import typing as typ
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import check_variant_admission_workflow as driver
import variant_admission_workflow_controls as controls
import variant_admission_workflow_judgements as judge
import variant_admission_workflow_step as step
from variant_admission_workflow_report import report_path

if typ.TYPE_CHECKING:
    import subprocess

    import pytest
    from variant_admission_workflow_report import CommandReport

from variant_admission_workflow_test_support import (
    PREPARATION_PASSED,
    a_passing_preparation,
    a_result,
    is_assertion_route,
    passing_lines,
    write_reports,
)

RECORD_CONTENT = '{"format":2,"key":"k","observed":{}}\n'
CORRUPT_CONTENT = '{"format":1,'


class _FakeProcess:
    """A running preparation the interrupt control can poll."""

    def poll(self) -> int | None:
        """Report that the preparation is still running."""
        return None

    def communicate(self) -> tuple[str, str]:
        """Return empty captured streams."""
        return "", ""


class _DriverFakeRunner:
    """A stand-in runner that records argv and files fixed reports."""

    def __init__(self, tmp_path: Path) -> None:
        """Record results under the isolated root *tmp_path*."""
        self.target_dir = tmp_path
        self.seen: list[list[str]] = []
        self.prepared = 0
        self.starts = 0
        self.interrupted = False

    def _record_path(self) -> Path:
        """Return the record path the real preparation publishes."""
        return self.target_dir / "tmp" / ".variant-admission-record.json"

    def _config_path(self) -> Path:
        """Return the scratch Cargo configuration the controls write."""
        return self.target_dir / "tmp" / ".cargo" / "config.toml"

    def _state(self) -> str:
        """Return the record state the controls have arranged."""
        record = self._record_path()
        if not record.exists():
            return "missing"
        if record.read_text("utf-8") == CORRUPT_CONTENT:
            return "corrupt"
        config = self._config_path()
        if config.exists() and "jobs = 1" in config.read_text("utf-8"):
            return "stale"
        return "current"

    def step(
        self,
        argv: list[str],
        *,
        env_overrides: dict[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        """Record *argv* and return a fixed result for the route it names."""
        del env_overrides
        self.seen.append(argv)
        if argv == step.preparation_argv():
            return self._preparation_result()
        if is_assertion_route(argv) or is_unfiltered_route(argv):
            return self._reader_result(argv)
        return a_result()

    def _preparation_result(self) -> subprocess.CompletedProcess[str]:
        """Return the result for the next preparation run."""
        self.prepared += 1
        config = self._config_path()
        if config.exists() and "this is not" in config.read_text("utf-8"):
            # Step 13 plants an unparsable configuration; the preparation fails
            # after discarding the record and records no command.
            self._record_path().unlink(missing_ok=True)
            return a_result(returncode=101, stderr="the key probe failed")
        if self.prepared == 1:
            write_reports(self.target_dir, a_passing_preparation())
            record = self._record_path()
            record.parent.mkdir(parents=True, exist_ok=True)
            record.write_text(RECORD_CONTENT, encoding="utf-8")
        return a_result(stdout=PREPARATION_PASSED)

    def _reader_result(self, argv: list[str]) -> subprocess.CompletedProcess[str]:
        """Return the reader result for the current record and route."""
        if self.prepared == 0 or self._state() != "current":
            return a_result(returncode=101, stderr=f"run `{step.FOCUSED_REMEDY}`")
        names = step.ASSERTION_CASES
        if is_unfiltered_route(argv):
            names = (*names, step.PREPARATION_CASE)
        return a_result(stdout=passing_lines(names))

    def start(
        self, argv: list[str], *, log_path: Path | None = None
    ) -> subprocess.Popen[str]:
        """Simulate starting the preparation for the interrupt controls."""
        self.seen.append(argv)
        self.starts += 1
        if log_path is not None:
            log_path.parent.mkdir(parents=True, exist_ok=True)
            log_path.write_text("the stand-in blocks\n", encoding="utf-8")
        # The real preparation discards the record before probing the key; the
        # stand-in compiler then acknowledges the call the control awaits.
        self._record_path().unlink(missing_ok=True)
        if self.starts == 1:
            ack = self.target_dir / "tmp" / ".variant-admission-stand-in.ack"
            ack.write_text(
                "-vV\npid=999999999\npgid=999999999\nsid=1\n", encoding="utf-8"
            )
        else:
            ack = self.target_dir / "tmp" / ".variant-admission-compile-stand-in.ack"
            ack.write_text(
                "--crate-name variant_fixture --crate-type lib\n"
                "pid=999999998\npgid=1\nsid=1\n",
                encoding="utf-8",
            )
            path = report_path(self.target_dir)
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("a", encoding="utf-8") as handle:
                handle.write(
                    "variant-admission-command: step=prepare-None verb=build "
                    "phase=started\n"
                )
        return typ.cast("subprocess.Popen[str]", _FakeProcess())

    def interrupt(self, process: subprocess.Popen[str]) -> None:
        """Simulate terminating and reaping the started preparation."""
        self.interrupted = process is not None

    def reports(self) -> list[CommandReport]:
        """Return the reports currently written under the target root."""
        path = report_path(self.target_dir)
        return (
            judge.parse_report_lines(path.read_text("utf-8")) if path.exists() else []
        )

    def note(self, message: str) -> None:
        """Discard a progress line the real runner would print."""
        del message


def is_unfiltered_route(argv: list[str]) -> bool:
    """Return whether *argv* is one of the whole-binary routes."""
    return argv in (
        step.unfiltered_nextest_argv(),
        step.unfiltered_plain_cargo_argv(),
    )


def test_the_driver_runs_every_route_and_requires_clean_refusals(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The driver asks for nextest, plain Cargo and the focused preparation."""
    fake = _DriverFakeRunner(tmp_path)
    runner = typ.cast("driver.Runner", fake)
    monkeypatch.setattr(controls, "terminate_recorded", lambda _record: True)
    driver.run_workflow(runner)
    assert fake.seen[0] == step.nextest_run_argv(), (
        "the first step must be nextest-only"
    )
    assert fake.seen[1] == step.plain_cargo_argv(), (
        "the second step must be plain Cargo"
    )
    assert fake.seen[2] == step.unfiltered_nextest_argv(), (
        "the third step must run the whole binary under default nextest"
    )
    assert fake.seen[3] == step.unfiltered_plain_cargo_argv(), (
        "the fourth step must run the whole binary under plain Cargo"
    )
    assert fake.seen[4] == step.preparation_argv(), "the fifth step must be preparation"
    assert fake.seen.count(step.unfiltered_nextest_argv()) == 2, (
        "the whole-binary nextest route must run cold and warm"
    )
    assert fake.seen.count(step.unfiltered_plain_cargo_argv()) == 2, (
        "the whole-binary plain Cargo route must run cold and warm"
    )
    assert fake.seen.count(step.preparation_argv()) == 5, (
        "preparation must run for the warm-up, the reuse check, the "
        "failed-probe control, the probe-interrupt control and the "
        "fixture-command-interrupt control"
    )
    assert fake.interrupted, "the interrupt controls must terminate their preparation"
    assert fake.starts == 2, "both interruption controls must start a preparation"


def test_the_driver_keeps_its_target_root_when_a_process_cannot_be_stopped(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """An unconfirmed termination must not delete the tree it may write to."""
    removed: list[Path] = []

    def rmtree(path: Path, *, ignore_errors: bool = False) -> None:
        """Record a removal attempt instead of deleting anything."""
        del ignore_errors
        removed.append(path)

    def run_workflow(runner: object) -> None:
        """Fail the way an unconfirmed termination does."""
        del runner
        msg = "the stand-in compiler's `-vV` probe process survived interruption"
        raise driver.UnknownTerminationError(msg)

    isolated = tmp_path / "isolated"
    isolated.mkdir()
    monkeypatch.setattr(driver, "run_workflow", run_workflow)
    monkeypatch.setattr(driver.shutil, "rmtree", rmtree)
    monkeypatch.setattr(driver.tempfile, "mkdtemp", lambda **kwargs: str(isolated))
    assert driver.main([]) == 1, "an unconfirmed termination must fail the check"
    assert not removed, "the target root must not be removed while a process may run"
    assert isolated.is_dir(), "the isolated root must be kept for inspection"
