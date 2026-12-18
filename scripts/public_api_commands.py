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
a test starts. The published-release diff is the one check that must download a
crate from the registry, so this boundary sets `CARGO_NET_OFFLINE=false` for its
own children only; no other gate inherits the override.
"""

import dataclasses
import hashlib
import os
import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs fixed argv, never shell text.
import typing as typ
from pathlib import Path

from public_api_bounded import TreeSurvivedError, run_bounded
from public_api_timeout import CHILD_TIMEOUT_SECONDS

if typ.TYPE_CHECKING:
    from public_api_configuration import GateConfiguration

CONFIGURATION_PATH = Path("tools") / "public-api" / "gate.toml"
# Every recorded surface the gate checks by default, in report order. The
# facade records the `rstest_bdd` paths; the harness records the definitions
# those paths re-export with `#[doc(inline)]`, which rustdoc otherwise stops
# emitting under the facade.
CONFIGURATION_PATHS = ("gate.toml", "harness.toml", "patterns.toml")
STDERR_TAIL_LINES = 40
VERSION_TOKEN = re.compile(r"\b\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?\b")


@dataclasses.dataclass(frozen=True, slots=True)
class PublicApiInvocation:
    """One configured way of reaching `cargo public-api`.

    Attributes
    ----------
    root : Path
        Repository root the commands run in.
    cargo : str
        Cargo executable that dispatches the tool.
    toolchain : str
        Rust toolchain that supplies rustdoc JSON.
    configuration : GateConfiguration
        The reviewed settings for this surface.
    timeout : float
        Wall-clock bound in seconds for each child; a stall past it is a gate
        error rather than an indefinite wait.
    """

    root: Path
    cargo: str
    toolchain: str
    configuration: GateConfiguration
    timeout: float = CHILD_TIMEOUT_SECONDS

    def _feature_flags(self) -> tuple[str, ...]:
        """Return the Cargo feature selection forwarded to the tool."""
        flags: list[str] = []
        if self.configuration.all_features:
            flags.append("--all-features")
        if self.configuration.no_default_features:
            flags.append("--no-default-features")
        # One `--features` per name. A comma-joined value is copied verbatim
        # into the published dependency manifest as a single feature whose name
        # contains a comma, so the published comparison fails.
        for feature in self.configuration.features:
            flags.extend(("--features", feature))
        return tuple(flags)

    def base_argv(self) -> tuple[str, ...]:
        """Return the argv shared by the listing and diff operations."""
        return (
            self.cargo,
            f"+{self.toolchain}",
            "public-api",
            "--color",
            "never",
            "-p",
            self.configuration.package,
            *self._feature_flags(),
        )

    def version_argv(self) -> tuple[str, ...]:
        """Return the argv that reports the installed tool version."""
        return (self.cargo, f"+{self.toolchain}", "public-api", "--version")

    def _cache_base(self) -> Path:
        """Return a cache root guaranteed to be outside this workspace.

        An XDG root is used only when absolute and outside the workspace; a
        relative or in-workspace value would make the downloader manifest
        unpredictable or an unlisted member. The home cache is the validated
        fallback because home can sit inside the workspace.

        Returns
        -------
        Path
            An absolute cache root outside the workspace.

        Raises
        ------
        PublishedTargetDirectoryError
            If no cache root outside the workspace can be determined.
        """
        workspace = self.root.resolve()
        xdg = os.environ.get("XDG_CACHE_HOME")
        if xdg:
            candidate = Path(xdg)
            if candidate.is_absolute() and not _is_within_workspace(
                candidate, workspace
            ):
                return candidate
        try:
            home = Path.home()
        except RuntimeError as error:
            detail = f"the home directory is unavailable ({error})"
            raise PublishedTargetDirectoryError(workspace, detail) from error
        cache = home / ".cache"
        if not cache.is_absolute() or _is_within_workspace(cache, workspace):
            detail = (
                f"the default cache directory {cache} is not an absolute path"
                " outside the workspace"
            )
            raise PublishedTargetDirectoryError(workspace, detail)
        return cache

    def published_target_dir(self) -> Path:
        """Return this selection's build root for the published comparison.

        `cargo-public-api` writes its downloader manifest under
        ``<target-dir>/cargo-public-api/build-root-for-published-crates``,
        keyed by crate name and version alone. Two runs with different feature
        selections would otherwise overwrite each other's manifest, so the
        target directory is keyed by the feature selection. It is stable across
        runs, so repeated builds with the same selection stay incremental.

        The directory stays outside the repository because the downloader
        manifest is a standalone Cargo package; inside the workspace Cargo
        rejects it as not being a member.

        Returns
        -------
        Path
            The build root for this selection's published comparison.
        """
        configuration = self.configuration
        selection = "\n".join((
            f"all-features={configuration.all_features}",
            f"no-default-features={configuration.no_default_features}",
            *configuration.features,
        ))
        digest = hashlib.sha256(selection.encode("utf-8")).hexdigest()[:16]
        return self._cache_base() / "rstest-bdd-public-api" / digest

    def diff_argv(self) -> tuple[str, ...]:
        """Return the argv that diffs against the published release.

        Returns
        -------
        tuple[str, ...]
            The fixed `cargo public-api diff` argv for this selection.
        """
        base_argv = self.base_argv()
        try:
            target = self.published_target_dir()
        except PublishedTargetDirectoryError as error:
            failure = CommandError.with_outcome(
                mode="diff",
                argv=(*base_argv, "diff", self.configuration.published_version),
                stderr=str(error),
                outcome="could not choose a published build directory",
            )
            raise failure from error
        return (
            *base_argv,
            "--target-dir",
            str(target),
            "diff",
            self.configuration.published_version,
        )


class PublishedTargetDirectoryError(RuntimeError):
    """No cache root outside the workspace could be chosen for the diff."""

    def __init__(self, workspace: Path, detail: str) -> None:
        """Name the workspace and the reason its cache root is unusable."""
        super().__init__(
            f"could not choose a cache directory outside {workspace}: {detail};"
            " set XDG_CACHE_HOME to an absolute directory outside the workspace"
        )


def _is_within_workspace(candidate: Path, workspace: Path) -> bool:
    """Return whether *candidate* resolves to *workspace* or below it."""
    return candidate.resolve().is_relative_to(workspace)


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
        returncode: int | None,
        stderr: str,
    ) -> None:
        """Record the operation, its argv, the exit status, and standard error."""
        outcome = (
            "could not be started"
            if returncode is None
            else f"failed with exit {returncode}"
        )
        super().__init__(f"{mode} command {outcome}: {' '.join(argv)}")
        self.mode = mode
        self.argv = argv
        self.returncode = returncode
        self.stderr = stderr
        self.outcome = outcome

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
        error = cls(mode=mode, argv=argv, returncode=None, stderr=stderr)
        error.outcome = outcome
        error.args = (f"{mode} command {outcome}: {' '.join(argv)}",)
        return error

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


def _stderr_tail(stderr: str) -> str:
    """Return the last lines of standard error, bounded for a report."""
    lines = stderr.replace("\r\n", "\n").replace("\r", "\n").splitlines()
    return "\n".join(lines[-STDERR_TAIL_LINES:])


def _run(invocation: PublicApiInvocation, argv: tuple[str, ...], mode: str) -> str:
    """Run one fixed argv under the wall-clock bound and return its stdout."""
    environment = os.environ.copy()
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
            returncode=None,
            stderr=f"could not start the command: {error}",
        ) from error
    except (subprocess.TimeoutExpired, TreeSurvivedError) as error:
        # A timeout is a gate error, not an indefinite wait. When the tree
        # could not be confirmed gone, its own message says so; otherwise the
        # bound that fired is named.
        detail = (
            f"the process tree could not be confirmed gone: {error}"
            if isinstance(error, TreeSurvivedError)
            else f"timed out after {invocation.timeout:g}s;"
            " the command's process tree was terminated"
        )
        outcome = (
            "timed out and left a surviving process tree"
            if isinstance(error, TreeSurvivedError)
            else "timed out"
        )
        raise CommandError.with_outcome(
            mode=mode,
            argv=argv,
            stderr=detail,
            outcome=outcome,
        ) from error
    if completed.returncode != 0:
        raise CommandError(
            mode=mode,
            argv=argv,
            returncode=completed.returncode,
            stderr=_stderr_tail(completed.stderr),
        )
    return completed.stdout


def _reported_version(output: str) -> str:
    """Return the version stated on a cargo-public-api line of *output*."""
    for line in output.splitlines():
        if "public-api" in line:
            match = VERSION_TOKEN.search(line)
            if match is not None:
                return match.group(0)
    return ""


def check_tool_version(invocation: PublicApiInvocation, expected: str) -> None:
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


def current_listing(invocation: PublicApiInvocation) -> str:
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


def published_diff(invocation: PublicApiInvocation) -> str:
    """
    Return the public-API diff against the configured published release.

    Parameters
    ----------
    invocation : PublicApiInvocation
        The configured invocation.

    Returns
    -------
    str
        Standard output from `cargo public-api diff`. A non-zero exit, including
        a registry failure that prevents the published crate being fetched,
        propagates as ``CommandError`` from :func:`_run`.
    """
    return _run(invocation, invocation.diff_argv(), "diff")
