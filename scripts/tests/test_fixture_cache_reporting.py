"""Tests for the fixture-cache reporting units.

The reporting boundary renders paths, failure headings and messages, Cargo's
captured output, and the one metrics record. The persistence and cleanup
effects these reports describe are covered by ``test_fixture_cache_effects``.
"""

import json
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the test builds a stand-in result.
import sys
import typing as typ
from pathlib import Path

from fixture_cache_effects import ValidationFailure
from fixture_cache_reporting import (
    METRICS_PREFIX,
    display_path,
    failing_command,
    report_cleanup_failure,
    report_receipt_write_failure,
    report_validation_failure,
    report_validation_success,
)
from fixture_cache_test_support import receipt_for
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


def test_a_typed_failure_reports_its_message(
    tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """An evidence failure is rendered without a command or Cargo output."""
    failure = ValidationFailure(tmp_path / "Cargo.toml", message="evidence changed")

    report_validation_failure(sys.stderr, tmp_path, failure)

    captured = capsys.readouterr().err
    assert "failed to validate fixture package cache" in captured, (
        "the failure must carry the shared heading"
    )
    assert "evidence changed" in captured, "the typed message must be reported"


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
