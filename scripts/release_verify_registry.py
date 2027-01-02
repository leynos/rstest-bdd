"""Verify the published crates at their floors from exact crates.io versions.

After publication the representative selections — an ordinary scenario, the
diagnostics selection, a Tokio scenario, the GPUI adapter and the CLI binary —
are repeated against the exact crates.io releases with no candidate patches or
source replacements. Each selection resolves fresh with resolver 2 at its
declared floor and its resolver-3 fallback control is recorded. Every
published archive is downloaded from crates.io and its checksum compared with
the qualified digest. The CLI's published archive is unpacked and its fresh
binary build and smoke are repeated at 1.89 with registry siblings, and the
GPUI adapter repeats at 1.100 against GPUI 0.3.0. Any discrepancy is reported
as an incomplete release verification before tagging or moving baselines.
"""

import dataclasses as dc
import json
import typing as typ
import urllib.error
import urllib.request

from release_archives import ArchiveRecord, archive_digest, inspect_archive
from release_cases import case_by_name
from release_command import ReleaseGateError
from release_inventory import CandidateSet
from release_report import load_report

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_consumer import Case


#: The representative selections repeated against the registry.
REGISTRY_CASES = (
    "library-scenario",
    "library-diagnostics",
    "tokio-scenario",
    "gpui-adapter",
    "cli-binary",
)

#: Optional URL-to-bytes downloader, injected by tests.
type Downloader = cabc.Callable[[str], bytes]


def crates_io_download_url(name: str, version: str) -> str:
    """Return the static.crates.io download URL for one published crate."""
    return f"https://static.crates.io/crates/{name}/{name}-{version}.crate"


def _download(url: str) -> bytes:
    """Fetch *url* over HTTPS."""
    request = urllib.request.Request(url)  # ruff: ignore[suspicious-url-open-usage] - fixed registry URL
    try:
        # ruff: ignore[suspicious-url-open-usage] - fixed registry URL
        with urllib.request.urlopen(request, timeout=120) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        message = f"cannot download {url}: {error}"
        raise ReleaseGateError(message) from error


def fetch_published_archive(
    name: str,
    version: str,
    destination: Path,
    *,
    downloader: Downloader = _download,
) -> Path:
    """Download the exact published *name* *version* archive into *destination*.

    Parameters
    ----------
    name:
        Crate name.
    version:
        Published version.
    destination:
        Directory to write the archive into.
    downloader:
        URL-to-bytes function, injected by tests.

    Returns
    -------
    Path
        The downloaded ``.crate`` file.

    Raises
    ------
    ReleaseGateError
        If the download fails.
    """
    url = crates_io_download_url(name, version)
    try:
        data = downloader(url)
    except OSError as error:
        message = f"cannot download {url}: {error}"
        raise ReleaseGateError(message) from error
    destination.mkdir(parents=True, exist_ok=True)
    path = destination / f"{name}-{version}.crate"
    path.write_bytes(data)
    return path


def verify_checksum(archive: Path, expected: str) -> None:
    """Raise when *archive* does not hash to *expected*."""
    actual = archive_digest(archive)
    if actual != expected:
        message = (
            f"{archive.name}: downloaded checksum {actual} differs from the "
            f"qualified checksum {expected}"
        )
        raise ReleaseGateError(message)


def _recorded_archives(
    report: cabc.Mapping[str, object],
) -> dict[str, dict[str, object]]:
    """Return the report's archive records keyed by package name."""
    entries = report.get("archives")
    records: dict[str, dict[str, object]] = {}
    if isinstance(entries, list):
        for entry in entries:
            if isinstance(entry, dict) and isinstance(entry.get("name"), str):
                records[entry["name"]] = entry
    return records


def published_candidate(
    report: cabc.Mapping[str, object],
    destination: Path,
    *,
    downloader: Downloader = _download,
) -> CandidateSet:
    """Download every published archive and verify it against the report.

    Parameters
    ----------
    report:
        The qualification report naming the release and qualified digests.
    destination:
        Directory to write downloads into.
    downloader:
        URL-to-bytes function, injected by tests.

    Returns
    -------
    CandidateSet
        Records of the downloaded archives at their exact published versions.

    Raises
    ------
    ReleaseGateError
        If the report names no release or an archive fails its checksum.
    """
    version = report.get("release_version")
    if not isinstance(version, str):
        message = "report names no release_version"
        raise ReleaseGateError(message)
    records = [
        _verify_published_archive(
            _PublishedArchive(name, version, entry),
            destination,
            downloader=downloader,
        )
        for name, entry in _recorded_archives(report).items()
    ]
    if not records:
        message = "report records no archives to verify"
        raise ReleaseGateError(message)
    return CandidateSet(
        package_dir=destination,
        release_version=version,
        archives=tuple(records),
    )


@dc.dataclass(frozen=True, slots=True)
class _PublishedArchive:
    """One archive the qualification report requires from the registry."""

    name: str
    version: str
    entry: cabc.Mapping[str, object]


def _verify_published_archive(
    target: _PublishedArchive,
    destination: Path,
    *,
    downloader: Downloader,
) -> ArchiveRecord:
    """Download one published archive and verify its checksum and identity."""
    path = fetch_published_archive(
        target.name, target.version, destination, downloader=downloader
    )
    expected = target.entry.get("sha256")
    verify_checksum(path, str(expected) if isinstance(expected, str) else "")
    archive = inspect_archive(path)
    if archive.name != target.name or archive.version != target.version:
        message = (
            f"{path.name} contains {archive.name} {archive.version}, "
            f"expected {target.name} {target.version}"
        )
        raise ReleaseGateError(message)
    return archive


def _host_target() -> str:
    """Return the host target triple used to filter dependencies."""
    from release_command import run_command

    outcome = run_command(["rustc", "-vV"], timeout=60)
    outcome.require("rustc -vV")
    for line in outcome.stdout.splitlines():
        if line.startswith("host: "):
            return line.removeprefix("host: ").strip()
    message = "rustc -vV did not report a host triple"
    raise ReleaseGateError(message)


def _registry_case(name: str) -> Case:
    """Return the matrix case switched to registry source."""
    return dc.replace(case_by_name(name), source="registry")


def _verify_cases(
    scratch_root: Path,
    candidate: CandidateSet,
) -> list[dict[str, object]]:
    """Run every representative selection against the registry versions."""
    import os
    import sys

    from release_cli import run_cli_case
    from release_runner import run_library_case

    target = _host_target()
    scratch = scratch_root / "registry"
    scratch.mkdir(parents=True, exist_ok=True)
    results: list[dict[str, object]] = []
    from release_run_context import CaseContext

    for name in REGISTRY_CASES:
        case = _registry_case(name)
        runner = run_cli_case if name == "cli-binary" else run_library_case
        execution = runner(
            CaseContext(
                case=case,
                candidate=candidate,
                scratch=scratch,
                inherited=os.environ,
                repository="",
                target=target,
            )
        )
        status = execution.verdict.status
        print(f"{name}: {status} ({execution.verdict.stage or 'ok'})")
        if status != "pass":
            print(f"  {execution.verdict.message}", file=sys.stderr)
        results.append({
            "name": name,
            "floor": case.floor,
            "verdict": execution.verdict.to_json(),
            "control": execution.control.to_json() if execution.control else None,
        })
    return results


def verify_registry(report_path: Path, scratch: Path) -> int:
    """Repeat representative selections against crates.io exact versions.

    Parameters
    ----------
    report_path:
        Qualification report naming the release.
    scratch:
        Scratch directory for fresh registry consumers.

    Returns
    -------
    int
        Zero when every representative selection passed from the registry.
    """
    import sys

    results: list[dict[str, object]] = []
    try:
        report = load_report(report_path)
        candidate = published_candidate(report, scratch / "registry-downloads")
        results = _verify_cases(scratch, candidate)
    except ReleaseGateError as error:
        print(str(error), file=sys.stderr)
        _write_results(report_path, [], [], error=str(error))
        return 1
    failed = [
        str(entry["name"])
        for entry in results
        if typ.cast("dict[str, object]", entry["verdict"]).get("status") != "pass"
    ]
    _write_results(report_path, results, failed)
    if failed:
        message = (
            "release verification incomplete: registry checks failed for "
            + ", ".join(failed)
        )
        print(message, file=sys.stderr)
        return 1
    print("registry verification passed")
    return 0


def _write_results(
    report_path: Path,
    results: list[dict[str, object]],
    failed: list[str],
    *,
    error: str | None = None,
) -> None:
    """Write a registry-verification summary beside the report.

    An incomplete run — preparation failed before any case ran — is written
    with a failure verdict and the error text so the report directory records
    that verification did not pass, rather than looking untouched.
    """
    document = {
        "report": str(report_path),
        "verdict": "fail" if (failed or error) else "pass",
        "failed": failed,
        "error": error,
        "cases": results,
    }
    target = report_path.with_name("registry-verification.json")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        json.dumps(document, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
