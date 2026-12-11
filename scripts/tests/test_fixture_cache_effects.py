"""Tests for receipt persistence and the cleanup watcher launch.

`persist_receipt` writes the evidence and `launch_cleanup` starts and awaits
the detached watcher. Each effect is injected here, so no real watcher outlives
the tests and the readiness timeout is driven by a stepping clock rather than
a wall-clock wait.
"""

import sys
import typing as typ
from pathlib import Path
from unittest import mock

from fixture_cache_effects import (
    CleanupEffects,
    launch_cleanup,
    persist_receipt,
    unlink_receipt,
)
from fixture_cache_ready import CLEANUP_READY_MARKER
from fixture_cache_receipt_io import load_receipt
from fixture_cache_test_support import SteppingClock, receipt_for

if typ.TYPE_CHECKING:
    import collections.abc as cabc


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
        "fixture_cache_effects.write_receipt",
        side_effect=OSError("disk full"),
    ):
        error = persist_receipt(evidence, tmp_path / "receipt.json")

    assert isinstance(error, OSError), "a failed write must return its OSError"
    assert "disk full" in str(error), "the returned error must carry the cause"


def test_unlinking_an_absent_receipt_is_a_no_op(tmp_path: Path) -> None:
    """A successful make's own cleanup must not raise."""
    receipt = tmp_path / "receipt.json"

    unlink_receipt(receipt)

    assert not receipt.exists(), "unlinking an absent receipt must not raise"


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


def effects_for(launcher: cabc.Callable[..., mock.Mock]) -> CleanupEffects:
    """Return cleanup effects with a fake launcher and a stepping clock."""
    return CleanupEffects(
        launcher=launcher,
        clock=SteppingClock(),
        sleep=lambda _seconds: None,
    )


def ready_path_for(receipt_path: Path) -> Path:
    """Return the readiness path the cleanup launcher derives."""
    return receipt_path.with_name(f"{receipt_path.name}.ready")


def test_launch_cleanup_waits_for_the_complete_marker(tmp_path: Path) -> None:
    """The owner trusts only the exact acknowledgement marker."""
    receipt_path = tmp_path / "receipt.json"
    watcher = fake_watcher()
    launcher = RecordingLauncher(CLEANUP_READY_MARKER, watcher)

    ready = launch_cleanup(receipt_path, 4242, effects_for(launcher))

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

    ready = launch_cleanup(receipt_path, 4242, effects_for(launcher))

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
        effects_for(RecordingLauncher(None, exited)),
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
        effects_for(failing_launcher),
    )

    assert not ready, "a failed launch must not report readiness"


def test_launch_cleanup_rejects_an_unusable_ready_path(tmp_path: Path) -> None:
    """A readiness path that cannot be cleared fails before launching."""
    receipt_path = tmp_path / "receipt.json"
    ready_path_for(receipt_path).mkdir()
    launcher = RecordingLauncher(None, fake_watcher())

    ready = launch_cleanup(receipt_path, 4242, effects_for(launcher))

    assert not ready, "an unusable readiness path must fail the launch"
    assert not launcher.argv, "the launcher must not run after a failed preparation"


def test_the_effects_use_the_production_defaults() -> None:
    """The production bundle names the launcher, clock, and sleep."""
    effects = CleanupEffects()

    assert callable(effects.launcher), "the launcher must be callable"
    assert callable(effects.clock), "the clock must be callable"
    assert callable(effects.sleep), "the sleep must be callable"
