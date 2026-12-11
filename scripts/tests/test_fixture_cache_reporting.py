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
    """The owner hands the watcher its own PID and the written path."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    receipt_path = tmp_path / "receipt.json"

    with mock.patch("fixture_cache_reporting.subprocess.Popen") as popen:
        status = write_validated_receipt(evidence, receipt_path, 0, os.getpid())

    assert status == 0, "writing the receipt must succeed"
    popen.assert_called_once()
    argv = popen.call_args.args[0]
    assert argv[0] == sys.executable, (
        "the watcher must run under the validating interpreter"
    )
    assert "--parent-pid" in argv, "the watcher must be told which process to monitor"
    assert str(os.getpid()) in argv, "the watcher must monitor the owning make process"
    assert "--receipt" in argv, "the watcher must be told which receipt to remove"
    assert str(receipt_path) in argv, "the receipt path must reach the watcher"
    popen.return_value.poll.assert_called_once_with()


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
