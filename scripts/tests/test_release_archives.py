"""Archive inspection and release-train validation of candidate crates.

The candidate is accepted only when its eight archives match ``lading.toml``,
share the workspace version, declare the expected floors and carry no local
path override — the evidence admission later binds to their bytes.
"""

import typing as typ

import pytest
from release_archives import inspect_archive
from release_candidate_support import (
    ManifestSpec,
    TrainOptions,
    release_candidate_dir,
    write_crate,
    write_duplicate_crate,
)
from release_command import ReleaseGateError
from release_inventory import inspect_package_dir

if typ.TYPE_CHECKING:
    from pathlib import Path


def test_inspects_a_complete_candidate(tmp_path: Path) -> None:
    """A complete eight-archive candidate is accepted in release order."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")

    candidate = inspect_package_dir(tmp_path, package_dir)

    assert candidate.release_version == "0.7.0", candidate.release_version
    first = next(a.name for a in candidate.archives)
    assert first == "rstest-bdd-patterns", first
    assert candidate.archives[-1].name == "cargo-bdd", candidate.archives[-1]
    floors = {a.name: a.rust_version for a in candidate.archives}
    assert floors["cargo-bdd"] == "1.89", "the CLI archive declares 1.89"
    assert floors["rstest-bdd"] == "1.88", "library archives declare 1.88"


def test_records_archive_digest_and_dependencies(tmp_path: Path) -> None:
    """An archive record exposes its SHA-256 and non-dev dependencies."""
    path = write_crate(
        tmp_path,
        ManifestSpec("rstest-bdd"),
        dependencies={"rstest-bdd-patterns": '{ version = "0.7.0" }'},
    )

    record = inspect_archive(path)

    assert len(record.sha256) == 64, "a SHA-256 hex digest is recorded"
    deps = {spec["name"] for spec in record.dependencies.values()}
    assert "rstest-bdd-patterns" in deps, "the dependency is recorded"


def test_rejects_missing_archive(tmp_path: Path) -> None:
    """A missing archive from the release train is named."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    (package_dir / "rstest-bdd-0.7.0.crate").unlink()

    with pytest.raises(ReleaseGateError, match="missing archives: rstest-bdd"):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_unexpected_extra_archive(tmp_path: Path) -> None:
    """An archive not in ``lading.toml`` is named."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(package_dir, ManifestSpec("rstest-bdd-server"))

    with pytest.raises(
        ReleaseGateError, match="unexpected archives: rstest-bdd-server"
    ):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_duplicate_archive(tmp_path: Path) -> None:
    """Two archives claiming one package are named."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_duplicate_crate(package_dir, ManifestSpec("rstest-bdd"))

    with pytest.raises(ReleaseGateError, match="duplicate archives: rstest-bdd"):
        inspect_package_dir(tmp_path, package_dir)


@pytest.mark.parametrize(
    ("name", "options", "prefix"),
    [
        (
            "library_floor_too_high",
            TrainOptions(library_floor="1.89"),
            "declares rust-version '1.89', expected '1.88'",
        ),
        (
            "cli_floor_too_low",
            TrainOptions(cli_floor="1.88"),
            "cargo-bdd: declares rust-version '1.88', expected '1.89'",
        ),
        (
            "cli_version_mismatch",
            TrainOptions(cli_version="0.8.0"),
            "cargo-bdd: archive version 0.8.0 differs from workspace release 0.7.0",
        ),
    ],
)
def test_rejects_floor_or_version_mismatch(
    tmp_path: Path, name: str, options: TrainOptions, prefix: str
) -> None:
    """Floors and versions must match the release train exactly."""
    package_dir = release_candidate_dir(
        tmp_path / name, tmp_path / name / "package", options
    )

    with pytest.raises(ReleaseGateError, match=prefix):
        inspect_package_dir(tmp_path / name, package_dir)


def test_rejects_path_override_in_normalized_manifest(tmp_path: Path) -> None:
    """A sibling still addressed by ``path`` cannot be published."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd"),
        dependencies={
            "rstest-bdd-patterns": (
                '{ version = "0.7.0", path = "../rstest-bdd-patterns" }'
            )
        },
    )

    with pytest.raises(ReleaseGateError, match="rstest-bdd: normalized manifest still"):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_stale_sibling_lower_bound(tmp_path: Path) -> None:
    """A sibling dependency older than the release version cannot publish."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd"),
        dependencies={"rstest-bdd-patterns": '"0.6.0"'},
    )

    with pytest.raises(ReleaseGateError, match=r"lower bound 0\.6\.0 is older"):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_unpublishable_archive(tmp_path: Path) -> None:
    """An archive with ``publish = false`` is rejected."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(package_dir, ManifestSpec("rstest-bdd-policy"), publish="[]")

    with pytest.raises(
        ReleaseGateError, match="rstest-bdd-policy: archive sets publish"
    ):
        inspect_package_dir(tmp_path, package_dir)
