#!/usr/bin/env python3
"""
Run the pinned `cargo public-api` commands for the `rstest-bdd` API gate.

The gate shells out to one fixed argv per operation: a version query, a listing
of the working tree, and a diff against the last published release. This module
owns that process boundary, including the one environment override the gate
needs and the wall-clock bound each child runs under, and turns a non-zero exit
or a timeout into an error carrying the tail of standard error. The comparison
lives in :mod:`public_api_surface`, bounded execution in
:mod:`public_api_bounded`, and the entry point in :mod:`check_public_api`.

The repository's Cargo configuration sets `CARGO_NET_OFFLINE` for every process
a test starts. The working-tree listing can access the network when Cargo needs
missing dependencies, and the published-release diff may download a crate from
the registry, so this boundary sets `CARGO_NET_OFFLINE=false` for all of the
gate's children. The injected invocation environment is copied for each child;
no ambient process environment is read here. The listing builds rustdoc JSON
in Cargo's target and cache directories; the published diff uses its separate
published-comparison cache. No process outside the gate's children inherits the
override.
"""

import dataclasses
import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs fixed argv, never shell text.
import typing as typ
from pathlib import Path

from public_api_bounded import TreeSurvivedError, run_bounded
from public_api_cache import CacheEnvironment, PublishedTargetDirectoryError

if typ.TYPE_CHECKING:
    from public_api_invocation import PublicApiInvocation

CONFIGURATION_PATH = Path("tools") / "public-api" / "gate.toml"
# Every recorded surface the gate checks by default, in report order. The
# facade records the `rstest_bdd` paths; the harness records the definitions
# those paths re-export with `#[doc(inline)]`, which rustdoc otherwise stops
# emitting under the facade.
CONFIGURATION_PATHS = ("gate.toml", "harness.toml", "patterns.toml")
STDERR_TAIL_LINES = 40
VERSION_TOKEN = re.compile(r"\b\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?\b")


@dataclasses.dataclass(frozen=True, slots=True)
class CommandFailure:
    """How one command failed, for an error report."""

    outcome: str
    returncode: int | None = None

    @classmethod
    def from_exit(cls, returncode: int) -> typ.Self:
        """Return the failure for a child that exited with *returncode*."""
        return cls(outcome=f"failed with exit {returncode}", returncode=returncode)


class CommandError(Exception):
    """A `cargo public-api` invocation failed, either at start or by exit.

    This is a plain exception, not a dataclass: Python assigns `__traceback__`
    and `__context__` on the instance when it raises the exception, which a
    frozen dataclass forbids. The fields are set in `__init__` instead.
    """

    def __init__(
        self,
        *,
        mode: str,
        argv: tuple[str, ...],
        stderr: str,
        failure: CommandFailure,
    ) -> None:
        """Record the operation, its argv, the failure, and standard error."""
        super().__init__(f"{mode} command {failure.outcome}: {' '.join(argv)}")
        self.mode = mode
        self.argv = argv
        self.returncode = failure.returncode
        self.stderr = stderr
        self.outcome = failure.outcome

    @classmethod
    def with_outcome(
        cls,
        *,
        mode: str,
        argv: tuple[str, ...],
        stderr: str,
        outcome: str,
    ) -> typ.Self:
        """Build a status-less failure whose outcome is stated explicitly."""
        return cls(
            mode=mode,
            argv=argv,
            stderr=stderr,
            failure=CommandFailure(outcome=outcome),
        )

    @property
    def command(self) -> str:
        """The invocation as one printable line."""
        return " ".join(self.argv)


class ToolVersionError(RuntimeError):
    """The installed `cargo-public-api` is not the pinned version."""

    def __init__(self, expected: str, found: str) -> None:
        """Record the expected and observed versions."""
        super().__init__(
            f"cargo-public-api {expected} is required, found {found or 'nothing'}"
        )
        self.expected = expected
        self.found = found


def _stderr_tail(stderr: str) -> str:
    """Return the last lines of standard error, bounded for a report."""
    lines = stderr.replace("\r\n", "\n").replace("\r", "\n").splitlines()
    return "\n".join(lines[-STDERR_TAIL_LINES:])


def _run(invocation: PublicApiInvocation, argv: tuple[str, ...], mode: str) -> str:
    """Run one fixed argv under the wall-clock bound and return its stdout."""
    environment = dict(invocation.environment)
    environment["CARGO_NET_OFFLINE"] = "false"
    environment["CARGO_TERM_COLOR"] = "never"
    try:
        # The listing builds rustdoc JSON and the published diff may fetch a
        # crate, so either can stall on something outside this repository.
        # `run_bounded` ends the child's tree at the deadline and reports a
        # timeout, which becomes the documented gate error below rather than
        # an indefinite wait. It decodes as UTF-8 regardless of host locale,
        # so a locale-encoded listing cannot report a false unrecorded change.
        completed = run_bounded(
            argv, cwd=invocation.root, env=environment, timeout=invocation.timeout
        )
    except OSError as error:
        # A missing or unexecutable `--cargo` never yields a status, so the
        # failure would otherwise escape as an uncaught exception instead of
        # the documented gate-error exit. Report it like any other failure.
        raise CommandError(
            mode=mode,
            argv=argv,
            stderr=f"could not start the command: {error}",
            failure=CommandFailure(outcome="could not be started"),
        ) from error
    except (subprocess.TimeoutExpired, TreeSurvivedError) as error:
        raise _bounded_failure(invocation, argv, mode, error) from error
    if completed.returncode != 0:
        raise CommandError(
            mode=mode,
            argv=argv,
            stderr=_stderr_tail(completed.stderr),
            failure=CommandFailure.from_exit(completed.returncode),
        )
    return completed.stdout


def _bounded_failure(
    invocation: PublicApiInvocation,
    argv: tuple[str, ...],
    mode: str,
    error: subprocess.TimeoutExpired | TreeSurvivedError,
) -> CommandError:
    """Return the gate error for a timeout or unconfirmed cleanup.

    A timeout is a gate error, not an indefinite wait. Cleanup can also fail
    after an interrupt or a stalled Windows pipe reader, so an unconfirmed
    cleanup is reported without asserting its cause or that the tree survived.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The invocation whose timeout bound is named for a timeout.
    argv : tuple[str, ...]
        The command that failed.
    mode : str
        The gate operation name.
    error : subprocess.TimeoutExpired | TreeSurvivedError
        The bounded-run failure to translate.

    Returns
    -------
    CommandError
        The gate error carrying the failure detail and outcome.
    """
    if isinstance(error, TreeSurvivedError):
        detail = f"cleanup could not be confirmed: {error}"
        outcome = "cleanup could not be confirmed"
    else:
        detail = (
            f"timed out after {invocation.timeout:g}s;"
            " the command's process tree was terminated"
        )
        outcome = "timed out"
    return CommandError.with_outcome(
        mode=mode,
        argv=argv,
        stderr=detail,
        outcome=outcome,
    )


def _reported_version(output: str) -> str:
    """Return the version stated on a cargo-public-api line of *output*."""
    for line in output.splitlines():
        if "public-api" in line:
            match = VERSION_TOKEN.search(line)
            if match is not None:
                return match.group(0)
    return ""


def run_version_query(invocation: PublicApiInvocation, expected: str) -> None:
    """
    Verify that the installed `cargo-public-api` is the pinned version.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured invocation.
    expected : str
        The version the recorded surface was generated with.

    Raises
    ------
    ToolVersionError
        If the reported version differs from *expected*. A failed query
        propagates as ``CommandError`` from :func:`_run`.
    """
    output = _run(invocation, invocation.version_argv(), "version")
    found = _reported_version(output)
    if found != expected:
        raise ToolVersionError(expected, found)


def run_listing(invocation: PublicApiInvocation) -> str:
    """
    Return the public API of the working tree.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured invocation.

    Returns
    -------
    str
        Standard output from `cargo public-api`. A non-zero exit propagates as
        ``CommandError`` from :func:`_run`.
    """
    return _run(invocation, invocation.base_argv(), "listing")


def run_published_diff(invocation: PublicApiInvocation, cache: CacheEnvironment) -> str:
    """
    Return the public-API diff against the configured published release.

    Resolves the published build directory before running the command, so the
    pure :meth:`PublicApiInvocation.diff_argv` receives a concrete target.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured invocation.
    cache : CacheEnvironment
        The injected environment and home directory used to choose the target.

    Returns
    -------
    str
        Standard output from `cargo public-api diff`.

    Raises
    ------
    CommandError
        If no published build directory can be chosen, or the command fails to
        start, exits non-zero, times out, or its cleanup cannot be confirmed.
    """
    try:
        target_dir = invocation.published_target_dir(cache)
    except PublishedTargetDirectoryError as error:
        raise CommandError(
            mode="diff",
            argv=(
                *invocation.base_argv(),
                "diff",
                invocation.configuration.published_version,
            ),
            stderr=str(error),
            failure=CommandFailure(
                outcome="could not choose a published build directory"
            ),
        ) from error
    return _run(invocation, invocation.diff_argv(target_dir), "diff")
