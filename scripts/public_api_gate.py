#!/usr/bin/env python3
"""
Orchestrate the recorded `rstest-bdd` public-API gate.

The gate has three inputs: the generated surface, the reviewed recording, and
the diff against the last published release. This module turns them into one
outcome with an exit status and the messages to print. It also owns the
recording write, which is the only operation allowed to change repository
files.

The subprocess boundary lives in :mod:`public_api_commands`, the comparison in
:mod:`public_api_surface`, and the command-line entry point in
:mod:`check_public_api`.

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

import typing as typ

from public_api_commands import (
    CommandError,
    PublicApiInvocation,
    ToolVersionError,
    check_tool_version,
    current_listing,
    published_diff,
)
from public_api_outcome import (
    EXIT_GATE_ERROR,
    EXIT_OK,
    EXIT_UNRECORDED,
    GateOutcome,
    GateSubject,
    GenerationError,
    PublishedComparison,
)
from public_api_surface import (
    PublishedDiff,
    PublishedDiffError,
    compare_surfaces,
    empty_listing,
    listing_lines,
    parse_published_diff,
    render_surface_diff,
)
from public_api_write import write_atomic

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def _prelude_lines(items: tuple[str, ...]) -> tuple[str, ...]:
    """Render the prelude-addition notice for *items*."""
    if not items:
        return ()
    listed = "".join(f"\n  {item}" for item in items)
    return (
        "prelude additions can break glob importers; record each in"
        " docs/CHANGELOG.md and re-check the admission bar in"
        " docs/developers-guide.md:" + listed,
    )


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
                (
                    f"replaced {subject.recorded_path}"
                    f" with {len(listing_lines(generated))} items;"
                    f" the previous recording could not be read for a count"
                    f" ({error})"
                ),
            ),
        )
    change = compare_surfaces(previous, generated)
    write_atomic(subject.recorded_path, _recorded_text(generated))
    verb = "updated" if previous else "created"
    messages = [
        (
            f"{verb} {subject.recorded_path}"
            f" with {len(listing_lines(generated))} items"
            f" ({len(change.added)} added, {len(change.removed)} removed)"
        ),
        *_prelude_lines(change.prelude_additions()),
    ]
    return GateOutcome(EXIT_OK, tuple(messages))


def _published_messages(
    subject: GateSubject,
    published: PublishedDiff,
) -> tuple[str, ...]:
    """Render the published-release summary and its prelude reminder."""
    baseline = subject.configuration.published_version
    return (
        published.summary(baseline),
        *_prelude_lines(published.prelude_additions()),
    )


def _unrecorded(
    subject: GateSubject,
    recorded: str,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Report a surface that differs from the reviewed recording."""
    change = compare_surfaces(recorded, generated)
    diff = render_surface_diff(
        recorded,
        generated,
        recorded_label=str(subject.recorded_path),
        generated_label="working tree",
    )
    messages = [
        (
            f"{subject.configuration.package} public API differs"
            " from the recorded surface:"
        ),
        diff,
        "If the change is deliberate, record it with `make update-public-api`",
        f"and commit {subject.recorded_path} with the change.",
        *_prelude_lines(change.prelude_additions()),
    ]
    if published.diff is not None:
        messages.extend(_published_messages(subject, published.diff))
    if published.failed:
        messages.append(
            f"the published-release comparison also failed: {published.failure_text}"
        )
        # A registry or parse failure is an execution failure, not an
        # unrecorded decision, so it raises the status to the gate-error code
        # even though the drift is reported too.
        return GateOutcome(EXIT_GATE_ERROR, tuple(messages))
    return GateOutcome(EXIT_UNRECORDED, tuple(messages))


def _recorded_status(
    subject: GateSubject,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Report success, or the failure that prevented the published check."""
    if published.failed:
        configuration = subject.configuration
        return GateOutcome(
            EXIT_GATE_ERROR,
            (
                published.failure_headline(
                    configuration.package, configuration.published_version
                ),
                published.failure_text,
            ),
        )
    summary = (
        published.diff.summary(subject.configuration.published_version)
        if published.diff is not None
        else "the published comparison produced no result"
    )
    messages = [
        (
            f"{subject.configuration.package} public API matches"
            f" {subject.recorded_path}"
            f" ({len(listing_lines(generated))} items); {summary}"
        ),
    ]
    if published.diff is not None:
        # The recording can match while the published release still lacks
        # prelude items; the review must see those additions on success too.
        messages.extend(_published_messages(subject, published.diff))
    return GateOutcome(EXIT_OK, tuple(messages))


def _check(
    subject: GateSubject,
    generated: str,
    published: PublishedComparison,
) -> GateOutcome:
    """Decide the outcome for a generated surface that is not being recorded."""
    if not subject.recorded_path.exists():
        return GateOutcome(
            EXIT_GATE_ERROR,
            (
                (
                    f"{subject.recorded_path}: recorded surface is missing;"
                    " run `make update-public-api` and commit the result"
                ),
            ),
        )
    recorded = subject.recorded_path.read_text(encoding="utf-8")
    if compare_surfaces(recorded, generated).is_empty():
        return _recorded_status(subject, generated, published)
    return _unrecorded(subject, recorded, generated, published)


def _generate(
    invocation: PublicApiInvocation,
    tool_version: str,
) -> str:
    """
    Run the pinned tool and return its listing.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    str
        The generated public-API listing.

    Raises
    ------
    GenerationError
        If the tool version is wrong or the listing cannot be produced. The
        caller converts it into the gate's error outcome, so the success path
        deals in one type.
    """
    try:
        check_tool_version(invocation, tool_version)
        return current_listing(invocation)
    except ToolVersionError as error:
        raise GenerationError((
            str(error),
            (
                "install the pinned tool with"
                " `cargo install cargo-public-api"
                f" --version {tool_version} --locked`"
            ),
        )) from error
    except CommandError as error:
        headline = (
            "could not run cargo-public-api; is the pinned tool installed?"
            if error.outcome == "could not be started"
            else f"could not run cargo-public-api: {error.outcome}"
        )
        raise GenerationError((
            headline,
            error.command,
            error.stderr or "(no standard error)",
        )) from error


def run_gates(
    invocations: tuple[PublicApiInvocation, ...],
    *,
    update: bool,
    tool_version: str,
) -> GateOutcome:
    """
    Run one gate pass per configured surface and combine the outcomes.

    Every surface is checked so a failure in one does not hide a decision
    needed in another; the combined status is the worst one seen, and the
    messages are concatenated in configuration order.

    Parameters
    ----------
    invocations : tuple[PublicApiInvocation, ...]
        One configured invocation per recorded surface.
    update : bool
        Whether to record each generated surface instead of checking it.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    GateOutcome
        The combined exit status and messages.
    """
    outcomes = [
        run_gate(
            invocation,
            invocation.configuration.recorded_path(invocation.root),
            update=update,
            tool_version=tool_version,
        )
        for invocation in invocations
    ]
    exit_code = max((outcome.exit_code for outcome in outcomes), default=EXIT_OK)
    messages = tuple(message for outcome in outcomes for message in outcome.messages)
    return GateOutcome(exit_code, messages)


def run_gate(
    invocation: PublicApiInvocation,
    recorded_path: Path,
    *,
    update: bool,
    tool_version: str,
) -> GateOutcome:
    """
    Run one complete public-API gate pass.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured `cargo public-api` invocation.
    recorded_path : Path
        The reviewed surface file.
    update : bool
        Whether to record the generated surface instead of checking it.
    tool_version : str
        The pinned `cargo-public-api` version.

    Returns
    -------
    GateOutcome
        The exit status and the messages to print.
    """
    try:
        generated = _generate(invocation, tool_version)
    except GenerationError as error:
        return GateOutcome(EXIT_GATE_ERROR, error.messages)
    if empty_listing(generated):
        return GateOutcome(
            EXIT_GATE_ERROR,
            ("cargo-public-api produced no public items; refusing an empty surface",),
        )
    subject = GateSubject(invocation.configuration, recorded_path)
    if update:
        return _with_filesystem_guard(
            subject,
            lambda: _record(subject, generated),
        )
    try:
        published = PublishedComparison(
            diff=parse_published_diff(published_diff(invocation))
        )
    except CommandError as error:
        published = PublishedComparison(error=error)
    except PublishedDiffError as error:
        published = PublishedComparison(
            parse_error=(
                f"could not parse the published diff for"
                f" {subject.configuration.package}: {error}"
            )
        )
    return _with_filesystem_guard(
        subject,
        lambda: _check(subject, generated, published),
    )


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
            (f"could not read or write {subject.recorded_path}: {error}",),
        )
