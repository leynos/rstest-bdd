"""Tests for the fixture-cache persistence, cleanup, and reporting units.

`persist_receipt` writes the evidence, `launch_cleanup` starts and awaits the
detached watcher, and the `report_*` units render the outcome. Each effect is
injected here, so no real watcher outlives the tests and the readiness timeout
is driven by a stepping clock rather than a wall-clock wait.
"""

import json
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the test builds a stand-in result.
import sys
import typing as typ
from pathlib import Path
from unittest import mock

from fixture_cache_receipt_io import load_receipt
from fixture_cache_reporting import (
    CLEANUP_READY_MARKER,
    METRICS_PREFIX,
    CleanupEffects,
    display_path,
    failing_command,
    launch_cleanup,
    persist_receipt,
    report_cleanup_failure,
    report_receipt_write_failure,
    report_validation_success,
)
from fixture_cache_test_support import SteppingClock, receipt_for
from fixture_lockfile_cargo import cargo_offline_fetch_command

if typ.TYPE_CHECKING:
    import pytest


def test_display_path_falls_back_to_the_absolute_path() -> None:
    """A manifest outside the root is named absolutely in reports."""
    outside = Path("/elsewhere/Cargo.toml")

    assert display_path(Path("/root"), outside) == str(outside), (
        "a manifest outside the root must be reported by its absolute path"
    )


def test_a_failure_without_argv_uses_the_manifest_fetch_command(
    tmp_path: Path,
) -> None:
    """A failed result without argv falls back to the validating fetch."""
    manifest = tmp_path / "Cargo.toml"
    result = subprocess.CompletedProcess(args=[], returncode=1, stdout="", stderr="")

    assert failing_command(result, manifest) == cargo_offline_fetch_command(manifest), (
        "a result without argv must fall back to the manifest's fetch command"
    )


def test_persisting_a_receipt_writes_the_evidence(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A successful write returns no error and round-trips the evidence."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"

    error = persist_receipt(evidence, receipt_path)

    assert error is None, "a writable receipt must not report an error"
    assert load_receipt(receipt_path) == evidence, (
        "the persisted receipt must carry the evidence it was given"
    )


def test_a_receipt_write_failure_is_returned(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A failed write is a typed value for the caller to report."""
    evidence = receipt_for(synthetic_repo, cargo_home)

    with mock.patch(
        "fixture_cache_reporting.write_receipt",
        side_effect=OSError("disk full"),
    ):
        error = persist_receipt(evidence, tmp_path / "receipt.json")

    assert isinstance(error, OSError), "a failed write must return its OSError"
    assert "disk full" in str(error), "the returned error must carry the cause"


def fake_watcher() -> mock.Mock:
    """Return a watcher whose ``poll`` reports a running child."""
    watcher = mock.Mock()
    watcher.poll.return_value = None
    return watcher


class RecordingLauncher:
    """A launcher that records its argv and answers a fake watcher."""

    def __init__(self, marker: str | None, watcher: mock.Mock) -> None:
        """Configure the marker to write and the watcher to answer."""
        self.marker = marker
        self.watcher = watcher
        self.argv: list[str] = []

    def __call__(self, argv: list[str], **_kwargs: object) -> mock.Mock:
        """Record the argv, write the marker, and answer the watcher."""
        self.argv = argv
        if self.marker is not None:
            ready = Path(argv[argv.index("--ready-path") + 1])
            ready.write_text(self.marker, encoding="utf-8")
        return self.watcher


def test_launch_cleanup_waits_for_the_complete_marker(tmp_path: Path) -> None:
    """The owner trusts only the exact acknowledgement marker."""
    receipt_path = tmp_path / "receipt.json"
    watcher = fake_watcher()
    launcher = RecordingLauncher(CLEANUP_READY_MARKER, watcher)

    ready = launch_cleanup(
        receipt_path,
        4242,
        CleanupEffects(
            launcher=launcher,
            clock=SteppingClock(),
            sleep=lambda _seconds: None,
        ),
    )

    assert ready, "the complete marker must acknowledge readiness"
    assert launcher.argv[0] == sys.executable, (
        "the watcher must run under the validating interpreter"
    )
    assert Path(launcher.argv[1]).name == "receipt_cleanup.py", (
        "the watcher must run the cleanup script"
    )
    assert launcher.argv[2:4] == ["--parent-pid", "4242"], (
        "the watcher must monitor the owning make process"
    )
    assert launcher.argv[4:6] == ["--receipt", str(receipt_path)], (
        "the receipt path must reach the watcher"
    )
    assert launcher.argv[6] == "--ready-path", "the watcher must acknowledge readiness"
    assert not Path(launcher.argv[7]).exists(), (
        "the acknowledgement must be consumed once it is observed"
    )


def test_launch_cleanup_rejects_an_incomplete_marker(tmp_path: Path) -> None:
    """An incomplete marker stays pending until the deadline, then fails."""
    receipt_path = tmp_path / "receipt.json"
    watcher = fake_watcher()
    launcher = RecordingLauncher("rea", watcher)

    ready = launch_cleanup(
        receipt_path,
        4242,
        CleanupEffects(
            launcher=launcher,
            clock=SteppingClock(),
            sleep=lambda _seconds: None,
        ),
    )

    assert not ready, "an incomplete marker must not acknowledge readiness"
    watcher.kill.assert_called_once_with()
    watcher.wait.assert_called_once_with()
    assert not ready_path_for(receipt_path).exists(), (
        "the abandoned acknowledgement must be removed"
    )


def test_launch_cleanup_rejects_an_exited_child(tmp_path: Path) -> None:
    """A child that exits before acknowledging fails without a kill."""
    receipt_path = tmp_path / "receipt.json"
    exited = mock.Mock()
    exited.poll.return_value = 1

    ready = launch_cleanup(
        receipt_path,
        4242,
        CleanupEffects(
            launcher=RecordingLauncher(None, exited),
            clock=SteppingClock(),
            sleep=lambda _seconds: None,
        ),
    )

    assert not ready, "an exited child must not acknowledge readiness"
    exited.kill.assert_not_called()


def test_launch_cleanup_reports_a_launcher_error(tmp_path: Path) -> None:
    """A launcher that cannot start returns failure rather than raising."""

    def failing_launcher(_argv: list[str], **_kwargs: object) -> mock.Mock:
        """Raise as a launcher that cannot start an interpreter."""
        raise OSError(2, "No such file or directory")

    ready = launch_cleanup(
        tmp_path / "receipt.json",
        4242,
        CleanupEffects(
            launcher=failing_launcher,
            clock=SteppingClock(),
            sleep=lambda _seconds: None,
        ),
    )

    assert not ready, "a failed launch must not report readiness"


def test_launch_cleanup_rejects_an_unusable_ready_path(tmp_path: Path) -> None:
    """A readiness path that cannot be cleared fails before launching."""
    receipt_path = tmp_path / "receipt.json"
    ready_path_for(receipt_path).mkdir()
    launcher = RecordingLauncher(None, fake_watcher())

    ready = launch_cleanup(
        receipt_path,
        4242,
        CleanupEffects(
            launcher=launcher,
            clock=SteppingClock(),
            sleep=lambda _seconds: None,
        ),
    )

    assert not ready, "an unusable readiness path must fail the launch"
    assert not launcher.argv, "the launcher must not run after a failed preparation"


def test_report_receipt_write_failure_names_the_error(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The write failure keeps the operating-system cause."""
    report_receipt_write_failure(OSError("disk full"))

    assert "could not be written" in capsys.readouterr().err, (
        "the failure must report the receipt write"
    )


def test_report_cleanup_failure_names_the_removal(
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failed cleanup tells the operator the receipt was removed."""
    report_cleanup_failure()

    assert "cleanup watcher could not start" in capsys.readouterr().err, (
        "the failure must explain the removed receipt"
    )


def test_report_validation_success_prints_the_metrics_record(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Success prints the count and the one metrics record."""
    evidence = receipt_for(synthetic_repo, cargo_home)

    report_validation_success(evidence, 7)

    captured = capsys.readouterr().out
    assert (
        f"validated fixture package cache for {len(evidence.manifests)}" in captured
    ), "the success report must name the validated manifest count"
    record = next(
        json.loads(line.removeprefix(METRICS_PREFIX))
        for line in captured.splitlines()
        if line.startswith(METRICS_PREFIX)
    )
    assert record["total"] == len(evidence.manifests), (
        "the metrics record must count every validated manifest"
    )
    assert record["elapsed_ms"] == 7, "the metrics record must carry the duration"


def ready_path_for(receipt_path: Path) -> Path:
    """Return the readiness path the cleanup launcher derives."""
    return receipt_path.with_name(f"{receipt_path.name}.ready")
