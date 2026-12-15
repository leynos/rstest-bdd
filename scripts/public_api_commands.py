#!/usr/bin/env python3
"""
Run the pinned `cargo public-api` commands for the `rstest-bdd` API gate.

The gate shells out to one fixed argv per operation: a version query, a listing
of the working tree, and a diff against the last published release. This module
owns that process boundary, including the one environment override the gate
needs, and turns a non-zero exit into an error carrying the tail of standard
error. The comparison itself lives in :mod:`public_api_surface`, and the
command-line entry point lives in :mod:`check_public_api`.

The repository's Cargo configuration sets `CARGO_NET_OFFLINE` for every process
a test starts. The published-release diff is the one check that must download a
crate from the registry, so this boundary sets `CARGO_NET_OFFLINE=false` for its
own children only; no other gate inherits the override.
"""

import dataclasses
import os
import re
import subprocess  # ruff: ignore[suspicious-subprocess-import] - runs fixed argv, never shell text.
import tomllib
import typing as typ
from pathlib import Path

CONFIGURATION_PATH = Path("tools") / "public-api" / "gate.toml"
# Every recorded surface the gate checks by default, in report order. The
# facade records the `rstest_bdd` paths; the harness records the definitions
# those paths re-export with `#[doc(inline)]`, which rustdoc otherwise stops
# emitting under the facade.
CONFIGURATION_PATHS = ("gate.toml", "harness.toml", "patterns.toml")
RECORDED_DIRECTORY = Path("tools") / "public-api"
STDERR_TAIL_LINES = 40
# A pre-release or build identifier is a dot-separated list of non-empty
# alphanumeric/hyphen parts. Rejecting an empty part (a doubled dot) matters
# because the tool would interpret `1.2..3` as a Git range before validating.
SEMVER = re.compile(
    r"^\d+\.\d+\.\d+"
    r"(?:-(?:[0-9A-Za-z-]+)(?:\.(?:[0-9A-Za-z-]+))*)"
    r"?(?:\+(?:[0-9A-Za-z-]+)(?:\.(?:[0-9A-Za-z-]+))*)?$"
)
VERSION_TOKEN = re.compile(r"\b\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?\b")
CONFIGURATION_KEYS = {
    "package",
    "published-version",
    "all-features",
    "no-default-features",
    "features",
}


class ConfigurationError(ValueError):
    """Raised when the gate configuration cannot be read or is invalid."""


@dataclasses.dataclass(frozen=True, slots=True)
class GateConfiguration:
    """The reviewed settings that define one public-API surface."""

    package: str
    published_version: str
    all_features: bool = True
    no_default_features: bool = False
    features: tuple[str, ...] = ()

    def recorded_path(self, root: Path) -> Path:
        """Return the recorded surface's path under *root*."""
        return root / RECORDED_DIRECTORY / f"{self.package}.api"


def read_configuration(path: Path) -> GateConfiguration:
    """
    Read and validate a gate configuration document.

    Parameters
    ----------
    path : Path
        The TOML document, normally ``tools/public-api/gate.toml``.

    Returns
    -------
    GateConfiguration
        The validated settings. A missing, unreadable, non-UTF-8, or malformed
        document, an unknown key, or an invalid version surfaces as
        :class:`ConfigurationError` from the helpers this delegates to.
    """
    document = _read_document(path)
    package = _required_text(document, "package", path)
    version = _published_version(document, path)
    return GateConfiguration(
        package=package,
        published_version=version,
        all_features=_optional_bool(document, "all-features", path, fallback=True),
        no_default_features=_optional_bool(
            document, "no-default-features", path, fallback=False
        ),
        features=_optional_features(document, path),
    )


def _read_document(path: Path) -> dict[str, object]:
    """Read and parse *path* as a TOML document, rejecting unknown keys."""
    document = _parse_toml(_read_text(path), path)
    _reject_unknown_keys(document, path)
    return document


def _read_text(path: Path) -> str:
    """Read *path* as UTF-8, mapping each failure to a configuration error."""
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError as error:
        message = f"{path}: gate configuration is missing"
        raise ConfigurationError(message) from error
    except UnicodeDecodeError as error:
        message = f"{path}: gate configuration is not UTF-8: {error}"
        raise ConfigurationError(message) from error
    except OSError as error:
        message = f"{path}: gate configuration could not be read: {error}"
        raise ConfigurationError(message) from error


def _parse_toml(text: str, path: Path) -> dict[str, object]:
    """Parse *text* as TOML, mapping a decode error to a configuration error."""
    try:
        return tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        message = f"{path}: invalid TOML: {error}"
        raise ConfigurationError(message) from error


def _reject_unknown_keys(document: dict[str, object], path: Path) -> None:
    """Raise if *document* carries a key the gate does not recognize."""
    unknown = set(document) - CONFIGURATION_KEYS
    if unknown:
        names = ", ".join(sorted(unknown))
        message = f"{path}: unknown configuration keys: {names}"
        raise ConfigurationError(message)


def _published_version(document: dict[str, object], path: Path) -> str:
    """Return the validated `published-version`, which must be explicit SemVer."""
    version = _required_text(document, "published-version", path)
    if SEMVER.fullmatch(version) is None:
        message = (
            f"{path}: published-version must name an explicit release, not {version!r}"
        )
        raise ConfigurationError(message)
    return version


def _required_text(document: dict[str, object], key: str, path: Path) -> str:
    """Return one required non-empty string setting."""
    match document.get(key):
        case str() as value if value.strip():
            return value.strip()
        case _:
            message = f"{path}: {key} must be a non-empty string"
            raise ConfigurationError(message)


def _optional_bool(
    document: dict[str, object], key: str, path: Path, *, fallback: bool
) -> bool:
    """Return one optional boolean setting."""
    match document.get(key, fallback):
        case bool() as value:
            return value
        case _:
            message = f"{path}: {key} must be true or false"
            raise ConfigurationError(message)


def _optional_features(document: dict[str, object], path: Path) -> tuple[str, ...]:
    """Return the optional feature list as a tuple of non-empty names."""
    value = document.get("features", [])
    if not _is_feature_list(value):
        message = f"{path}: features must be a list of feature names"
        raise ConfigurationError(message)
    return tuple(feature.strip() for feature in value)


def _is_feature_list(value: object) -> typ.TypeGuard[list[str]]:
    """Return whether *value* is a list of non-empty feature-name strings."""
    match value:
        case list() as items:
            return all(isinstance(item, str) and item.strip() for item in items)
        case _:
            return False


@dataclasses.dataclass(frozen=True, slots=True)
class PublicApiInvocation:
    """One configured way of reaching `cargo public-api`."""

    root: Path
    cargo: str
    toolchain: str
    configuration: GateConfiguration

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

    def diff_argv(self) -> tuple[str, ...]:
        """Return the argv that diffs against the published release."""
        return (*self.base_argv(), "diff", self.configuration.published_version)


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
    """Run one fixed argv and return its standard output."""
    environment = os.environ.copy()
    environment["CARGO_NET_OFFLINE"] = "false"
    environment["CARGO_TERM_COLOR"] = "never"
    try:
        completed = subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - argv is fixed by this module; no shell or user text.
            argv,
            cwd=invocation.root,
            env=environment,
            # Decode as UTF-8 regardless of the host locale: the recording is
            # written and read as UTF-8, so a locale-encoded listing would
            # differ between hosts and report a false unrecorded change.
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            check=False,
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
