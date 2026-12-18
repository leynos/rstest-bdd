#!/usr/bin/env python3
"""
The value types one public-API gate run passes between its stages.

The gate combines a generated surface, a recording, a published diff, and a
possible failure into a structured outcome with an exit status. Decision code
in :mod:`public_api_gate` returns these data records; :mod:`public_api_report`
renders them into human-readable messages for :mod:`check_public_api`.
"""

import dataclasses
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

    from public_api_commands import CommandError
    from public_api_configuration import GateConfiguration
    from public_api_surface import PublishedDiff, PublishedDiffError

EXIT_OK = 0
EXIT_UNRECORDED = 1
EXIT_GATE_ERROR = 2


@dataclasses.dataclass(frozen=True, slots=True)
class GateSubject:
    """The configuration and reviewed surface one gate run checks.

    Attributes
    ----------
    configuration : GateConfiguration
        The package, baseline, and feature selection under review.
    recorded_path : Path
        The reviewed public-API recording for that surface.
    """

    configuration: GateConfiguration
    recorded_path: Path


@dataclasses.dataclass(frozen=True, slots=True)
class ToolVersionFailure:
    """The installed `cargo-public-api` is not the pinned version."""

    expected: str
    found: str
    pinned: str


@dataclasses.dataclass(frozen=True, slots=True)
class ListingFailure:
    """The listing command could not produce a surface."""

    outcome: str
    command: str
    stderr: str


type GenerationFailure = ToolVersionFailure | ListingFailure


class GenerationError(Exception):
    """The generated listing could not be produced; carries a structured failure."""

    def __init__(self, failure: GenerationFailure) -> None:
        """Record the failure the gate should report."""
        super().__init__(failure)
        self.failure = failure


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedCommandFailure:
    """The published diff command failed before producing output."""

    error: CommandError


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedParseFailure:
    """The published diff output could not be parsed."""

    error: PublishedDiffError


type PublishedFailure = PublishedCommandFailure | PublishedParseFailure


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedComparison:
    """The published-release diff, or the failure that prevented it.

    Attributes
    ----------
    diff : PublishedDiff | None
        The parsed delta against the published baseline, when produced.
    failure : PublishedFailure | None
        The command or parse failure, when the comparison did not run cleanly.
    """

    diff: PublishedDiff | None = None
    failure: PublishedFailure | None = None

    @property
    def failed(self) -> bool:
        """Whether the published comparison did not produce a diff."""
        return self.failure is not None


@dataclasses.dataclass(frozen=True, slots=True)
class RecordedSurface:
    """A recording was written from the generated surface."""

    recorded_path: Path
    item_count: int
    added: int
    removed: int
    prelude_additions: tuple[str, ...]
    created: bool


@dataclasses.dataclass(frozen=True, slots=True)
class ReplacedRecording:
    """An unreadable recording was replaced without a previous count."""

    recorded_path: Path
    item_count: int
    previous_error: str


@dataclasses.dataclass(frozen=True, slots=True)
class MatchingSurface:
    """The generated surface matches its recording and was compared."""

    package: str
    recorded_path: Path
    item_count: int
    baseline: str
    published: PublishedComparison


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedComparisonFailed:
    """The recording matched, but the published comparison failed."""

    package: str
    baseline: str
    failure: PublishedFailure


@dataclasses.dataclass(frozen=True, slots=True)
class DifferingSurface:
    """The generated surface differs from its recording and was compared."""

    package: str
    recorded_path: Path
    recorded: str
    generated: str
    prelude_additions: tuple[str, ...]
    baseline: str
    published: PublishedComparison


@dataclasses.dataclass(frozen=True, slots=True)
class MissingRecording:
    """The reviewed recording does not exist."""

    recorded_path: Path


@dataclasses.dataclass(frozen=True, slots=True)
class EmptyListing:
    """The listing command produced no public items."""


@dataclasses.dataclass(frozen=True, slots=True)
class FilesystemFailure:
    """Reading or writing the recording failed."""

    recorded_path: Path
    error: str


type GateReport = (
    RecordedSurface
    | ReplacedRecording
    | MatchingSurface
    | PublishedComparisonFailed
    | DifferingSurface
    | MissingRecording
    | EmptyListing
    | GenerationFailure
    | FilesystemFailure
)


@dataclasses.dataclass(frozen=True, slots=True)
class GateOutcome:
    """The exit status and structured reports one gate run produced.

    Attributes
    ----------
    exit_code : int
        The process status the gate returns.
    reports : tuple[GateReport, ...]
        The structured findings the CLI renders in order.
    """

    exit_code: int
    reports: tuple[GateReport, ...]
