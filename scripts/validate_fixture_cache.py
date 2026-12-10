#!/usr/bin/env python3
"""Validate the offline fixture package cache once per Make invocation.

``make test`` runs four Nextest invocations: two preparation passes and the
two matching test passes. Every invocation inherits the nine ``--locked
--offline`` setup scripts that prove each manifest a test spawns resolves from
the warmed package cache. The commands do no compilation or network work, but
each still waits on Cargo's shared package-cache lock, and on a loaded host
that wait dominated the run.

This helper gives one ``make test`` invocation a single owner for that
validation. ``--validate-all --receipt PATH`` runs the locked offline fetch for
the workspace root and every spawned fixture, then writes a receipt naming the
resolved Cargo home and the SHA-256 digest of every manifest and lockfile.
``--setup-command --manifest-path PATH`` is what each Nextest setup script
calls: when ``RSTEST_BDD_FIXTURE_CACHE_RECEIPT`` names a receipt whose evidence
still matches, it exits without launching Cargo; otherwise it prints why the
evidence was not reusable and runs the same locked offline fetch the script
ran before. A standalone ``cargo nextest run`` has no receipt variable, so its
setup scripts keep the cold-cache guard exactly as they had it.

The receipt is invocation-scoped by construction: the Makefile derives one path
from the invocation's shell PID, exports it to recursive Make, and removes it
after the suite. Missing, unreadable, or mismatched evidence never skips the
check; it performs it. The evidence and its JSON shape live in
``fixture_cache_receipt.py``; this module owns the commands and reporting.

Usage::

    scripts/validate_fixture_cache.py --validate-all --receipt PATH
    scripts/validate_fixture_cache.py --setup-command --manifest-path PATH

Exit codes: 0 when every covered manifest validates (or a matching receipt is
reused); 1 when a fetch fails, Cargo cannot start, or the evidence cannot be
written. Both modes leave an unreusable receipt unwritten or untouched.
"""

import argparse
import collections.abc as cabc
import dataclasses
import json
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the failure path reports Cargo's captured result.
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_receipt import (
    RECEIPT_ENV_VAR,
    RECEIPT_SCHEMA_VERSION,
    CacheReceipt,
    ReceiptError,
    expected_receipt,
    load_receipt,
    receipt_for_manifests,
    receipt_mismatch,
    write_receipt,
)
from fixture_lockfile_cargo import (
    cargo_offline_fetch_command,
    fetch_fixture_dependencies_offline,
)
from fixture_lockfile_discovery import discover_prefetched_manifests
from fixture_lockfile_reporting import FixtureLockfileError

#: Prefix of the one machine-readable validation record a run emits.
METRICS_PREFIX = "fixture-cache-validation-metrics: "

#: The repository root, used when the CLI is launched from any directory.
REPO_ROOT = Path(__file__).resolve().parents[1]

#: One locked, offline validation, returning Cargo's captured result.
type Runner = cabc.Callable[[Path], subprocess.CompletedProcess[str]]

#: The monotonic clock a validation run's duration is measured with.
type Clock = cabc.Callable[[], float]


@dataclasses.dataclass(frozen=True, slots=True)
class ValidationContext:
    """The repository, environment, and effects a validation depends on.

    Grouping these keeps the mode functions inside the argument budget and
    makes the subprocess boundary and clock explicit for tests.
    """

    root: Path
    env: cabc.Mapping[str, str]
    runner: Runner
    clock: Clock


def reusable_receipt(context: ValidationContext) -> tuple[CacheReceipt | None, str]:
    """Return the receipt when its evidence still matches, else a reason.

    The configured path is read from ``RSTEST_BDD_FIXTURE_CACHE_RECEIPT``.
    Absence, a malformed document, or any changed input all answer with a
    reason and no receipt; no path through this query reports success without
    having compared the recorded evidence with the current one.

    Returns
    -------
    tuple[CacheReceipt | None, str]
        The receipt and an empty reason when reusable, or None and the reason.
    """
    configured = context.env.get(RECEIPT_ENV_VAR)
    if not configured:
        return None, f"{RECEIPT_ENV_VAR} is not set"
    try:
        recorded = load_receipt(Path(configured))
    except ReceiptError as error:
        return None, str(error)
    try:
        expected = expected_receipt(context.root, context.env)
    except (OSError, FixtureLockfileError) as error:
        return None, f"current evidence could not be read: {error}"
    reason = receipt_mismatch(recorded, expected)
    return (recorded, "") if reason is None else (None, reason)


def _display_path(root: Path, manifest: Path) -> str:
    """Return *manifest* relative to *root* when possible, for reports."""
    try:
        return manifest.relative_to(root).as_posix()
    except ValueError:
        return str(manifest)


def _report(stream: typ.TextIO, message: str) -> None:
    """Write one progress or failure line to *stream*."""
    print(message, file=stream, flush=True)


def _run_validation(runner: Runner, manifest: Path) -> subprocess.CompletedProcess[str]:
    """Run *runner* for *manifest*, turning an unstartable Cargo into failure.

    The validation loop visits every manifest, so one Cargo that cannot start
    is that manifest's failure rather than an aborted run. The synthetic result
    carries no argv, and the report falls back to the command the manifest
    would have run.

    Returns
    -------
    subprocess.CompletedProcess[str]
        The runner's result, or a failed synthetic result.
    """
    try:
        return runner(manifest)
    except FixtureLockfileError as error:
        return _failed_result(error)


def _failed_result(error: FixtureLockfileError) -> subprocess.CompletedProcess[str]:
    """Return a failed invocation carrying *error*'s message."""
    return subprocess.CompletedProcess(
        args=[], returncode=1, stdout="", stderr=f"{error}\n"
    )


def _is_string_argv(argv: object) -> bool:
    """Return whether *argv* is a non-empty command whose parts are strings."""
    if not isinstance(argv, list) or not argv:
        return False
    return all(isinstance(item, str) for item in argv)


def _failing_command(
    result: subprocess.CompletedProcess[str], manifest: Path
) -> list[str]:
    """Return the argv that produced *result*, or the manifest's fetch argv."""
    argv = result.args
    if _is_string_argv(argv):
        return argv
    return cargo_offline_fetch_command(manifest)


def _report_failure(
    stream: typ.TextIO,
    root: Path,
    manifest: Path,
    result: subprocess.CompletedProcess[str],
) -> None:
    """Report one failed manifest with the command and Cargo's output."""
    _report(
        stream,
        f"failed to validate fixture package cache: {_display_path(root, manifest)}",
    )
    _report(stream, f"command: {' '.join(_failing_command(result, manifest))}")
    output = (result.stderr or result.stdout).strip()
    _report(stream, "cargo output:")
    _report(stream, output or "(no output)")


def _print_metrics(
    stream: typ.TextIO, total: int, failed: int, elapsed_ms: int
) -> None:
    """Print the one machine-readable record for one validation run."""
    record = {
        "schema_version": RECEIPT_SCHEMA_VERSION,
        "total": total,
        "failed": failed,
        "elapsed_ms": elapsed_ms,
        "outcome": "failure" if failed else "success",
    }
    _report(stream, METRICS_PREFIX + json.dumps(record, separators=(",", ":")))


def validate_all(
    context: ValidationContext,
    receipt_path: Path,
    manifests: cabc.Sequence[Path] | None = None,
) -> int:
    """Validate every covered manifest offline, then write the receipt.

    The evidence is read *before* the fetches: a manifest edited while the run
    is fetching then records its pre-run digest and the child revalidates,
    rather than recording a digest the fetch never covered. A failed manifest
    never stops the loop, and no receipt is written unless every manifest
    validated, so a partial run leaves nothing reusable.

    Returns
    -------
    int
        Zero when every manifest validated and the receipt was written.
    """
    try:
        covered = (
            list(manifests)
            if manifests is not None
            else discover_prefetched_manifests(context.root)
        )
        evidence = receipt_for_manifests(context.root, context.env, covered)
    except (OSError, FixtureLockfileError) as error:
        _report(sys.stderr, f"fixture cache evidence could not be read: {error}")
        return 1
    started = context.clock()
    failures: list[tuple[Path, subprocess.CompletedProcess[str]]] = []
    for manifest in covered:
        result = _run_validation(context.runner, manifest)
        if result.returncode != 0:
            failures.append((manifest, result))
    elapsed_ms = round((context.clock() - started) * 1000)
    total = len(evidence.manifests)
    if failures:
        for manifest, result in failures:
            _report_failure(sys.stderr, context.root, manifest, result)
        _report(
            sys.stderr,
            f"{len(failures)} of {total} fixture cache validation(s) failed",
        )
        _print_metrics(sys.stderr, total, len(failures), elapsed_ms)
        return 1
    try:
        write_receipt(evidence, receipt_path)
    except OSError as error:
        _report(
            sys.stderr,
            f"fixture cache receipt could not be written: {error}",
        )
        return 1
    _report(sys.stdout, f"validated fixture package cache for {total} manifest(s)")
    _print_metrics(sys.stdout, total, 0, elapsed_ms)
    return 0


def setup_command(context: ValidationContext, manifest: Path) -> int:
    """Validate *manifest* offline unless a matching receipt vouches for it.

    This is the Nextest setup command. With a reusable receipt it does no
    work. Without one it explains why (when the hand-off variable was set)
    and runs the locked offline fetch the script ran before, so a standalone
    run keeps its cold-cache guard and a broken hand-off revalidates instead
    of skipping.

    Returns
    -------
    int
        Zero when the receipt was reused or the offline fetch succeeded.
    """
    relative = _display_path(context.root, manifest)
    receipt, reason = reusable_receipt(context)
    covered = receipt is not None and relative in {
        entry.manifest for entry in receipt.manifests
    }
    if covered:
        return 0
    if receipt is not None:
        reason = f"{relative} is not covered by the receipt"
    if RECEIPT_ENV_VAR in context.env:
        _report(
            sys.stderr,
            f"fixture-cache receipt not reused: {reason}; "
            f"validating {relative} offline",
        )
    result = _run_validation(context.runner, manifest)
    if result.returncode != 0:
        _report_failure(sys.stderr, context.root, manifest, result)
        return 1
    return 0


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    """Parse command-line arguments.

    Returns
    -------
    argparse.Namespace
        The selected mode and its path.
    """
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--validate-all",
        action="store_true",
        help="validate every covered manifest and write the receipt",
    )
    mode.add_argument(
        "--setup-command",
        action="store_true",
        help="reuse a matching receipt or validate one manifest offline",
    )
    parser.add_argument(
        "--receipt", type=Path, help="where --validate-all writes its receipt"
    )
    parser.add_argument(
        "--manifest-path", type=Path, help="the manifest --setup-command covers"
    )
    args = parser.parse_args(argv)
    if args.validate_all and args.receipt is None:
        parser.error("--validate-all requires --receipt")
    if args.setup_command and args.manifest_path is None:
        parser.error("--setup-command requires --manifest-path")
    return args


def main(argv: list[str] | None = None) -> int:
    """Run the selected mode and return the process exit code."""
    args = parse_args(argv)
    context = ValidationContext(
        REPO_ROOT,
        os.environ,
        fetch_fixture_dependencies_offline,
        time.monotonic,
    )
    if args.validate_all:
        return validate_all(context, args.receipt)
    manifest = args.manifest_path
    return setup_command(
        context, manifest if manifest.is_absolute() else REPO_ROOT / manifest
    )


if __name__ == "__main__":
    sys.exit(main())
