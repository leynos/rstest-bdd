"""Unit tests for the Cargo configuration and write-metadata inputs.

A locked resolution reads the repository's and Cargo home's configuration as
well as the manifests, so the receipt digests those files and the validator
compares their write metadata around every fetch. These tests pin the digest's
sensitivity to either configuration location and the fingerprint's coverage of
a newly written config file; the command-level reuse behaviour is covered by
``test_fixture_cache_receipt.py`` and ``test_validate_fixture_cache.py``.
"""

import typing as typ

import pytest
from fixture_cache_inputs import (
    cargo_config_digest,
    covered_manifests,
    file_sha256,
    input_fingerprint,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


@pytest.mark.parametrize("location", ["repository", "ancestor", "cargo-home"])
def test_cargo_config_digest_changes_with_each_configuration_location(
    tmp_path: Path, location: str
) -> None:
    """Cargo reads repository, ancestor, and Cargo home configuration."""
    root = tmp_path / "repo"
    home = tmp_path / "home"
    root.mkdir()
    home.mkdir()
    config = {
        "repository": root / ".cargo" / "config.toml",
        "ancestor": tmp_path / ".cargo" / "config.toml",
        "cargo-home": home / "config.toml",
    }[location]
    config.parent.mkdir(parents=True, exist_ok=True)
    before = cargo_config_digest(root, home)

    config.write_text("[net]\noffline = true\n", encoding="utf-8")

    assert cargo_config_digest(root, home) != before, (
        f"writing the {location} configuration must move the digest"
    )


def test_input_fingerprint_covers_a_new_config_file(tmp_path: Path) -> None:
    """A config file appearing after validation is a changed input."""
    root = tmp_path / "repo"
    home = tmp_path / "home"
    root.mkdir()
    home.mkdir()
    before = input_fingerprint(root, home)
    config = root / ".cargo" / "config.toml"
    config.parent.mkdir()

    config.write_text("[net]\noffline = true\n", encoding="utf-8")

    assert input_fingerprint(root, home) != before, (
        "a new configuration file must move the fingerprint"
    )


def test_file_sha256_distinguishes_content(tmp_path: Path) -> None:
    """The shared file digest answers the file's bytes."""
    path = tmp_path / "input"
    path.write_bytes(b"alpha")
    first = file_sha256(path)

    path.write_bytes(b"beta")

    assert file_sha256(path) != first, "different bytes must produce a different digest"


def test_covered_manifests_honours_an_explicit_sequence(
    synthetic_repo: Path,
) -> None:
    """An explicit manifest list is validated as given."""
    manifest = synthetic_repo / "Cargo.toml"

    assert covered_manifests(synthetic_repo, [manifest]) == [manifest], (
        "an explicit sequence must not be replaced by discovery"
    )


def test_covered_manifests_discovers_the_prefetched_set(
    synthetic_repo: Path,
) -> None:
    """Without an explicit list the owner validates every prefetched manifest."""
    covered = covered_manifests(synthetic_repo, None)

    assert synthetic_repo / "Cargo.toml" in covered, (
        "the workspace root must be covered"
    )
    assert synthetic_repo / "fixtures/alpha/Cargo.toml" in covered, (
        "every spawned fixture must be covered"
    )
