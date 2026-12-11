#!/usr/bin/env python3
"""The injected effects one fixture-cache command runs against.

The owner and the setup command share a repository root, an environment, a
Cargo runner, a clock, and the receipt publication effects. Keeping that
context in its own module lets the owner, the setup command, and the reporting
boundary import it without a cycle, and makes every process, clock, and
publication dependency explicit at the call site.
"""

import collections.abc as cabc
import dataclasses
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the runner type names Cargo's captured result.
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:  # pragma: no cover - annotations only
    from fixture_cache_receipt import CacheReceipt

#: One locked, offline validation, returning Cargo's captured result.
type Runner = cabc.Callable[[Path], subprocess.CompletedProcess[str]]

#: The monotonic clock a validation run's duration is measured with.
type Clock = cabc.Callable[[], float]

#: Write the receipt, returning the write error if any.
type ReceiptWriter = cabc.Callable[[CacheReceipt, Path], OSError | None]

#: Start the receipt's cleanup watcher, returning whether it acknowledged.
type CleanupLauncher = cabc.Callable[[Path, int], bool]

#: Remove the receipt after a failed cleanup launch.
type ReceiptDisposer = cabc.Callable[[Path], None]


@dataclasses.dataclass(frozen=True, slots=True)
class PublicationEffects:
    """The receipt publication effects the owner composes."""

    writer: ReceiptWriter
    launcher: CleanupLauncher
    disposer: ReceiptDisposer


def production_publication_effects() -> PublicationEffects:
    """Return the effects that write, watch, and remove a receipt."""
    from fixture_cache_reporting import (  # avoid an import cycle
        launch_cleanup,
        persist_receipt,
        unlink_receipt,
    )

    return PublicationEffects(persist_receipt, launch_cleanup, unlink_receipt)


@dataclasses.dataclass(frozen=True, slots=True)
class ValidationContext:
    """The repository, environment, and effects a validation depends on.

    Grouping these keeps the mode functions inside the argument budget and
    makes the subprocess boundary, clock, and publication effects explicit.
    """

    root: Path
    env: cabc.Mapping[str, str]
    runner: Runner
    clock: Clock
    publication: PublicationEffects = dataclasses.field(
        default_factory=production_publication_effects
    )
