#!/usr/bin/env python3
"""Named failures raised by the fixture-cache warm-up driver.

A warm-up failure must identify the command that failed, the directory it ran
in, and a bounded tail of its output so an operator can reproduce the failure
without reading a raw environment dump. Keeping the error type in its own small
module lets every driver module raise the same shape without import cycles.
"""

import dataclasses
import shlex
import typing as typ

#: Maximum characters of child output retained in a failure message.
OUTPUT_TAIL_LIMIT = 16_384


@dataclasses.dataclass(slots=True)
class WarmupError(RuntimeError):
    """A warm-up step that could not be completed.

    Parameters
    ----------
    message : str
        Human-readable description of the failure.
    command : tuple[str, ...] | None
        The argv of the command that failed, when one was run.
    cwd : str | None
        The directory the command ran in.
    output : str | None
        Bounded captured output from the command.
    """

    message: str
    command: tuple[str, ...] | None = None
    cwd: str | None = None
    output: str | None = None

    def __str__(self) -> str:
        """Return the failure with its named command, output tail and notes."""
        parts = [self.message]
        if self.command:
            parts.append(f"command: {shlex.join(self.command)}")
        if self.cwd:
            parts.append(f"cwd: {self.cwd}")
        if self.output:
            parts.append(f"output:\n{self.output[-OUTPUT_TAIL_LIMIT:]}")
        parts.extend(f"note: {note}" for note in getattr(self, "__notes__", ()))
        return "\n".join(parts)


def fail(
    message: str,
    command: tuple[str, ...] | None = None,
    cwd: str | None = None,
    output: str | None = None,
) -> typ.Never:
    """Raise :class:`WarmupError` with the supplied context.

    Parameters
    ----------
    message : str
        What went wrong.
    command : tuple[str, ...] | None
        The argv of the failed command, when one exists.
    cwd : str | None
        The command's working directory, when known.
    output : str | None
        Bounded command output, when captured.

    Raises
    ------
    WarmupError
        Always, carrying the supplied context.
    """
    raise WarmupError(message, command, cwd, output)


def named_command_error(
    message: str,
    argv: tuple[str, ...],
    cwd: str,
    output: str = "",
) -> WarmupError:
    """Build a failure that names *argv*, *cwd*, and bounded *output*.

    Parameters
    ----------
    message : str
        What went wrong.
    argv : tuple[str, ...]
        The command vector that produced the failure.
    cwd : str
        The working directory of the command.
    output : str
        Captured output, truncated to the tail by :class:`WarmupError`.

    Returns
    -------
    WarmupError
        The populated failure value.
    """
    return WarmupError(message, argv, cwd, output or None)


def fail_command(
    message: str, argv: tuple[str, ...], cwd: str, output: str = ""
) -> typ.Never:
    """Raise a named-command :class:`WarmupError`.

    Parameters
    ----------
    message : str
        What went wrong.
    argv : tuple[str, ...]
        The failed command vector.
    cwd : str
        The command's working directory.
    output : str
        Captured output, retained only as its bounded tail.

    Raises
    ------
    WarmupError
        Always, naming the command.
    """
    raise WarmupError(message, argv, cwd, output or None)
