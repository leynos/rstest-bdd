#!/usr/bin/env python3
"""Validate the GPUI requirement in a staged `rstest-bdd-harness-gpui` manifest.

`make stage-published-gpui-e2e` packages the GPUI adapter for the standalone
end-to-end fixture. Cargo strips the workspace path override when it writes the
normalized manifest, so this check is the place that proves the published
manifest still declares the registry GPUI dependency correctly: a caret
0.3.0 requirement, `test-support` enabled, defaults disabled, no path or Git
override, and no `stacker` feature that would bring back `stacksafe`.

Usage
-----
python3 scripts/check_staged_gpui_dependency.py <staged-manifest>

Exit codes
----------
0
    The manifest declares the expected GPUI requirement.
1
    The manifest is unreadable or its GPUI requirement differs.
"""

import sys
import tomllib
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc

EXPECTED_VERSIONS = frozenset({"0.3.0", "^0.3.0"})
EXPECTED_FEATURES = ["test-support"]
FORBIDDEN_SOURCE_KEYS = ("path", "git", "branch", "rev", "tag")
FORBIDDEN_FEATURES = ("stacker",)


class StagedManifestError(ValueError):
    """A staged manifest is unreadable or violates the GPUI contract."""


def load_manifest(manifest_path: Path) -> dict[str, object]:
    """Load *manifest_path* as TOML.

    Parameters
    ----------
    manifest_path : Path
        The staged `Cargo.toml` to read.

    Returns
    -------
    dict[str, object]
        The parsed manifest.

    Raises
    ------
    StagedManifestError
        The manifest cannot be read or parsed.
    """
    try:
        with manifest_path.open("rb") as stream:
            return tomllib.load(stream)
    except (OSError, tomllib.TOMLDecodeError) as error:
        message = f"cannot read staged manifest {manifest_path}: {error}"
        raise StagedManifestError(message) from error


def gpui_requirement(manifest: cabc.Mapping[str, object]) -> dict[str, object]:
    """Return the normalized `gpui` dependency table from *manifest*.

    Parameters
    ----------
    manifest : collections.abc.Mapping of str to object
        The parsed staged manifest.

    Returns
    -------
    dict[str, object]
        The `[dependencies.gpui]` table.

    Raises
    ------
    StagedManifestError
        The manifest lacks a table-form `gpui` dependency.
    """
    dependencies = manifest.get("dependencies")
    if not isinstance(dependencies, dict):
        message = "staged manifest has no [dependencies] table"
        raise StagedManifestError(message)
    requirement = dependencies.get("gpui")
    if not isinstance(requirement, dict):
        message = "staged manifest has no table-form [dependencies.gpui] entry"
        raise StagedManifestError(message)
    return requirement


def validate_gpui_requirement(
    manifest: cabc.Mapping[str, object], manifest_path: Path
) -> None:
    """Raise `StagedManifestError` when the GPUI requirement is wrong.

    Parameters
    ----------
    manifest : collections.abc.Mapping of str to object
        The parsed staged manifest.
    manifest_path : Path
        The manifest path named in the error message.

    Raises
    ------
    StagedManifestError
        The GPUI requirement differs from the registry contract.
    """
    errors = staged_manifest_errors(manifest)
    if errors:
        detail = "; ".join(errors)
        message = f"{manifest_path}: invalid staged gpui requirement: {detail}"
        raise StagedManifestError(message)


def validate_staged_manifest(manifest_path: Path) -> None:
    """Validate the staged manifest at *manifest_path*.

    Propagates the loader or requirement error when the file is unreadable or
    violates the contract: a missing or unparsable file surfaces as
    `StagedManifestError` from :func:`load_manifest`, and an invalid GPUI
    requirement surfaces as `StagedManifestError` from
    :func:`validate_gpui_requirement`.

    Parameters
    ----------
    manifest_path : Path
        The staged `Cargo.toml` to read and validate.
    """
    validate_gpui_requirement(load_manifest(manifest_path), manifest_path)


def _parse_args(argv: list[str] | None = None) -> list[str]:
    """Return command-line arguments after the script name."""
    return list(sys.argv[1:] if argv is None else argv)


def staged_manifest_errors(
    manifest: cabc.Mapping[str, object],
) -> list[str]:
    """Return every way *manifest*'s GPUI requirement violates the contract.

    Parameters
    ----------
    manifest : collections.abc.Mapping of str to object
        The parsed staged manifest.

    Returns
    -------
    list of str
        The violations; an empty list means the requirement is valid. A
        missing table-form requirement is returned as a diagnostic rather than
        raised, because this function does not raise.
    """
    try:
        requirement = gpui_requirement(manifest)
    except StagedManifestError as error:
        return [str(error)]
    return _requirement_errors(requirement)


def _version_errors(version: object) -> list[str]:
    """Return version-requirement errors for *version*."""
    if not isinstance(version, str):
        return [f"expected a caret 0.3.0 requirement, found {version!r}"]
    non_caret = version.startswith(("=", "~"))
    if non_caret or version not in EXPECTED_VERSIONS:
        return [f"expected a caret 0.3.0 requirement, found {version!r}"]
    return []


def _feature_errors(requirement: cabc.Mapping[str, object]) -> list[str]:
    """Return default-features and feature-list errors."""
    errors: list[str] = []
    if requirement.get("default-features") is not False:
        errors.append(
            "expected default-features = false, found "
            f"{requirement.get('default-features')!r}"
        )
    features = requirement.get("features")
    if features != EXPECTED_FEATURES:
        errors.append(f"expected features {EXPECTED_FEATURES!r}, found {features!r}")
    if isinstance(features, list):
        errors.extend(
            f"forbidden feature {feature!r} is enabled"
            for feature in FORBIDDEN_FEATURES
            if feature in features
        )
    return errors


def _requirement_errors(requirement: cabc.Mapping[str, object]) -> list[str]:
    """Return validation messages for one parsed `[dependencies.gpui]` table."""
    errors = _version_errors(requirement.get("version"))
    errors.extend(_feature_errors(requirement))
    errors.extend(
        f"unexpected source override key {key!r}"
        for key in FORBIDDEN_SOURCE_KEYS
        if key in requirement
    )
    return errors


def main(argv: list[str] | None = None) -> int:
    """Validate one staged manifest and return the process status.

    Parameters
    ----------
    argv : list of str or None
        Command-line arguments after the script name; defaults to
        ``sys.argv[1:]``.

    Returns
    -------
    int
        ``0`` when the manifest matches the registry contract, ``1`` otherwise.
    """
    arguments = _parse_args(argv)
    if len(arguments) != 1:
        print(
            "usage: check_staged_gpui_dependency.py <staged-manifest>",
            file=sys.stderr,
        )
        return 1
    manifest_path = Path(arguments[0])
    try:
        validate_staged_manifest(manifest_path)
    except StagedManifestError as error:
        print(error, file=sys.stderr)
        return 1
    print(f"staged gpui requirement in {manifest_path} matches the registry contract")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
