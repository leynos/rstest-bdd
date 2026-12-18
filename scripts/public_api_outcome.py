#!/usr/bin/env python3
"""
The value types one public-API gate run passes between its stages.

The gate combines a generated surface, a recording, a published diff, and a
possible failure into one outcome with an exit status. These small immutable
types keep that data explicit so the orchestration in :mod:`public_api_gate`
only decides what to do with them.
"""

import dataclasses
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

    from public_api_commands import CommandError
    from public_api_configuration import GateConfiguration
    from public_api_surface import PublishedDiff

EXIT_OK = 0
EXIT_UNRECORDED = 1
EXIT_GATE_ERROR = 2


@dataclasses.dataclass(frozen=True, slots=True)
class GateOutcome:
    """The exit status and messages one gate run produced.

    Attributes
    ----------
    exit_code : int
        The process status the gate returns.
    messages : tuple[str, ...]
        The report lines for that status.
    """

    exit_code: int
    messages: tuple[str, ...]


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
class PublishedComparison:
    """The published-release diff, or the failure that prevented it.

    `error` is a failed command; `parse_error` is output that ran but could not
    be read. Both are reported the same way, but a parse failure keeps the
    drift report so the review still sees the surface diff.

    Attributes
    ----------
    diff : PublishedDiff | None
        The parsed delta against the published baseline, when produced.
    error : CommandError | None
        The command failure, when the comparison could not run.
    parse_error : str | None
        Why captured output could not be parsed, when it was unreadable.
    """

    diff: PublishedDiff | None = None
    error: CommandError | None = None
    parse_error: str | None = None

    @property
    def failed(self) -> bool:
        """Whether the published comparison did not produce a diff."""
        return self.error is not None or self.parse_error is not None

    @property
    def failure_text(self) -> str:
        """The one published-comparison failure that occurred, rendered."""
        if self.error is not None:
            return self.error.stderr or self.error.command
        return self.parse_error or "the published diff could not be parsed"

    def failure_headline(self, package: str, baseline: str) -> str:
        """Name the failure without implying the wrong cause.

        Only a command that failed with a non-zero exit may be a registry or
        toolchain problem, so only that cause mentions the offline override.
        A timeout, a start failure, a surviving process tree, or an unusable
        cache directory names its own outcome; a parse failure names the
        comparison it could not read.

        Parameters
        ----------
        package : str
            The configured package whose comparison failed.
        baseline : str
            The published version the comparison targeted.

        Returns
        -------
        str
            The headline naming the failure and, for a non-zero command exit,
            the offline override.
        """
        if self.error is not None and self.error.outcome.startswith("failed with exit"):
            return (
                f"could not diff {package} against published {baseline};"
                " the gate needs registry access and sets"
                " CARGO_NET_OFFLINE=false for this command:"
            )
        if self.error is not None:
            return (
                f"could not diff {package} against published {baseline}:"
                f" {self.error.outcome}:"
            )
        return (
            f"could not read the published comparison for"
            f" {package} against published {baseline}:"
        )


class GenerationError(Exception):
    """The generated listing could not be produced; carries the gate messages.

    Attributes
    ----------
    messages : tuple[str, ...]
        The report lines explaining the generation failure.
    """

    def __init__(self, messages: tuple[str, ...]) -> None:
        """Record the messages the gate should print.

        Parameters
        ----------
        messages : tuple[str, ...]
            The report lines explaining the generation failure.
        """
        super().__init__(messages[0] if messages else "")
        self.messages = messages
