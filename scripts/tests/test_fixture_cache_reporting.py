"""Tests for the fixture-cache reporting and cleanup launch.

`write_validated_receipt` is the boundary between the validation result and the
cleanup watcher: it writes the receipt, starts the detached watcher when an
invocation PID is supplied, and reports the one metrics record. These tests
drive its subprocess boundary with a mock so no real watcher outlives them, and
cover the report wording for a watcher that cannot start.
"""

import os
import sys
import typing as typ
from pathlib import Path
from unittest import mock

import fixture_cache_reporting
from fixture_cache_reporting import display_path, write_validated_receipt
from fixture_cache_test_support import receipt_for

if typ.TYPE_CHECKING:
    import pytest


def test_display_path_falls_back_to_the_absolute_path() -> None:
    """A manifest outside the root is named absolutely in reports."""
    outside = Path("/elsewhere/Cargo.toml")

    assert display_path(Path("/root"), outside) == str(outside), (
        "a manifest outside the root must be reported by its absolute path"
    )


def test_writing_a_receipt_starts_the_cleanup_watcher(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """The owner hands the watcher its PID and waits for its acknowledgement."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"
    watcher = mock.Mock()

    def acknowledge(argv: list[str], **_kwargs: object) -> mock.Mock:
        """Create the readiness file on the first poll of the wait loop."""
        ready = Path(argv[argv.index("--ready-path") + 1])

        def poll() -> None:
            """Write the acknowledgement the child would publish."""
            ready.write_text("ready\n", encoding="utf-8")

        watcher.poll.side_effect = poll
        return watcher

    with (
        mock.patch(
            "fixture_cache_reporting.subprocess.Popen", side_effect=acknowledge
        ) as popen,
        mock.patch.object(fixture_cache_reporting, "CLEANUP_READY_POLL_SECONDS", 0),
    ):
        status = write_validated_receipt(evidence, receipt_path, 0, os.getpid())

    assert status == 0, "writing the receipt must succeed"
    popen.assert_called_once()
    argv = popen.call_args.args[0]
    assert argv[0] == sys.executable, (
        "the watcher must run under the validating interpreter"
    )
    assert argv[1].endswith("receipt_cleanup.py"), (
        "the watcher must run the cleanup script"
    )
    assert argv[2:4] == ["--parent-pid", str(os.getpid())], (
        "the watcher must monitor the owning make process"
    )
    assert argv[4:6] == ["--receipt", str(receipt_path)], (
        "the receipt path must reach the watcher"
    )
    assert argv[6] == "--ready-path", "the watcher must acknowledge readiness"
    assert not Path(argv[7]).exists(), (
        "the acknowledgement must be consumed once it is observed"
    )
    watcher.poll.assert_called()


def test_a_watcher_that_exits_before_acknowledging_is_reported(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """An interpreter that starts but exits before the wait loop fails closed."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"
    exited = mock.Mock()
    exited.poll.return_value = 1

    with mock.patch("fixture_cache_reporting.subprocess.Popen", return_value=exited):
        status = write_validated_receipt(evidence, receipt_path, 0, 4242)

    assert status == 1, "a watcher that never acknowledged must fail closed"
    assert not receipt_path.exists(), "the receipt must not outlive its failed cleanup"
    assert "cleanup watcher could not start" in capsys.readouterr().err, (
        "the failure must be reported so the missing cleanup is observable"
    )
    exited.kill.assert_not_called()


def test_a_watcher_that_never_acknowledges_is_killed(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A child that stays alive without acknowledging is not trusted."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"
    silent = mock.Mock()
    silent.poll.return_value = None

    with (
        mock.patch("fixture_cache_reporting.subprocess.Popen", return_value=silent),
        mock.patch.object(fixture_cache_reporting, "CLEANUP_READY_TIMEOUT_SECONDS", 0),
    ):
        status = write_validated_receipt(evidence, receipt_path, 0, 4242)

    assert status == 1, "an unacknowledged watcher must fail closed"
    assert not receipt_path.exists(), "the receipt must not outlive its failed cleanup"
    silent.kill.assert_called_once_with()
    silent.wait.assert_called_once_with()
    assert "cleanup watcher could not start" in capsys.readouterr().err, (
        "the failure must be reported so the missing cleanup is observable"
    )


def test_a_watcher_that_cannot_start_is_reported(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failed watcher start is a report, not a validation failure."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"

    with mock.patch(
        "fixture_cache_reporting.subprocess.Popen",
        side_effect=OSError("no exec"),
    ):
        status = write_validated_receipt(evidence, receipt_path, 0, 4242)

    assert status == 1, "a receipt without a cleanup watcher must fail closed"
    assert not receipt_path.exists(), (
        "the receipt must be removed when cleanup cannot be established"
    )
    assert "cleanup watcher could not start" in capsys.readouterr().err, (
        "the failure must be reported so the missing cleanup is observable"
    )
