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
import dataclasses
import os
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_receipt import (
    RECEIPT_ENV_VAR,
    CacheReceipt,
    ReceiptError,
    load_receipt,
    manifest_digest,
    manifest_receipt_mismatch,
    receipt_for_manifests,
    resolve_cargo_home,
)
from fixture_cache_reporting import (
    Clock,
    Runner,
    display_path,
    report,
    report_failed_validation,
    report_failure,
    run_validation,
    write_validated_receipt,
)
from fixture_lockfile_cargo import fetch_fixture_dependencies_offline
from fixture_lockfile_discovery import discover_prefetched_manifests
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    import subprocess

#: The repository root, used when the CLI is launched from any directory.
REPO_ROOT = Path(__file__).resolve().parents[1]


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


def reusable_receipt(
    context: ValidationContext, manifest: Path
) -> tuple[CacheReceipt | None, str]:
    """Return the receipt when it covers *manifest*, else a reason.

    The configured path is read from ``RSTEST_BDD_FIXTURE_CACHE_RECEIPT``.
    Absence, a malformed document, or a changed Cargo home, manifest, or
    lockfile all answer with a reason and no receipt; no path through this
    query reports success without comparing the evidence that decides this
    command's manifest.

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
        wanted = manifest_digest(context.root, manifest)
    except (OSError, ReceiptError, ValueError) as error:
        return None, str(error)
    reason = manifest_receipt_mismatch(
        recorded, resolve_cargo_home(context.env), wanted
    )
    return (recorded, "") if reason is None else (None, reason)


def _covered_manifests(
    context: ValidationContext, manifests: cabc.Sequence[Path] | None
) -> list[Path]:
    """Return the manifests this run validates, in discovery order.

    Returns
    -------
    list[Path]
        The covered manifests.
    """
    return (
        list(manifests)
        if manifests is not None
        else discover_prefetched_manifests(context.root)
    )


def _prepare_evidence(
    context: ValidationContext, manifests: cabc.Sequence[Path] | None
) -> tuple[list[Path], CacheReceipt] | None:
    """Return the covered manifests and their evidence, or report and None.

    The evidence is read before any fetch, so a manifest edited while the run
    is fetching records its pre-run digest and the child revalidates.

    Returns
    -------
    tuple[list[Path], CacheReceipt] | None
        The covered manifests and evidence, or None after reporting.
    """
    try:
        covered = _covered_manifests(context, manifests)
        return covered, receipt_for_manifests(context.root, context.env, covered)
    except (OSError, FixtureLockfileError) as error:
        report(sys.stderr, f"fixture cache evidence could not be read: {error}")
        return None


def _validation_failures(
    context: ValidationContext, manifests: cabc.Sequence[Path]
) -> list[tuple[Path, subprocess.CompletedProcess[str]]]:
    """Return every manifest whose offline fetch failed.

    Returns
    -------
    list[tuple[Path, subprocess.CompletedProcess[str]]]
        The failing manifest and its Cargo result.
    """
    failures: list[tuple[Path, subprocess.CompletedProcess[str]]] = []
    for manifest in manifests:
        result = run_validation(context.runner, manifest)
        if result.returncode != 0:
            failures.append((manifest, result))
    return failures


def validate_all(
    context: ValidationContext,
    receipt_path: Path,
    manifests: cabc.Sequence[Path] | None = None,
) -> int:
    """Validate every covered manifest offline, then write the receipt.

    A failed manifest never stops the loop, and no receipt is written unless
    every manifest validated, so a partial run leaves nothing reusable.

    Returns
    -------
    int
        Zero when every manifest validated and the receipt was written.
    """
    prepared = _prepare_evidence(context, manifests)
    if prepared is None:
        return 1
    covered, evidence = prepared
    started = context.clock()
    failures = _validation_failures(context, covered)
    elapsed_ms = round((context.clock() - started) * 1000)
    if failures:
        return report_failed_validation(context.root, failures, evidence, elapsed_ms)
    return write_validated_receipt(evidence, receipt_path, elapsed_ms)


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
    relative = display_path(context.root, manifest)
    receipt, reason = reusable_receipt(context, manifest)
    if receipt is not None:
        return 0
    if RECEIPT_ENV_VAR in context.env:
        report(
            sys.stderr,
            f"fixture-cache receipt not reused: {reason}; "
            f"validating {relative} offline",
        )
    result = run_validation(context.runner, manifest)
    if result.returncode != 0:
        report_failure(sys.stderr, context.root, manifest, result)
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
