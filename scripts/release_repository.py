"""Candidate repository and resolved-graph invariants for floor consumers.

The candidate archives are unpacked into a temporary Git repository and offered
to consumers through ``[patch.crates-io]``. Cargo caps the lints of a Git
dependency the way it does a registry dependency, so a consumer sees what a
crates.io user would. This module builds that repository, checks that resolved
first-party packages come from the expected source (candidate Git or crates.io)
at the expected version, and extracts the active package list for evidence.
"""

import typing as typ

from release_archives import extract_archive
from release_command import run_command
from release_graph import CRATES_IO_SOURCES, CargoGraph, ResolvedPackage

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_archives import ArchiveRecord

#: Git configuration for the candidate repository commit.
_GIT_IDENTITY = (
    "-c",
    "user.name=rstest-bdd-release",
    "-c",
    "user.email=rstest-bdd-release@invalid",
    "-c",
    "core.autocrlf=false",
)


def commit_candidate_repository(
    archives: cabc.Mapping[str, ArchiveRecord], destination: Path
) -> str:
    """Unpack retained archives into a Git repository and return its URL.

    Parameters
    ----------
    archives:
        Candidate archive records keyed by package name.
    destination:
        Directory to create the repository in.

    Returns
    -------
    str
        ``file:`` URL of the committed candidate repository.
    """
    if destination.exists():
        import shutil

        shutil.rmtree(destination)
    destination.mkdir(parents=True)
    roots: list[str] = []
    for record in archives.values():
        archive = record.path
        root = archive.stem
        extract_archive(archive, root, destination)
        roots.append(root)
    body = "\n".join(f'  "{name}",' for name in sorted(roots))
    (destination / "Cargo.toml").write_text(
        f'[workspace]\nresolver = "2"\nmembers = [\n{body}\n]\n', encoding="utf-8"
    )
    for args in (
        ("init", "--quiet", "--initial-branch=main"),
        ("add", "--all", "--force"),
        ("commit", "--quiet", "--message=candidates"),
    ):
        outcome = run_command(
            ["git", *_GIT_IDENTITY, *args], cwd=destination, timeout=300
        )
        outcome.require(f"git {args[0]} in candidate repository")
    return destination.resolve().as_uri()


def active_packages(
    graph: CargoGraph, root: str | None = None
) -> tuple[dict[str, object], ...]:
    """Return the active packages with floors and sources.

    Parameters
    ----------
    graph:
        The resolved graph.
    root:
        Start identifier; defaults to the graph root.

    Returns
    -------
    tuple[dict[str, object], ...]
        Name, version, declared floor and source of each active dependency.
    """
    start = root or graph.root
    records: list[dict[str, object]] = []
    for identity in sorted(graph.active_reachable(start)):
        package = graph.packages.get(identity)
        if package is None or identity == start:
            continue
        records.append({
            "name": package.name,
            "version": package.version,
            "rust_version": package.rust_version,
            "source": package.source,
        })
    return tuple(records)


def source_problems(
    graph: CargoGraph,
    archives: cabc.Mapping[str, ArchiveRecord],
    repository: str,
    *,
    expect_candidate: bool,
) -> list[str]:
    """Return source and version mismatches for first-party packages.

    Parameters
    ----------
    graph:
        The resolved graph.
    archives:
        Candidate archives keyed by name.
    repository:
        Candidate Git repository URL, empty in registry mode.
    expect_candidate:
        Whether first-party packages must come from *repository* rather than
        crates.io.

    Returns
    -------
    list[str]
        One message per mismatched package; empty when all match.
    """
    problems: list[str] = []
    for package in graph.packages.values():
        if package.name not in archives:
            continue
        problem = _source_problem(
            package,
            archives[package.name],
            repository,
            expect_candidate=expect_candidate,
        )
        if problem is not None:
            problems.append(problem)
    return problems


def _source_problem(
    package: ResolvedPackage,
    archive: ArchiveRecord,
    repository: str,
    *,
    expect_candidate: bool,
) -> str | None:
    """Return the source or version mismatch for one package, if any."""
    source = package.source or ""
    if expect_candidate:
        return _candidate_problem(package, archive, source, repository)
    if source not in CRATES_IO_SOURCES:
        return (
            f"{package.name} {package.version} came from {package.source}, "
            "not crates.io"
        )
    if package.version != archive.version:
        return (
            f"{package.name} resolved to {package.version} from crates.io; "
            f"the qualified version is {archive.version}"
        )
    return None


def _candidate_problem(
    package: ResolvedPackage,
    archive: ArchiveRecord,
    source: str,
    repository: str,
) -> str | None:
    """Return the candidate-source mismatch for one package, if any."""
    if not source.startswith(f"git+{repository}"):
        return (
            f"{package.name} {package.version} came from {package.source}, "
            "not the candidate repository"
        )
    if package.version != archive.version:
        return (
            f"{package.name} resolved to {package.version}; candidate is "
            f"{archive.version}"
        )
    return None
