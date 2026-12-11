#!/usr/bin/env python3
"""Reuse a matching fixture-cache receipt or validate one manifest offline.

This is the Nextest setup mode. It reads the receipt named by the Makefile,
compares the evidence that decides its one manifest, and either exits without
launching Cargo or runs the same locked offline fetch the script ran before.
Keeping the mode in its own module leaves the owner's orchestration and the
CLI in ``validate_fixture_cache.py``.
"""

import sys
import typing as typ
from pathlib import Path

from fixture_cache_effects import run_validation
from fixture_cache_receipt import (
    RECEIPT_ENV_VAR,
    cache_environment,
    manifest_digest,
    manifest_receipt_mismatch,
)
from fixture_cache_receipt_io import ReceiptError, load_receipt
from fixture_cache_reporting import (
    display_path,
    report,
    report_validation_failure,
)
from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    from fixture_cache_context import ValidationContext
    from fixture_cache_receipt import CacheReceipt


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


def setup_command(context: ValidationContext, manifest: Path) -> int:
    """Validate *manifest* offline unless a matching receipt vouches for it.

    With a reusable receipt it does no work. Without one it explains why (when
    the hand-off variable was set) and runs the locked offline fetch the script
    ran before, so a standalone run keeps its cold-cache guard and a broken
    hand-off revalidates instead of skipping.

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
    failure = run_validation(context.runner, manifest)
    if failure is not None:
        report_validation_failure(sys.stderr, context.root, failure)
        return 1
    return 0
