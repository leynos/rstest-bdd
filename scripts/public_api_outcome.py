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
    """The installed `cargo-public-api` is not the pinned version.

    Attributes
    ----------
    expected : str
        The version the gate requires.
    found : str
        The version reported by the installed tool, or an empty string.
    pinned : str
        The version named in the install remedy.
    """

    expected: str
    found: str
    pinned: str


@dataclasses.dataclass(frozen=True, slots=True)
class ListingFailure:
    """The listing command could not produce a surface.

    Attributes
    ----------
    outcome : str
        The failure category reported by the command boundary.
    command : str
        The command line that was attempted.
    stderr : str
        Bounded standard error captured from the command.
    """

    outcome: str
    command: str
    stderr: str


type GenerationFailure = ToolVersionFailure | ListingFailure


class GenerationError(Exception):
    """The generated listing could not be produced; carries a structured failure.

    Attributes
    ----------
    failure : GenerationFailure
        The structured reason the listing was not produced.
    """

    def __init__(self, failure: GenerationFailure) -> None:
        """Record the failure the gate should report.

        Parameters
        ----------
        failure : GenerationFailure
            The structured reason the listing was not produced.
        """
        super().__init__(failure)
        self.failure = failure


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedCommandFailure:
    """The published diff command failed before producing output.

    Attributes
    ----------
    error : CommandError
        The command failure with its outcome, argv, and captured stderr.
    """

    error: CommandError


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedParseFailure:
    """The published diff output could not be parsed.

    Attributes
    ----------
    error : PublishedDiffError
        The structured parse or structure error.
    """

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
    """A recording was written from the generated surface.

    Attributes
    ----------
    recorded_path : Path
        The recording that was created or replaced.
    item_count : int
        The number of public items recorded.
    added : int
        The number of items added relative to the previous recording.
    removed : int
        The number of items removed relative to the previous recording.
    prelude_additions : tuple[str, ...]
        The prelude items added by this recording.
    created : bool
        Whether the recording did not exist before this write.
    """

    recorded_path: Path
    item_count: int
    added: int
    removed: int
    prelude_additions: tuple[str, ...]
    created: bool


@dataclasses.dataclass(frozen=True, slots=True)
class ReplacedRecording:
    """An unreadable recording was replaced without a previous count.

    Attributes
    ----------
    recorded_path : Path
        The recording that was replaced.
    item_count : int
        The number of public items recorded.
    previous_error : str
        The error that prevented reading the previous recording.
    """

    recorded_path: Path
    item_count: int
    previous_error: str


@dataclasses.dataclass(frozen=True, slots=True)
class MatchingSurface:
    """The generated surface matches its recording and was compared.

    Attributes
    ----------
    package : str
        The package whose surface matched.
    recorded_path : Path
        The reviewed recording that matched.
    item_count : int
        The number of public items in the surface.
    baseline : str
        The published version the surface was compared against.
    published : PublishedComparison
        The published delta or the failure that prevented it.
    """

    package: str
    recorded_path: Path
    item_count: int
    baseline: str
    published: PublishedComparison


@dataclasses.dataclass(frozen=True, slots=True)
class PublishedComparisonFailed:
    """The recording matched, but the published comparison failed.

    Attributes
    ----------
    package : str
        The package whose published comparison failed.
    baseline : str
        The published version the surface was compared against.
    failure : PublishedFailure
        The command or parse failure that prevented the comparison.
    """

    package: str
    baseline: str
    failure: PublishedFailure


@dataclasses.dataclass(frozen=True, slots=True)
class DifferingSurface:
    """The generated surface differs from its recording and was compared.

    Attributes
    ----------
    package : str
        The package whose surface differs.
    recorded_path : Path
        The reviewed recording that differed.
    recorded : str
        The contents of the reviewed recording.
    generated : str
        The generated working-tree surface.
    prelude_additions : tuple[str, ...]
        The prelude items added by the surface change.
    baseline : str
        The published version the surface was compared against.
    published : PublishedComparison
        The published delta or the failure that prevented it.
    """

    package: str
    recorded_path: Path
    recorded: str
    generated: str
    prelude_additions: tuple[str, ...]
    baseline: str
    published: PublishedComparison


@dataclasses.dataclass(frozen=True, slots=True)
class MissingRecording:
    """The reviewed recording does not exist.

    Attributes
    ----------
    recorded_path : Path
        The path that was expected to hold the recording.
    """

    recorded_path: Path


@dataclasses.dataclass(frozen=True, slots=True)
class EmptyListing:
    """The listing command produced no public items."""


@dataclasses.dataclass(frozen=True, slots=True)
class FilesystemFailure:
    """Reading or writing the recording failed.

    Attributes
    ----------
    recorded_path : Path
        The recording path whose access failed.
    error : str
        The filesystem error text.
    """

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
