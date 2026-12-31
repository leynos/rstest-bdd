"""Reading and validating one public-API surface's configuration.

Each surface is described by a small TOML document under
``tools/public-api``: the crate, the last published release to compare
against, and the Cargo feature selection. This module owns that document's
shape and its failures. It is separate from :mod:`public_api_commands` so that
module stays about running the tool and this one about what the gate was asked
to check.

Every failure is a :class:`ConfigurationError`, because the caller's response
is the same for all of them: report the file and the reason, then exit with the
gate-error status rather than the unrecorded-decision status.
"""

import dataclasses
import re
import tomllib
import typing as typ
from pathlib import Path

RECORDED_DIRECTORY = Path("tools") / "public-api"
# Full SemVer 2.0.0: the core numbers and any numeric pre-release identifier
# must not carry a leading zero. Rejecting an empty identifier (a doubled dot)
# matters because the tool would interpret `1.2..3` as a Git range before
# validating.
_NUMERIC = r"(?:0|[1-9][0-9]*)"
_PRE_RELEASE_IDENTIFIER = rf"(?:{_NUMERIC}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
_BUILD_IDENTIFIER = r"[0-9A-Za-z-]+"
SEMVER = re.compile(
    rf"^{_NUMERIC}\.{_NUMERIC}\.{_NUMERIC}"
    rf"(?:-{_PRE_RELEASE_IDENTIFIER}(?:\.{_PRE_RELEASE_IDENTIFIER})*)?"
    rf"(?:\+{_BUILD_IDENTIFIER}(?:\.{_BUILD_IDENTIFIER})*)?$"
)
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
    """The reviewed settings that define one public-API surface.

    Attributes
    ----------
    package : str
        The Cargo package whose public surface is checked.
    published_version : str
        The release the working tree is compared against; explicit SemVer.
    all_features : bool
        Whether the tool enables every feature of *package*.
    no_default_features : bool
        Whether the tool disables *package*'s default feature set.
    features : tuple[str, ...]
        Extra features to enable, one Cargo feature name per entry.
    """

    package: str
    published_version: str
    all_features: bool = True
    no_default_features: bool = False
    features: tuple[str, ...] = ()

    def recorded_path(self, root: Path) -> Path:
        """Return the recorded surface's path under *root*.

        Parameters
        ----------
        root : Path
            Repository root beneath which the recordings live.

        Returns
        -------
        Path
            The path to ``tools/public-api/<package>.api``.
        """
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
            text = value.strip()
            if "\x00" in text:
                message = f"{path}: {key} must not contain a NUL byte"
                raise ConfigurationError(message)
            return text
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
    """Return the optional feature list as a tuple of single feature names."""
    value = document.get("features", [])
    if not _is_feature_list(value):
        message = f"{path}: features must be a list of feature names"
        raise ConfigurationError(message)
    return tuple(_feature_name(feature, path) for feature in value)


def _feature_name(feature: str, path: Path) -> str:
    """Return *feature* normalized, rejecting names Cargo would reinterpret."""
    name = feature.strip()
    if "\x00" in name:
        message = f"{path}: feature name must not contain a NUL byte"
        raise ConfigurationError(message)
    # `cargo public-api diff` copies each value into the downloader manifest as
    # one feature name, while the working-tree listing splits commas and
    # whitespace. A joined value would therefore compare against a manifest
    # selection that does not exist.
    if "," in name or any(character.isspace() for character in name):
        message = (
            f"{path}: feature {name!r} must name one feature;"
            " list each feature separately"
        )
        raise ConfigurationError(message)
    return name


def _is_feature_list(value: object) -> typ.TypeGuard[list[str]]:
    """Return whether *value* is a list of non-empty feature-name strings."""
    match value:
        case list() as items:
            return all(isinstance(item, str) and item.strip() for item in items)
        case _:
            return False
