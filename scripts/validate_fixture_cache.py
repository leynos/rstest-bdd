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

from fixture_cache_inputs import (
    InputFingerprint,
    cargo_config_digest,
    covered_manifests,
    input_fingerprint,
)
from fixture_cache_receipt import (
    INVOCATION_TAG_ENV_VAR,
    RECEIPT_ENV_VAR,
    CacheReceipt,
    ManifestDigest,
    cache_environment,
    manifest_digest,
    manifest_entry,
    manifest_receipt_mismatch,
    receipt_for_manifests,
    resolve_cargo_home,
    workspace_digest,
)
from fixture_cache_receipt_io import ReceiptError, load_receipt
from fixture_cache_reporting import (
    Clock,
    Runner,
    display_path,
    error_result,
    report,
    report_failed_validation,
    report_failure,
    run_validation,
    write_validated_receipt,
)
from fixture_lockfile_cargo import fetch_fixture_dependencies_offline
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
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
        environment = cache_environment(context.root, context.env)
    except (OSError, FixtureLockfileError, ReceiptError, ValueError) as error:
        return None, str(error)
    reason = manifest_receipt_mismatch(recorded, environment, wanted)
    return (recorded, "") if reason is None else (None, reason)


def _prepare_evidence(
    context: ValidationContext, manifests: cabc.Sequence[Path] | None
) -> tuple[list[Path], CacheReceipt, InputFingerprint] | None:
    """Return the covered manifests and the evidence read before any fetch.

    Returns
    -------
    tuple[list[Path], CacheReceipt, InputFingerprint] | None
        The covered manifests, evidence, and fingerprint, or None on failure.
    """
    if not context.env.get(INVOCATION_TAG_ENV_VAR):
        report(
            sys.stderr,
            f"fixture cache validation requires {INVOCATION_TAG_ENV_VAR}; "
            "the Makefile supplies it per invocation",
        )
        return None
    try:
        covered = covered_manifests(context.root, manifests)
        cargo_home = resolve_cargo_home(context.env)
        return (
            covered,
            receipt_for_manifests(context.root, context.env, covered),
            input_fingerprint(context.root, cargo_home),
        )
    except (OSError, FixtureLockfileError, ValueError) as error:
        report(sys.stderr, f"fixture cache evidence could not be read: {error}")
        return None


def _evidence_snapshot(
    context: ValidationContext, manifest: Path
) -> tuple[ManifestDigest, str, str, InputFingerprint]:
    """Return the digests and write metadata that decide *manifest*.

    Returns
    -------
    tuple[ManifestDigest, str, str, InputFingerprint]
        The manifest, workspace, and Cargo configuration digests plus every
        input's write metadata.
    """
    cargo_home = resolve_cargo_home(context.env)
    return (
        manifest_digest(context.root, manifest),
        workspace_digest(context.root),
        cargo_config_digest(context.root, cargo_home),
        input_fingerprint(context.root, cargo_home),
    )


def _validate_one(
    context: ValidationContext,
    manifest: Path,
    evidence: CacheReceipt,
    fingerprint: InputFingerprint,
) -> subprocess.CompletedProcess[str] | None:
    """Validate *manifest* against the evidence to be published.

    Both snapshots compare with the evidence and write metadata read before any
    fetch, so a change that reverts to its earlier content after the fetch
    usually moves the fingerprint and fails this manifest; coarse filesystem
    timestamps or restored metadata can hide it.

    Returns
    -------
    subprocess.CompletedProcess[str] | None
        The failing result, or None when the fetch succeeded.
    """
    relative = manifest.relative_to(context.root).as_posix()
    expected_entry = manifest_entry(evidence, relative)
    if expected_entry is None:
        return error_result(f"fixture cache evidence does not cover {manifest}\n")
    expected = (
        expected_entry,
        evidence.workspace_sha256,
        evidence.config_sha256,
        fingerprint,
    )
    try:
        before = _evidence_snapshot(context, manifest)
    except (OSError, ValueError, FixtureLockfileError) as error:
        return error_result(f"{error}\n")
    if before != expected:
        return error_result(
            "fixture cache inputs changed before this manifest was validated\n"
        )
    result = run_validation(context.runner, manifest)
    try:
        after = _evidence_snapshot(context, manifest)
    except (OSError, ValueError, FixtureLockfileError) as error:
        return error_result(f"{error}\n")
    if after != expected:
        return error_result(
            "fixture cache inputs changed while this manifest was validated\n"
        )
    return result if result.returncode != 0 else None


def _validation_failures(
    context: ValidationContext,
    manifests: cabc.Sequence[Path],
    evidence: CacheReceipt,
    fingerprint: InputFingerprint,
) -> list[tuple[Path, subprocess.CompletedProcess[str]]]:
    """Return every manifest that could not be validated on stable inputs.

    Returns
    -------
    list[tuple[Path, subprocess.CompletedProcess[str]]]
        The failing manifest and its result.
    """
    failures: list[tuple[Path, subprocess.CompletedProcess[str]]] = []
    for manifest in manifests:
        failure = _validate_one(context, manifest, evidence, fingerprint)
        if failure is not None:
            failures.append((manifest, failure))
    return failures


def _current_evidence(
    context: ValidationContext, manifests: cabc.Sequence[Path]
) -> tuple[CacheReceipt, InputFingerprint] | None:
    """Return the post-validation evidence, or None after reporting.

    Returns
    -------
    tuple[CacheReceipt, InputFingerprint] | None
        The current evidence and fingerprint, or None when unreadable.
    """
    try:
        return (
            receipt_for_manifests(context.root, context.env, manifests),
            input_fingerprint(context.root, resolve_cargo_home(context.env)),
        )
    except (OSError, FixtureLockfileError, ValueError) as error:
        report(
            sys.stderr,
            f"fixture cache evidence changed or could not be read: {error}",
        )
        return None


def validate_all(
    context: ValidationContext,
    receipt_path: Path,
    manifests: cabc.Sequence[Path] | None = None,
    invocation_pid: int | None = None,
) -> int:
    """Validate every covered manifest offline, then write the receipt.

    No receipt is written unless every manifest validated on stable inputs.

    Returns
    -------
    int
        Zero when every manifest validated and the receipt was written.
    """
    prepared = _prepare_evidence(context, manifests)
    if prepared is None:
        return 1
    covered, evidence, fingerprint = prepared
    started = context.clock()
    failures = _validation_failures(context, covered, evidence, fingerprint)
    elapsed_ms = round((context.clock() - started) * 1000)
    if failures:
        return report_failed_validation(context.root, failures, evidence, elapsed_ms)
    final = _current_evidence(context, covered)
    if final is None:
        return 1
    if final != (evidence, fingerprint):
        report(
            sys.stderr,
            "fixture cache inputs changed during validation; no receipt written",
        )
        return 1
    return write_validated_receipt(evidence, receipt_path, elapsed_ms, invocation_pid)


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
    parser.add_argument(
        "--invocation-pid",
        type=int,
        help="the make process whose exit removes the receipt",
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
        return validate_all(context, args.receipt, invocation_pid=args.invocation_pid)
    manifest = args.manifest_path
    return setup_command(
        context, manifest if manifest.is_absolute() else REPO_ROOT / manifest
    )


if __name__ == "__main__":  # pragma: no cover - process entry point
    sys.exit(main())
