#!/usr/bin/env python3
"""Render the fixture-cache validation's progress, failures, and metrics.

This module owns the reporting boundary: paths in reports, failure headings
and Cargo output, the typed failure renderer, and the one metrics record. The
process and persistence effects live in ``fixture_cache_effects.py``; the
owner and setup orchestration decide when to report.
"""

import json
import sys
import typing as typ

from fixture_cache_receipt import RECEIPT_SCHEMA_VERSION, CacheReceipt
from fixture_lockfile_cargo import cargo_offline_fetch_command

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc
    import subprocess
    from pathlib import Path

    from fixture_cache_effects import ValidationFailure

#: Prefix of the one machine-readable validation record a run emits.
METRICS_PREFIX = "fixture-cache-validation-metrics: "


def display_path(root: Path, manifest: Path) -> str:
    """Return *manifest* relative to *root* when possible, for reports."""
    try:
        return manifest.relative_to(root).as_posix()
    except ValueError:
        return str(manifest)


def report(stream: typ.TextIO, message: str) -> None:
    """Write one progress or failure line to *stream*."""
    print(message, file=stream, flush=True)


def _is_string_argv(argv: object) -> bool:
    """Return whether *argv* is a non-empty command whose parts are strings."""
    if not isinstance(argv, list) or not argv:
        return False
    return all(isinstance(item, str) for item in argv)


def failing_command(
    result: subprocess.CompletedProcess[str], manifest: Path
) -> list[str]:
    """Return the argv that produced *result*, or the manifest's fetch argv."""
    argv = result.args
    if _is_string_argv(argv):
        return argv
    return cargo_offline_fetch_command(manifest)


def _failure_banner(root: Path, manifest: Path) -> str:
    """Return the one failure heading for *manifest*."""
    return f"failed to validate fixture package cache: {display_path(root, manifest)}"


def report_failure(
    stream: typ.TextIO,
    root: Path,
    manifest: Path,
    result: subprocess.CompletedProcess[str],
) -> None:
    """Report one failed manifest with the command and Cargo's output."""
    report(stream, _failure_banner(root, manifest))
    report(stream, f"command: {' '.join(failing_command(result, manifest))}")
    output = (result.stderr or result.stdout).strip()
    report(stream, "cargo output:")
    report(stream, output or "(no output)")


def report_validation_failure(
    stream: typ.TextIO, root: Path, failure: ValidationFailure
) -> None:
    """Report one typed validation failure without inventing a process result."""
    if failure.result is not None:
        report_failure(stream, root, failure.manifest, failure.result)
        return
    report(stream, _failure_banner(root, failure.manifest))
    report(stream, failure.message or "(no failure detail)")


def print_metrics(stream: typ.TextIO, total: int, failed: int, elapsed_ms: int) -> None:
    """Print the one machine-readable record for one validation run."""
    record = {
        "schema_version": RECEIPT_SCHEMA_VERSION,
        "total": total,
        "failed": failed,
        "elapsed_ms": elapsed_ms,
        "outcome": "failure" if failed else "success",
    }
    report(stream, METRICS_PREFIX + json.dumps(record, separators=(",", ":")))


def report_failed_validation(
    root: Path,
    failures: cabc.Sequence[ValidationFailure],
    evidence: CacheReceipt,
    elapsed_ms: int,
) -> int:
    """Report every failed manifest and return the failure exit code.

    Returns
    -------
    int
        One.
    """
    for failure in failures:
        report_validation_failure(sys.stderr, root, failure)
    total = len(evidence.manifests)
    report(
        sys.stderr,
        f"{len(failures)} of {total} fixture cache validation(s) failed",
    )
    print_metrics(sys.stderr, total, len(failures), elapsed_ms)
    return 1


def report_receipt_write_failure(error: OSError) -> None:
    """Report that the receipt could not be written."""
    report(sys.stderr, f"fixture cache receipt could not be written: {error}")


def report_cleanup_failure() -> None:
    """Report that the receipt was removed because cleanup could not start."""
    report(
        sys.stderr,
        "fixture cache receipt removed because its cleanup watcher could not start",
    )


def report_validation_success(evidence: CacheReceipt, elapsed_ms: int) -> None:
    """Report the validated manifest count and the one metrics record."""
    total = len(evidence.manifests)
    report(sys.stdout, f"validated fixture package cache for {total} manifest(s)")
    print_metrics(sys.stdout, total, 0, elapsed_ms)
