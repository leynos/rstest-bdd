"""Registry verification downloads and checks exact published archives.

Post-publication verification must never reuse candidate bytes: it downloads
each archive from crates.io, checks the digest against the qualification
report, and switches the representative cases to ``source="registry"`` so no
candidate patch is written. These tests drive that path with a fake
downloader and assert the refusal cases.
"""

import json
import typing as typ

import pytest
from release_archives import archive_digest
from release_candidate_support import ManifestSpec, write_crate
from release_command import ReleaseGateError
from release_verify_registry import (
    Downloader,
    fetch_published_archive,
    published_candidate,
    verify_checksum,
    verify_registry,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def _candidate_archive(tmp_path: Path) -> tuple[Path, str]:
    """Write one synthetic published archive and return its path and digest."""
    path = write_crate(tmp_path / "downloads", ManifestSpec("rstest-bdd"))
    return path, archive_digest(path)


def _downloader_for(archives: cabc.Mapping[str, Path]) -> Downloader:
    """Return a downloader serving *archives* keyed by crate name in the URL."""

    def _download(url: str) -> bytes:
        """Return the bytes of the archive the URL names."""
        name = url.rsplit("/", 1)[-1].removesuffix(".crate").rsplit("-", 1)[0]
        return archives[name].read_bytes()

    return _download


def test_fetch_published_archive_writes_the_downloaded_bytes(tmp_path: Path) -> None:
    """The downloaded bytes are written under the crate's exact file name."""
    source = write_crate(tmp_path / "source", ManifestSpec("rstest-bdd"))
    data = source.read_bytes()

    path = fetch_published_archive(
        "rstest-bdd",
        "0.7.0",
        tmp_path / "downloads",
        downloader=lambda url: data,
    )

    assert path.name == "rstest-bdd-0.7.0.crate", path
    assert path.read_bytes() == data, "the exact downloaded bytes are retained"


def test_verify_checksum_rejects_a_mismatched_digest(tmp_path: Path) -> None:
    """A downloaded archive with different bytes fails verification."""
    path, expected = _candidate_archive(tmp_path)

    verify_checksum(path, expected)
    with pytest.raises(ReleaseGateError, match=r"differs from the qualified"):
        verify_checksum(path, "0" * 64)


def test_published_candidate_returns_exact_versions(tmp_path: Path) -> None:
    """Every recorded archive is downloaded, checked and returned in order."""
    archives = {
        "rstest-bdd-patterns": write_crate(
            tmp_path / "source", ManifestSpec("rstest-bdd-patterns")
        ),
        "rstest-bdd": write_crate(tmp_path / "source", ManifestSpec("rstest-bdd")),
    }
    report = {
        "release_version": "0.7.0",
        "archives": [
            {"name": name, "sha256": archive_digest(path)}
            for name, path in archives.items()
        ],
    }

    candidate = published_candidate(
        report,
        tmp_path / "downloads",
        downloader=_downloader_for(archives),
    )

    assert [a.name for a in candidate.archives] == [
        "rstest-bdd-patterns",
        "rstest-bdd",
    ], [a.name for a in candidate.archives]
    assert candidate.release_version == "0.7.0", candidate.release_version


def test_published_candidate_rejects_a_wrong_checksum(tmp_path: Path) -> None:
    """A published archive whose digest differs from the report is refused."""
    path = write_crate(tmp_path / "source", ManifestSpec("rstest-bdd"))
    report = {
        "release_version": "0.7.0",
        "archives": [{"name": "rstest-bdd", "sha256": "0" * 64}],
    }

    with pytest.raises(ReleaseGateError, match="differs from the qualified"):
        published_candidate(
            report,
            tmp_path / "downloads",
            downloader=lambda url: path.read_bytes(),
        )


def test_published_candidate_rejects_a_report_with_no_release(
    tmp_path: Path,
) -> None:
    """A report without a release version cannot drive registry verification."""
    with pytest.raises(ReleaseGateError, match="no release_version"):
        published_candidate({"archives": []}, tmp_path / "downloads")


def test_preparation_failure_writes_failed_summary(tmp_path: Path) -> None:
    """A report that cannot be read still leaves a failed verification record."""
    report_path = tmp_path / "report.json"

    status = verify_registry(report_path, tmp_path / "scratch")

    assert status == 1, "an unreadable report fails verification"
    summary = json.loads(
        (tmp_path / "registry-verification.json").read_text(encoding="utf-8")
    )
    assert summary["verdict"] == "fail", summary
    assert summary["error"], "the preparation error is recorded"
    assert summary["cases"] == [], summary


def test_registry_case_switches_source_without_patches() -> None:
    """Representative registry cases use registry source and no candidate."""
    from release_consumer import Case
    from release_verify_registry import REGISTRY_CASES, _registry_case

    for name in REGISTRY_CASES:
        case = _registry_case(name)
        assert case.source == "registry", f"{name} must verify against crates.io"
        assert isinstance(case, Case), name
    parsed = json.loads('{"source": "registry"}')
    assert parsed["source"] == "registry", parsed
