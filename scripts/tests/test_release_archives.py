"""Archive inspection and release-train validation of candidate crates.

The candidate is accepted only when its eight archives match ``lading.toml``,
share the workspace version, declare the expected floors and carry no local
path override — the evidence admission later binds to their bytes.
"""

import typing as typ

import pytest
from release_archives import inspect_archive
from release_candidate_support import (
    CrateOptions,
    ManifestSpec,
    TrainOptions,
    release_candidate_dir,
    write_crate,
    write_duplicate_crate,
)
from release_command import ReleaseGateError, run_command
from release_inventory import inspect_package_dir
from release_stage import retain_candidate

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
    assert floors["rstest-bdd-harness-gpui"] == "1.100", (
        "the GPUI adapter declares 1.100"
    )


def test_records_archive_digest_and_dependencies(tmp_path: Path) -> None:
    """An archive record exposes its SHA-256 and every dependency kind."""
    path = write_crate(
        tmp_path,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            dependencies={"rstest-bdd-patterns": '{ version = "0.7.0" }'}
        ),
    )

    record = inspect_archive(path)

    assert len(record.sha256) == 64, "a SHA-256 hex digest is recorded"
    deps = {spec["name"] for spec in record.dependencies.values()}
    assert "rstest-bdd-patterns" in deps, "the dependency is recorded"


def test_retains_dev_dependencies_for_publish_metadata(tmp_path: Path) -> None:
    """Dev dependencies stay in the record so the envelope mirrors the archive."""
    path = write_crate(
        tmp_path,
        ManifestSpec("rstest-bdd-patterns"),
        options=CrateOptions(
            extra='[dev-dependencies]\nrstest = "0.26.1"\n',
        ),
    )

    record = inspect_archive(path)

    assert "dev-dependencies.rstest" in record.dependencies, record.dependencies
    spec = record.dependencies["dev-dependencies.rstest"]
    assert spec["kind"] == "dev", spec
    assert spec["version"] == "0.26.1", spec


def test_records_every_dependency_distinctly(tmp_path: Path) -> None:
    """Two dependencies in one table never overwrite each other."""
    path = write_crate(
        tmp_path,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            dependencies={
                "alpha": '{ version = "0.7.0", package = "real-alpha" }',
                "beta": '{ version = "0.7.0" }',
            }
        ),
    )

    record = inspect_archive(path)

    assert set(record.dependencies) == {
        "dependencies.alpha",
        "dependencies.beta",
    }, record.dependencies
    by_name = {spec["name"]: spec for spec in record.dependencies.values()}
    assert by_name["real-alpha"]["key"] == "alpha", by_name
    assert by_name["beta"]["version"] == "0.7.0", by_name


def test_records_features_metadata_and_readme(tmp_path: Path) -> None:
    """Feature definitions, publish metadata and README text are retained."""
    path = write_crate(
        tmp_path,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            dependencies={"serde": '{ version = "1", optional = true }'},
            extra=(
                'description = "Behaviour-driven tests"\n'
                'license = "MIT"\nkeywords = ["bdd", "testing"]\n'
                'readme = "README.md"\n'
                '[features]\ndiagnostics = ["dep:serde"]\n'
            ),
            files={"README.md": "A README from the archive.\n"},
        ),
    )

    record = inspect_archive(path)

    assert record.features["diagnostics"] == ["dep:serde"], record.features
    assert record.metadata["description"] == "Behaviour-driven tests", record.metadata
    assert record.metadata["license"] == "MIT", record.metadata
    assert record.metadata["keywords"] == ["bdd", "testing"], record.metadata
    assert record.readme_file == "README.md", record.readme_file
    assert record.readme == "A README from the archive.\n", record.readme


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
            "gpui_floor_too_low",
            TrainOptions(gpui_floor="1.88"),
            "rstest-bdd-harness-gpui: declares rust-version '1.88', expected '1.100'",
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
        options=CrateOptions(
            dependencies={
                "rstest-bdd-patterns": (
                    '{ version = "0.7.0", path = "../rstest-bdd-patterns" }'
                )
            }
        ),
    )

    with pytest.raises(ReleaseGateError, match="rstest-bdd: normalized manifest still"):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_stale_sibling_lower_bound(tmp_path: Path) -> None:
    """A sibling dependency older than the release version cannot publish."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(dependencies={"rstest-bdd-patterns": '"0.6.0"'}),
    )

    with pytest.raises(ReleaseGateError, match=r"lower bound 0\.6\.0 is older"):
        inspect_package_dir(tmp_path, package_dir)


def test_rejects_unpublishable_archive(tmp_path: Path) -> None:
    """An archive with ``publish = false`` is rejected."""
    package_dir = release_candidate_dir(tmp_path, tmp_path / "package")
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd-policy"),
        options=CrateOptions(publish="[]"),
    )

    with pytest.raises(
        ReleaseGateError, match="rstest-bdd-policy: archive sets publish"
    ):
        inspect_package_dir(tmp_path, package_dir)


def _git_repository(root: Path) -> None:
    """Create a committed Git repository at *root*."""
    for args in (
        ("init", "--quiet", "--initial-branch=main"),
        ("config", "user.name", "Test"),
        ("config", "user.email", "test@example.invalid"),
        ("add", "--all"),
        ("commit", "--quiet", "-m", "initial"),
    ):
        outcome = run_command(["git", "-C", str(root), *args], timeout=60)
        outcome.require(f"git {args[0]}")


def test_retain_candidate_replaces_stale_stamped_archives(tmp_path: Path) -> None:
    """A candidate stamped with another revision is replaced, not rejected."""
    repository = tmp_path / "repo"
    archives = tmp_path / "packaged"
    release_candidate_dir(repository, archives)
    _git_repository(repository)
    destination = tmp_path / "candidate"
    paths = sorted(archives.glob("*.crate"))

    retained = retain_candidate(
        repository, paths, destination, source_revision="newrev"
    )
    assert retained.source_revision == "newrev", retained.source_revision
    original = {path.name: path.read_bytes() for path in destination.glob("*.crate")}

    # Change the packaged bytes so an implementation that only refreshed the
    # stamp would leave stale archives and pass the assertion below.
    changed = write_crate(
        archives,
        ManifestSpec("rstest-bdd-patterns"),
        options=CrateOptions(extra='description = "changed"\n'),
    )
    replaced = retain_candidate(
        repository, paths, destination, source_revision="newerrev"
    )

    assert replaced.source_revision == "newerrev", replaced.source_revision
    current = {path.name: path.read_bytes() for path in destination.glob("*.crate")}
    assert current[changed.name] == changed.read_bytes(), (
        "the retained bytes changed with the replacement archive"
    )
    assert current != original, "replacement archives replaced the stale bytes"


def test_retain_candidate_refuses_dirty_tracked_tree(tmp_path: Path) -> None:
    """A tracked modification refuses to produce an unstamped-stale candidate."""
    repository = tmp_path / "repo"
    archives = tmp_path / "packaged"
    package_dir = release_candidate_dir(repository, archives)
    _git_repository(repository)
    (repository / "lading.toml").write_text("# changed\n", encoding="utf-8")

    with pytest.raises(ReleaseGateError, match="uncommitted or untracked"):
        retain_candidate(
            repository,
            sorted(package_dir.glob("*.crate")),
            tmp_path / "candidate",
            source_revision="newrev",
        )


def test_retain_candidate_refuses_untracked_package_input(tmp_path: Path) -> None:
    """A non-ignored untracked file would be packaged without being committed."""
    repository = tmp_path / "repo"
    archives = tmp_path / "packaged"
    package_dir = release_candidate_dir(repository, archives)
    _git_repository(repository)
    (repository / "crates" / "rstest-bdd" / "src").mkdir(parents=True)
    (repository / "crates" / "rstest-bdd" / "src" / "probe.rs").write_text(
        "//! untracked\n", encoding="utf-8"
    )

    with pytest.raises(ReleaseGateError, match="uncommitted or untracked"):
        retain_candidate(
            repository,
            sorted(package_dir.glob("*.crate")),
            tmp_path / "candidate",
            source_revision="newrev",
        )
