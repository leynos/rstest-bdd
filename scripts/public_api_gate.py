#!/usr/bin/env python3
"""
Orchestrate the recorded `rstest-bdd` public-API gate.

The gate has three inputs: the generated surface, the reviewed recording, and
the diff against the last published release. This module turns them into
structured outcomes and exit statuses; :mod:`public_api_report` renders those
outcomes into messages for the operator. The recording write is the only
operation allowed to change repository files, and it lives in
:func:`record_surface`.

The subprocess boundary lives in :mod:`public_api_commands`, the comparison in
:mod:`public_api_surface`, input acquisition in :mod:`public_api_inputs`, and
the command-line entry point in :mod:`check_public_api`. The published
comparison is fetched through the explicit
:func:`public_api_inputs.fetch_published_comparison` step, which is the one
place a check may reach the registry and write the published cache.

Exit statuses
-------------
0
    The surface matches the recording and the published comparison ran.
1
    The surface differs from the recording and every published comparison
    succeeded: an unrecorded API decision.
2
    The gate could not run: bad configuration, a wrong tool version, a
    missing recording, an empty listing, a failed listing, or a failed
    published comparison. A surface difference together with a failed
    published comparison also exits 2, so a registry or tool failure is never
    reported as an unrecorded decision.
"""

import functools
import typing as typ

from public_api_inputs import fetch_published_comparison, generate_listing
from public_api_outcome import (
    EXIT_GATE_ERROR,
    EXIT_OK,
    EXIT_UNRECORDED,
    DifferingSurface,
    EmptyListing,
    FilesystemFailure,
    GateOutcome,
    GateSubject,
    GenerationError,
    MatchingSurface,
    MissingRecording,
    PublishedComparison,
    PublishedComparisonFailed,
    RecordedSurface,
    ReplacedRecording,
)
from public_api_surface import compare_surfaces, empty_listing, listing_lines
from public_api_write import write_atomic

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from public_api_cache import CacheEnvironment
    from public_api_invocation import PublicApiInvocation


def _recorded_text(generated: str) -> str:
    """Return the canonical file contents for *generated*."""
    return "\n".join(listing_lines(generated)) + "\n"


def _record(subject: GateSubject, generated: str) -> GateOutcome:
    """Write *generated* to the recorded path and report what changed."""
    # The old recording is used only to report added/removed counts, so an
    # unreadable one (bad UTF-8, say) must not block a valid regeneration.
    try:
        previous = (
            subject.recorded_path.read_text(encoding="utf-8")
            if subject.recorded_path.exists()
            else ""
        )
    except (OSError, UnicodeDecodeError) as error:
        write_atomic(subject.recorded_path, _recorded_text(generated))
        return GateOutcome(
            EXIT_OK,
            (
                ReplacedRecording(
                    recorded_path=subject.recorded_path,
                    item_count=len(listing_lines(generated)),
                    previous_error=str(error),
                ),
            ),
        )
    change = compare_surfaces(previous, generated)
    write_atomic(subject.recorded_path, _recorded_text(generated))
    return GateOutcome(
        EXIT_OK,
        (
            RecordedSurface(
                recorded_path=subject.recorded_path,
                item_count=len(listing_lines(generated)),
                added=len(change.added),
                removed=len(change.removed),
                prelude_additions=change.prelude_additions(),
                created=not previous,
            ),
        ),
    )


def _recorded_status(
    subject: GateSubject,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Decide the outcome for a surface that matches its recording."""
    configuration = subject.configuration
    if published.failure is not None:
        return GateOutcome(
            EXIT_GATE_ERROR,
            (
                PublishedComparisonFailed(
                    package=configuration.package,
                    baseline=configuration.published_version,
                    failure=published.failure,
                ),
            ),
        )
    return GateOutcome(
        EXIT_OK,
        (
            MatchingSurface(
                package=configuration.package,
                recorded_path=subject.recorded_path,
                item_count=len(listing_lines(generated)),
                baseline=configuration.published_version,
                published=published,
            ),
        ),
    )


def _unrecorded(
    subject: GateSubject,
    recorded: str,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Decide the outcome for a surface that differs from its recording."""
    configuration = subject.configuration
    change = compare_surfaces(recorded, generated)
    exit_code = EXIT_GATE_ERROR if published.failed else EXIT_UNRECORDED
    return GateOutcome(
        exit_code,
        (
            DifferingSurface(
                package=configuration.package,
                recorded_path=subject.recorded_path,
                recorded=recorded,
                generated=generated,
                prelude_additions=change.prelude_additions(),
                baseline=configuration.published_version,
                published=published,
            ),
        ),
    )


def _check(
    subject: GateSubject,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Decide the outcome for a generated surface that is not being recorded."""
    if not subject.recorded_path.exists():
        return GateOutcome(
            EXIT_GATE_ERROR,
            (MissingRecording(recorded_path=subject.recorded_path),),
        )
    recorded = subject.recorded_path.read_text(encoding="utf-8")
    if compare_surfaces(recorded, generated).is_empty():
        return _recorded_status(subject, generated, published)
    return _unrecorded(subject, recorded, generated, published)


def _generated_listing(
    invocation: PublicApiInvocation,
    tool_version: str,
) -> str | GateOutcome:
    """Generate the listing, refusing an empty surface as a gate error."""
    try:
        generated = generate_listing(invocation, tool_version)
    except GenerationError as error:
        return GateOutcome(EXIT_GATE_ERROR, (error.failure,))
    if empty_listing(generated):
        return GateOutcome(EXIT_GATE_ERROR, (EmptyListing(),))
    return generated


def _with_filesystem_guard(
    subject: GateSubject,
    action: cabc.Callable[[], GateOutcome],
) -> GateOutcome:
    """
    Run *action*, turning a filesystem failure into the gate-error outcome.

    A read-only directory, a full disk, or a missing parent would otherwise
    raise `OSError` out of the CLI, whose default exit `1` means "unrecorded".

    Returns
    -------
    GateOutcome
        The action's outcome, or the gate-error outcome for a failure.
    """
    try:
        return action()
    except (OSError, UnicodeDecodeError) as error:
        return GateOutcome(
            EXIT_GATE_ERROR,
            (
                FilesystemFailure(
                    recorded_path=subject.recorded_path,
                    error=str(error),
                ),
            ),
        )


def record_surface(
    invocation: PublicApiInvocation,
    recorded_path: Path,
    *,
    tool_version: str,
) -> GateOutcome:
    """
    Record one generated surface in *recorded_path*.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    recorded_path : Path
        The reviewed surface file to replace or create.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    GateOutcome
        The structured outcome for this surface.
    """
    generated = _generated_listing(invocation, tool_version)
    if isinstance(generated, GateOutcome):
        return generated
    subject = GateSubject(invocation.configuration, recorded_path)
    return _with_filesystem_guard(subject, lambda: _record(subject, generated))


def check_surface(
    invocation: PublicApiInvocation,
    recorded_path: Path,
    *,
    tool_version: str,
    cache: CacheEnvironment,
) -> GateOutcome:
    """
    Check one generated surface against its recording and published delta.

    The published comparison is fetched through `fetch_published_comparison`,
    the gate's network and cache step; this function writes no repository
    file.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    recorded_path : Path
        The reviewed surface file to compare against.
    tool_version : str
        The pinned `cargo-public-api` version.
    cache : CacheEnvironment
        The injected environment and home directory for the published cache.

    Returns
    -------
    GateOutcome
        The structured outcome for this surface.
    """
    generated = _generated_listing(invocation, tool_version)
    if isinstance(generated, GateOutcome):
        return generated
    subject = GateSubject(invocation.configuration, recorded_path)
    published = fetch_published_comparison(invocation, cache)
    return _with_filesystem_guard(
        subject,
        lambda: _check(subject, generated, published),
    )


def _combine(outcomes: list[GateOutcome]) -> GateOutcome:
    """Combine per-surface outcomes into one report."""
    exit_code = max((outcome.exit_code for outcome in outcomes), default=EXIT_OK)
    reports = tuple(report for outcome in outcomes for report in outcome.reports)
    return GateOutcome(exit_code, reports)


def _for_each_surface(
    invocations: tuple[PublicApiInvocation, ...],
    run_one: cabc.Callable[[PublicApiInvocation, Path], GateOutcome],
) -> GateOutcome:
    """Run *run_one* for every configured surface and combine the outcomes."""
    return _combine([
        run_one(invocation, invocation.configuration.recorded_path(invocation.root))
        for invocation in invocations
    ])


def record_gates(
    invocations: tuple[PublicApiInvocation, ...],
    *,
    tool_version: str,
) -> GateOutcome:
    """
    Record one generated surface per configured invocation.

    Parameters
    ----------
    invocations : tuple[PublicApiInvocation, ...]
        One configured invocation per recorded surface.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    GateOutcome
        The combined exit status and reports.
    """
    return _for_each_surface(
        invocations,
        functools.partial(record_surface, tool_version=tool_version),
    )


def check_gates(
    invocations: tuple[PublicApiInvocation, ...],
    *,
    tool_version: str,
    cache: CacheEnvironment,
) -> GateOutcome:
    """
    Check one generated surface per configured invocation.

    Parameters
    ----------
    invocations : tuple[PublicApiInvocation, ...]
        One configured invocation per recorded surface.
    tool_version : str
        The pinned `cargo-public-api` version.
    cache : CacheEnvironment
        The injected environment and home directory for the published cache.

    Returns
    -------
    GateOutcome
        The combined exit status and reports.
    """
    outcomes: list[GateOutcome] = []
    for invocation in invocations:
        recorded_path = invocation.configuration.recorded_path(invocation.root)
        outcomes.append(
            check_surface(
                invocation,
                recorded_path,
                tool_version=tool_version,
                cache=cache,
            )
        )
    return _combine(outcomes)
