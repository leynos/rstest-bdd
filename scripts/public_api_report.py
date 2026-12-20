"""Render structured public-API gate outcomes for the operator.

The gate's decision functions return the data records defined in
:mod:`public_api_outcome`. This module turns them into the human-readable
lines printed by :mod:`check_public_api`, so report wording lives at the
command-line edge rather than in the decisions that produce it.
"""

import sys
import typing as typ

from public_api_outcome import (
    DifferingSurface,
    EmptyListing,
    FilesystemFailure,
    GateOutcome,
    GateReport,
    ListingFailure,
    MatchingSurface,
    MissingRecording,
    PublishedCommandFailure,
    PublishedComparisonFailed,
    PublishedParseFailure,
    RecordedSurface,
    ReplacedRecording,
    ToolVersionFailure,
)
from public_api_surface import render_surface_diff

if typ.TYPE_CHECKING:
    from public_api_commands import CommandError
    from public_api_surface import PublishedDiff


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


def _published_summary(diff: PublishedDiff, baseline: str) -> str:
    """Render one line counting the delta against *baseline*."""
    return (
        f"compared with published {baseline}: "
        f"{len(diff.added)} added, {len(diff.removed)} removed, "
        f"{len(diff.changed)} changed"
    )


def _published_messages(
    baseline: str,
    diff: PublishedDiff,
) -> tuple[str, ...]:
    """Render the published-release summary and its prelude reminder."""
    return (
        _published_summary(diff, baseline),
        *_prelude_lines(diff.prelude_additions()),
    )


def _render_recording(
    report: RecordedSurface | ReplacedRecording | FilesystemFailure,
) -> tuple[str, ...]:
    """Render a recording write, a replacement, or a filesystem failure."""
    match report:
        case RecordedSurface():
            verb = "created" if report.created else "updated"
            return (
                (
                    f"{verb} {report.recorded_path}"
                    f" with {report.item_count} items"
                    f" ({report.added} added, {report.removed} removed)"
                ),
                *_prelude_lines(report.prelude_additions),
            )
        case ReplacedRecording():
            return (
                (
                    f"replaced {report.recorded_path}"
                    f" with {report.item_count} items;"
                    " the previous recording could not be read for a count"
                    f" ({report.previous_error})"
                ),
            )
        case FilesystemFailure():
            return (f"could not read or write {report.recorded_path}: {report.error}",)


def _render_structural(
    report: MissingRecording | EmptyListing,
) -> tuple[str, ...]:
    """Render a missing recording or an empty listing."""
    match report:
        case MissingRecording():
            return (
                (
                    f"{report.recorded_path}: recorded surface is missing;"
                    " run `make update-public-api` and commit the result"
                ),
            )
        case EmptyListing():
            return (
                (
                    "cargo-public-api produced no public items;"
                    " refusing an empty surface"
                ),
            )


def _render_generation(
    report: ToolVersionFailure | ListingFailure,
) -> tuple[str, ...]:
    """Render a tool-version mismatch or a listing failure."""
    match report:
        case ToolVersionFailure():
            return (
                (
                    f"cargo-public-api {report.expected} is required,"
                    f" found {report.found or 'nothing'}"
                ),
                (
                    "install the pinned tool with"
                    " `cargo install cargo-public-api"
                    f" --version {report.pinned} --locked`"
                ),
            )
        case ListingFailure():
            headline = (
                "could not run cargo-public-api; is the pinned tool installed?"
                if report.outcome == "could not be started"
                else f"could not run cargo-public-api: {report.outcome}"
            )
            return (
                headline,
                report.command,
                report.stderr or "(no standard error)",
            )


def _command_headline(
    error: CommandError,
    package: str,
    baseline: str,
) -> str:
    """Render the failure headline for a failed published command."""
    if error.outcome.startswith("failed with exit"):
        return (
            f"could not diff {package} against published {baseline};"
            " the gate needs registry access and sets"
            " CARGO_NET_OFFLINE=false for this command:"
        )
    return f"could not diff {package} against published {baseline}: {error.outcome}:"


def _render_published_failure(
    failure: PublishedCommandFailure | PublishedParseFailure,
    *,
    package: str,
    baseline: str,
) -> tuple[str, ...]:
    """Render a published-comparison command or parse failure."""
    match failure:
        case PublishedCommandFailure(error=error):
            return (
                _command_headline(error, package, baseline),
                error.stderr or error.command,
            )
        case PublishedParseFailure(error=error):
            return (
                (
                    "could not read the published comparison for"
                    f" {package} against published {baseline}:"
                ),
                f"could not parse the published diff for {package}: {error}",
            )


def _render_surface(
    report: MatchingSurface | PublishedComparisonFailed | DifferingSurface,
) -> tuple[str, ...]:
    """Render a matching, failing, or differing surface outcome."""
    match report:
        case MatchingSurface():
            return _render_matching(report)
        case PublishedComparisonFailed():
            return _render_published_failure(
                report.failure,
                package=report.package,
                baseline=report.baseline,
            )
        case DifferingSurface():
            return _render_differing(report)


def _render_matching(report: MatchingSurface) -> tuple[str, ...]:
    """Render a matching surface and its published delta."""
    diff = report.published.diff
    summary = (
        _published_summary(diff, report.baseline)
        if diff is not None
        else "the published comparison produced no result"
    )
    messages = [
        (
            f"{report.package} public API matches {report.recorded_path}"
            f" ({report.item_count} items); {summary}"
        ),
    ]
    if diff is not None:
        # The recording can match while the published release still lacks
        # prelude items; the review must see those additions on success too.
        messages.extend(_published_messages(report.baseline, diff))
    return tuple(messages)


def _render_differing(report: DifferingSurface) -> tuple[str, ...]:
    """Render a differing surface, its diff, and the published outcome."""
    messages = [
        f"{report.package} public API differs from the recorded surface:",
        render_surface_diff(
            report.recorded,
            report.generated,
            recorded_label=str(report.recorded_path),
            generated_label="working tree",
        ),
        "If the change is deliberate, record it with `make update-public-api`",
        f"and commit {report.recorded_path} with the change.",
        *_prelude_lines(report.prelude_additions),
    ]
    diff = report.published.diff
    failure = report.published.failure
    if diff is not None:
        messages.extend(_published_messages(report.baseline, diff))
    if failure is not None:
        failure_lines = _render_published_failure(
            failure,
            package=report.package,
            baseline=report.baseline,
        )
        messages.append("the published-release comparison also failed:")
        messages.extend(failure_lines)
    return tuple(messages)


def render_report(report: GateReport) -> tuple[str, ...]:
    """Render one structured gate report into its printable lines.

    Parameters
    ----------
    report : GateReport
        The structured report to render.

    Returns
    -------
    tuple[str, ...]
        The human-readable lines for *report*, in display order.
    """
    match report:
        case RecordedSurface() | ReplacedRecording() | FilesystemFailure():
            return _render_recording(report)
        case MissingRecording() | EmptyListing():
            return _render_structural(report)
        case ToolVersionFailure() | ListingFailure():
            return _render_generation(report)
        case MatchingSurface() | PublishedComparisonFailed() | DifferingSurface():
            return _render_surface(report)


def emit_outcome(outcome: GateOutcome) -> None:
    """Print an outcome to standard output on success or stderr on failure.

    Parameters
    ----------
    outcome : GateOutcome
        The exit status and structured reports to print.
    """
    stream = sys.stdout if outcome.exit_code == 0 else sys.stderr
    for report in outcome.reports:
        for message in render_report(report):
            print(message, file=stream)
