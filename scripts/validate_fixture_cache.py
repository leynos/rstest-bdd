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
import functools
import os
import sys
import time
import typing as typ
from pathlib import Path

from fixture_cache_context import ValidationContext
from fixture_cache_effects import ValidationFailure, run_validation
from fixture_cache_inputs import (
    InputFingerprint,
    cargo_config_digest,
    covered_manifests,
    input_fingerprint,
)
from fixture_cache_receipt import (
    INVOCATION_TAG_ENV_VAR,
    CacheReceipt,
    ManifestDigest,
    manifest_digest,
    manifest_entry,
    receipt_for_manifests,
    resolve_cargo_home,
    workspace_digest,
)
from fixture_cache_reporting import (
    report,
    report_cleanup_failure,
    report_failed_validation,
    report_receipt_write_failure,
    report_validation_success,
)
from fixture_cache_setup import setup_command
from fixture_lockfile_cargo import fetch_fixture_dependencies_offline
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    import collections.abc as cabc

#: The repository root, used when the CLI is launched from any directory.
REPO_ROOT = Path(__file__).resolve().parents[1]


class EvidenceError(RuntimeError):
    """The evidence a validation depends on could not be prepared or re-read."""

    @staticmethod
    def missing_token_message() -> str:
        """Return the message for an invocation without its hand-off token."""
        return (
            f"fixture cache validation requires {INVOCATION_TAG_ENV_VAR}; "
            "the Makefile supplies it per invocation"
        )

    @staticmethod
    def unreadable_message(error: object) -> str:
        """Return the message for evidence that could not be read."""
        return f"fixture cache evidence could not be read: {error}"

    @staticmethod
    def changed_message(error: object) -> str:
        """Return the message for evidence that changed or could not be read."""
        return f"fixture cache evidence changed or could not be read: {error}"


def _prepare_evidence(
    context: ValidationContext, manifests: cabc.Sequence[Path] | None
) -> tuple[list[Path], CacheReceipt, InputFingerprint]:
    """Return the covered manifests and the evidence read before any fetch.

    Returns
    -------
    tuple[list[Path], CacheReceipt, InputFingerprint]
        The covered manifests, evidence, and fingerprint.

    Raises
    ------
    EvidenceError
        The invocation token is missing, or the evidence could not be read.
    """
    if not context.env.get(INVOCATION_TAG_ENV_VAR):
        raise EvidenceError(EvidenceError.missing_token_message())
    try:
        covered = covered_manifests(context.root, manifests)
        cargo_home = resolve_cargo_home(context.env, context.root)
        return (
            covered,
            receipt_for_manifests(context.root, context.env, covered),
            input_fingerprint(context.root, cargo_home),
        )
    except (OSError, FixtureLockfileError, ValueError) as error:
        raise EvidenceError(EvidenceError.unreadable_message(error)) from error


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
    cargo_home = resolve_cargo_home(context.env, context.root)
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
) -> ValidationFailure | None:
    """Validate *manifest* against the evidence to be published.

    Both snapshots compare with the evidence and write metadata read before any
    fetch, so a change that reverts to its earlier content after the fetch
    usually moves the fingerprint and fails this manifest; coarse filesystem
    timestamps or restored metadata can hide it.

    Returns
    -------
    ValidationFailure | None
        The typed failure, or None when the fetch succeeded on stable inputs.
    """
    relative = manifest.relative_to(context.root).as_posix()
    expected_entry = manifest_entry(evidence, relative)
    if expected_entry is None:
        return ValidationFailure(
            manifest, message=f"fixture cache evidence does not cover {manifest}"
        )
    expected = (
        expected_entry,
        evidence.workspace_sha256,
        evidence.config_sha256,
        fingerprint,
    )
    try:
        before = _evidence_snapshot(context, manifest)
    except (OSError, ValueError, FixtureLockfileError) as error:
        return ValidationFailure(manifest, message=str(error))
    if before != expected:
        return ValidationFailure(
            manifest,
            message="fixture cache inputs changed before this manifest was validated",
        )
    failure = run_validation(context.runner, manifest)
    try:
        after = _evidence_snapshot(context, manifest)
    except (OSError, ValueError, FixtureLockfileError) as error:
        return ValidationFailure(manifest, message=str(error))
    if after != expected:
        return ValidationFailure(
            manifest,
            message="fixture cache inputs changed while this manifest was validated",
        )
    return failure


def _validation_failures(
    context: ValidationContext,
    manifests: cabc.Sequence[Path],
    evidence: CacheReceipt,
    fingerprint: InputFingerprint,
) -> list[ValidationFailure]:
    """Return every manifest that could not be validated on stable inputs.

    Returns
    -------
    list[ValidationFailure]
        The typed failures.
    """
    failures: list[ValidationFailure] = []
    for manifest in manifests:
        failure = _validate_one(context, manifest, evidence, fingerprint)
        if failure is not None:
            failures.append(failure)
    return failures


def _current_evidence(
    context: ValidationContext, manifests: cabc.Sequence[Path]
) -> tuple[CacheReceipt, InputFingerprint]:
    """Return the post-validation evidence and fingerprint.

    Returns
    -------
    tuple[CacheReceipt, InputFingerprint]
        The current evidence and fingerprint.

    Raises
    ------
    EvidenceError
        The evidence could not be re-read.
    """
    try:
        return (
            receipt_for_manifests(context.root, context.env, manifests),
            input_fingerprint(
                context.root, resolve_cargo_home(context.env, context.root)
            ),
        )
    except (OSError, FixtureLockfileError, ValueError) as error:
        raise EvidenceError(EvidenceError.changed_message(error)) from error


def validate_all(
    context: ValidationContext,
    receipt_path: Path,
    manifests: cabc.Sequence[Path] | None = None,
    invocation_pid: int | None = None,
) -> int:
    """Validate every covered manifest offline, then publish the receipt.

    Persisting the receipt, launching its cleanup watcher, and reporting the
    outcome are composed here so each effect stays a separate unit.

    Returns
    -------
    int
        Zero when every manifest validated and the receipt was published.
    """
    try:
        covered, evidence, fingerprint = _prepare_evidence(context, manifests)
    except EvidenceError as error:
        report(sys.stderr, str(error))
        return 1
    started = context.clock()
    failures = _validation_failures(context, covered, evidence, fingerprint)
    elapsed_ms = round((context.clock() - started) * 1000)
    if failures:
        return report_failed_validation(context.root, failures, evidence, elapsed_ms)
    try:
        final = _current_evidence(context, covered)
    except EvidenceError as error:
        report(sys.stderr, str(error))
        return 1
    if final != (evidence, fingerprint):
        report(
            sys.stderr,
            "fixture cache inputs changed during validation; no receipt written",
        )
        return 1
    request = PublicationRequest(evidence, receipt_path, elapsed_ms, invocation_pid)
    return _publish_receipt(context, request)


@dataclasses.dataclass(frozen=True, slots=True)
class PublicationRequest:
    """The evidence and timing the owner publishes."""

    evidence: CacheReceipt
    receipt_path: Path
    elapsed_ms: int
    invocation_pid: int | None


def _publish_receipt(context: ValidationContext, request: PublicationRequest) -> int:
    """Persist the receipt, start its cleanup watcher, and report the outcome."""
    write_error = context.publication.writer(request.evidence, request.receipt_path)
    if write_error is not None:
        report_receipt_write_failure(write_error)
        return 1
    if request.invocation_pid is not None and not context.publication.launcher(
        request.receipt_path, request.invocation_pid
    ):
        context.publication.disposer(request.receipt_path)
        report_cleanup_failure()
        return 1
    report_validation_success(request.evidence, request.elapsed_ms)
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
        functools.partial(fetch_fixture_dependencies_offline, cwd=REPO_ROOT),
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
