"""Unit tests for the staged GPUI dependency validator."""

import typing as typ

import pytest
from check_staged_gpui_dependency import (
    StagedManifestError,
    load_manifest,
    staged_manifest_errors,
    validate_staged_manifest,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

VALID_REQUIREMENT: dict[str, object] = {
    "version": "0.3.0",
    "default-features": False,
    "features": ["test-support"],
}


def manifest(gpui: object = None) -> dict[str, object]:
    """Build a manifest with the supplied `gpui` requirement."""
    requirement = VALID_REQUIREMENT if gpui is None else gpui
    return {"dependencies": {"gpui": requirement}}


@pytest.mark.parametrize("version", ["0.3.0", "^0.3.0"])
def test_caret_forms_are_accepted(version: str) -> None:
    """Both normalized and explicit caret requirements pass."""
    requirement = {**VALID_REQUIREMENT, "version": version}
    errors = staged_manifest_errors(manifest(requirement))
    assert not errors, f"{version!r} should be a valid caret requirement: {errors}"


@pytest.mark.parametrize(
    "version",
    ["=0.3.0", "~0.3.0", "0.2.2", "0.4.0", None, [], {}],
)
def test_non_caret_versions_are_rejected(version: object) -> None:
    """Pinned, tilde, wrong-major, missing, and non-string versions fail."""
    requirement = {**VALID_REQUIREMENT, "version": version}
    errors = staged_manifest_errors(manifest(requirement))
    assert any("caret 0.3.0 requirement" in error for error in errors), errors


def test_defaults_must_be_disabled() -> None:
    """Enabling GPUI default features is rejected."""
    requirement = {**VALID_REQUIREMENT, "default-features": True}
    errors = staged_manifest_errors(manifest(requirement))
    assert any("default-features = false" in error for error in errors), errors


@pytest.mark.parametrize(
    ("features", "expected"),
    [
        ([], "expected features"),
        (["test-support", "stacker"], "expected features"),
        (["stacker"], "forbidden feature"),
    ],
)
def test_features_must_be_exactly_test_support(
    features: list[str], expected: str
) -> None:
    """Only the test-support feature is accepted."""
    requirement = {**VALID_REQUIREMENT, "features": features}
    errors = staged_manifest_errors(manifest(requirement))
    assert any(expected in error for error in errors), errors


@pytest.mark.parametrize("key", ["path", "git", "branch", "rev", "tag"])
def test_source_overrides_are_rejected(key: str) -> None:
    """Path and Git source overrides are forbidden."""
    requirement = {**VALID_REQUIREMENT, key: "override"}
    errors = staged_manifest_errors(manifest(requirement))
    assert any(f"source override key {key!r}" in error for error in errors), errors


def test_table_form_requirement_is_required() -> None:
    """A string dependency or missing table is reported clearly."""
    errors = staged_manifest_errors({"dependencies": {"gpui": "0.3.0"}})
    assert any("table-form" in error for error in errors), errors
    errors = staged_manifest_errors({})
    assert any("no [dependencies]" in error for error in errors), errors


def test_unreadable_manifest_raises(tmp_path: Path) -> None:
    """A missing file is a staged manifest error."""
    with pytest.raises(StagedManifestError):
        load_manifest(tmp_path / "absent.toml")


def _write_manifest(tmp_path: Path, version: str) -> Path:
    """Write a staged manifest naming *version* and return its path."""
    path = tmp_path / "Cargo.toml"
    path.write_text(
        "[dependencies.gpui]\n"
        f'version = "{version}"\n'
        "default-features = false\n"
        'features = ["test-support"]\n',
        encoding="utf-8",
    )
    return path


def test_validate_staged_manifest_reads_file(tmp_path: Path) -> None:
    """A valid TOML file passes through the file-based entry point."""
    validate_staged_manifest(_write_manifest(tmp_path, "0.3.0"))


@pytest.mark.parametrize(
    ("version", "message"),
    [
        ("0.2.2", "invalid staged gpui requirement"),
        (None, "cannot read staged manifest"),
    ],
)
def test_validate_staged_manifest_rejects_invalid_file(
    tmp_path: Path, version: str | None, message: str
) -> None:
    """An invalid or missing file is rejected by the file-based entry point."""
    path = (
        tmp_path / "absent.toml"
        if version is None
        else _write_manifest(tmp_path, version)
    )
    with pytest.raises(StagedManifestError, match=message):
        validate_staged_manifest(path)
