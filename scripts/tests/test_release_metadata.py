"""Publish envelope metadata derived from the normalized archive manifest.

The envelope must carry the package's publication metadata, feature table and
README so crates.io sees the same crate Cargo packaged, and an archive whose
bytes changed after admission must never be uploaded.
"""

import typing as typ

import pytest
from release_archives import inspect_archive
from release_candidate_support import (
    CrateOptions,
    ManifestSpec,
    release_candidate_dir,
    write_crate,
)
from release_command import ReleaseGateError
from release_inventory import CandidateSet, inspect_package_dir
from release_publish import (
    Publisher,
    metadata_for,
    publish_archives,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


def _candidate(tmp_path: Path) -> CandidateSet:
    """Return a complete synthetic candidate."""
    package_dir = release_candidate_dir(tmp_path / "repo", tmp_path / "package")
    return inspect_package_dir(tmp_path / "repo", package_dir)


class _Recorder:
    """A registry stand-in that records every request it receives."""

    def __init__(self) -> None:
        """Start with an empty request log."""
        self.requests: list[tuple[str, str]] = []

    def transport(
        self, url: str, body: bytes, headers: dict[str, str]
    ) -> tuple[int, bytes]:
        """Record one upload attempt."""
        self.requests.append(("PUT", url))
        return 200, b"{}"


FAKE_TOKEN = "not-a-real-token"  # ruff: ignore[hardcoded-password-string] - fake test value


def _publisher(recorder: _Recorder) -> Publisher:
    """Return a publisher bound to *recorder*."""

    def _lookup(name: str, version: str, base: str) -> dict[str, object] | None:
        """Report every version as absent from the index."""
        return None

    return Publisher(
        token=FAKE_TOKEN,
        transport=recorder.transport,
        lookup=_lookup,
    )


def test_metadata_derived_from_normalized_manifest(tmp_path: Path) -> None:
    """Metadata comes from the archive's normalized manifest, not a guess."""
    candidate = _candidate(tmp_path)
    record = candidate.by_name["rstest-bdd"]

    metadata = metadata_for(record)

    assert metadata["name"] == "rstest-bdd", "name is the package name"
    assert metadata["vers"] == "0.7.0", "vers is the archive version"
    assert metadata["rust_version"] == "1.88", "the Rust floor is forwarded"


def test_metadata_forwards_features_and_publication_fields(tmp_path: Path) -> None:
    """The envelope carries feature definitions, package metadata and README."""
    package_dir = tmp_path / "package"
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            dependencies={
                "serde": '{ version = "1", optional = true }',
                "alpha": '{ version = "0.7.0", package = "real-alpha" }',
            },
            extra=(
                'description = "Behaviour-driven tests"\n'
                'license = "MIT"\nrepository = "https://example.invalid/repo"\n'
                'authors = ["Example Author"]\nkeywords = ["bdd", "testing"]\n'
                'categories = ["development-tools::testing"]\n'
                'readme = "README.md"\n'
                'links = "rstest_bdd_link"\n'
                '[features]\ndiagnostics = ["dep:serde"]\n'
            ),
            files={"README.md": "Read me first.\n"},
        ),
    )

    metadata = metadata_for(inspect_archive(package_dir / "rstest-bdd-0.7.0.crate"))

    assert metadata["features"] == {"diagnostics": ["dep:serde"]}, metadata
    assert metadata["description"] == "Behaviour-driven tests", metadata
    assert metadata["license"] == "MIT", metadata
    assert metadata["repository"] == "https://example.invalid/repo", metadata
    assert metadata["authors"] == ["Example Author"], metadata
    assert metadata["keywords"] == ["bdd", "testing"], metadata
    assert metadata["categories"] == ["development-tools::testing"], metadata
    assert metadata["readme"] == "Read me first.\n", metadata
    assert metadata["readme_file"] == "README.md", metadata
    assert metadata["links"] == "rstest_bdd_link", metadata
    deps = typ.cast("list[dict[str, object]]", metadata["deps"])
    assert {dep["name"] for dep in deps} == {"serde", "real-alpha"}, deps


def test_license_file_is_read_from_the_hyphenated_manifest_key(
    tmp_path: Path,
) -> None:
    """Cargo 1.88 manifests spell ``license-file``; the envelope key is mapped."""
    package_dir = tmp_path / "package"
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            extra='license-file = "LICENSE"\n',
            files={"LICENSE": "ISC License\n"},
        ),
    )

    metadata = metadata_for(inspect_archive(package_dir / "rstest-bdd-0.7.0.crate"))

    assert metadata["license_file"] == "LICENSE", metadata


def test_metadata_forwards_the_complete_dependency_list(tmp_path: Path) -> None:
    """The envelope carries normal, build, dev, renamed and target deps."""
    package_dir = tmp_path / "package"
    write_crate(
        package_dir,
        ManifestSpec("rstest-bdd-patterns"),
        options=CrateOptions(
            extra=(
                "[dependencies]\n"
                'serde = { version = "1", optional = true, features = ["derive"] }\n'
                'alpha = { version = "0.7.0", package = "real-alpha" }\n'
                "[build-dependencies]\n"
                'cc = "1"\n'
                "[dev-dependencies]\n"
                'rstest = "0.26.1"\n'
                "[target.'cfg(unix)'.dependencies]\n"
                'libc = "0.2"\n'
            ),
        ),
    )

    metadata = metadata_for(
        inspect_archive(package_dir / "rstest-bdd-patterns-0.7.0.crate")
    )

    deps = typ.cast("list[dict[str, object]]", metadata["deps"])
    by_name = {dep["name"]: dep for dep in deps}
    assert set(by_name) == {"serde", "real-alpha", "cc", "rstest", "libc"}, by_name
    assert by_name["serde"]["kind"] == "normal", by_name["serde"]
    assert by_name["serde"]["optional"] is True, by_name["serde"]
    assert by_name["serde"]["features"] == ["derive"], by_name["serde"]
    assert by_name["real-alpha"]["explicit_name_in_toml"] == "alpha", by_name
    assert by_name["cc"]["kind"] == "build", by_name["cc"]
    assert by_name["rstest"]["kind"] == "dev", by_name["rstest"]
    assert by_name["rstest"]["version_req"] == "0.26.1", by_name["rstest"]
    assert by_name["libc"]["target"] == "cfg(unix)", by_name["libc"]


def test_upload_refuses_archive_changed_after_admission(tmp_path: Path) -> None:
    """Bytes differing from the admitted digest never reach the transport."""
    candidate = _candidate(tmp_path)
    registry = _Recorder()
    first = candidate.archives[0]
    first.path.write_bytes(first.path.read_bytes() + b"tampered")

    with pytest.raises(ReleaseGateError, match="changed after admission"):
        publish_archives(candidate, _publisher(registry))

    assert not registry.requests, "a tampered archive is refused before upload"
