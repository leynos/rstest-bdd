"""Build fresh downstream consumer workspaces for the v0.7.0 floor matrix.

Each case is a standalone Cargo workspace created under the gate's scratch
directory — outside the checkout, with no pre-existing lockfile, its own
``CARGO_HOME``, and a scrubbed environment — whose root package depends on the
candidate crates at their exact versions. The workspace declares resolver 2
and ``resolver.incompatible-rust-versions = "allow"`` so the verdict reflects
what a new downstream resolver-2 consumer would pick. A separate control
workspace uses resolver 3 with ``fallback``; it is recorded for diagnosis and
never changes the verdict.

Candidate mode substitutes the retained archives through ``[patch.crates-io]``
entries pointing at a temporary Git repository holding the unpacked archives.
A Git dependency has its lint levels capped the way a registry dependency does,
so the consumer sees the same crate the registry would deliver; the patch is
only a substitution for the exact versions recorded in the candidate inventory.
"""

import dataclasses as dc
import json
import shutil
import typing as typ

from release_command import ReleaseGateError

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_archives import ArchiveRecord

#: The resolver-2 policy that makes the verdict.
VERDICT_RESOLVER = "2"
VERDICT_POLICY = "allow"
#: The resolver-3 comparison.
CONTROL_RESOLVER = "3"
CONTROL_POLICY = "fallback"

#: Manifest lines that make an unused root dependency a hard error. Cargo
#: stable 1.88 has no ``[lints.cargo]`` table, so the Rust lint that detects
#: single-binary unused dependencies is the portable equivalent.
_UNUSED_DEPENDENCY_LINT = '[lints.rust]\nunused_crate_dependencies = "deny"\n'


@dc.dataclass(frozen=True, slots=True)
class Case:
    """One consumer selection in the release qualification matrix.

    Attributes
    ----------
    name:
        Stable case identifier recorded in the report.
    floor:
        Consumer's declared ``rust-version`` and the toolchain to build with.
    roots:
        Root dependencies: (package name, manifest requirement, features,
        default-features).
    source:
        ``"candidate"`` for retained archives, ``"registry"`` for published
        versions.
    canary:
        Source of the consumer binary.
    extra_manifest:
        Additional manifest text appended after the package/dependency
        tables, such as a ``[patch.crates-io]`` override for a crates.io
        dependency.
    run:
        Whether the built binary is executed as part of the case.
    fixtures:
        Path-to-content files written beside the canary, such as the Gherkin
        feature the scenario reads.
    """

    name: str
    floor: str
    roots: tuple[tuple[str, str, tuple[str, ...], bool], ...]
    source: str
    canary: str
    extra_manifest: str = ""
    run: bool = True
    fixtures: tuple[tuple[str, str], ...] = ()


def _fixture_files(case: Case) -> dict[str, str]:
    """Return the fixture files a case writes beside its canary."""
    return dict(case.fixtures)


def reset_directory(directory: Path) -> None:
    """Remove *directory* and its contents when present.

    The gate owns its per-case scratch nodes, so removing them before a run
    makes repeated qualification and registry verification start fresh instead
    of failing the consumer writer's existing-directory guard.

    Parameters
    ----------
    directory:
        Scratch directory to clear, such as a case workspace or unpacked CLI
        archive.
    """
    if directory.exists():
        shutil.rmtree(directory)


@dc.dataclass(frozen=True, slots=True)
class Mode:
    """How a consumer workspace resolves.

    Attributes
    ----------
    resolver:
        Workspace resolver version.
    policy:
        ``resolver.incompatible-rust-versions`` value.
    """

    resolver: str
    policy: str


#: The mode whose verdict counts.
AS_CONSUMER = Mode(VERDICT_RESOLVER, VERDICT_POLICY)
#: The comparison recorded beside it.
CONTROL = Mode(CONTROL_RESOLVER, CONTROL_POLICY)


def _dependency_line(
    name: str, requirement: str, features: tuple[str, ...], *, default: bool
) -> str:
    """Render one dependency declaration for the consumer manifest."""
    feature_list = ", ".join(json.dumps(feature) for feature in features)
    rendered = f"default-features = {str(default).lower()}"
    if feature_list:
        rendered += f", features = [{feature_list}]"
    return f'{name} = {{ version = "{requirement}", {rendered} }}'


@dc.dataclass(frozen=True, slots=True)
class Substitution:
    """Where candidate archives are substituted from.

    Attributes
    ----------
    records:
        Candidate archives keyed by name, used to patch the release set.
    repository:
        ``file:`` URL of the candidate Git repository, empty for registry
        mode.
    """

    records: cabc.Mapping[str, ArchiveRecord]
    repository: str = ""

    def patch_lines(self) -> list[str]:
        """Render the ``[patch.crates-io]`` substitution of the release set."""
        if not self.repository:
            return []
        return [
            "",
            "[patch.crates-io]",
            *(
                f"{name} = {{ git = {json.dumps(self.repository)} }}"
                for name in sorted(self.records)
            ),
        ]


@dc.dataclass(frozen=True, slots=True)
class CliArchive:
    """The unpacked ``cargo-bdd`` package used as a workspace member.

    Attributes
    ----------
    root:
        Directory where the archive was unpacked.
    package_dir_name:
        Directory name of the unpacked package.
    """

    root: Path
    package_dir_name: str

    @property
    def member(self) -> Path:
        """Path of the unpacked package directory."""
        return self.root / self.package_dir_name


def write_consumer(
    directory: Path,
    case: Case,
    mode: Mode,
    substitution: Substitution,
) -> None:
    """Create a standalone consumer workspace with no lockfile.

    Parameters
    ----------
    directory:
        Directory to create; must not already exist.
    case:
        The selection being checked.
    mode:
        Resolver and floor policy to write into the workspace configuration.
    substitution:
        Candidate records and repository URL used to patch the release set.
    """
    _require_new_consumer(directory, case, substitution)
    src = directory / "src"
    src.mkdir(parents=True)
    (directory / ".cargo").mkdir()
    for name, body in _fixture_files(case).items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")
    (directory / ".cargo" / "config.toml").write_text(
        f'[resolver]\nincompatible-rust-versions = "{mode.policy}"\n',
        encoding="utf-8",
    )
    (directory / "Cargo.toml").write_text(
        _consumer_manifest(case, mode, substitution), encoding="utf-8"
    )
    (src / "main.rs").write_text(case.canary, encoding="utf-8")


def _require_new_consumer(
    directory: Path, case: Case, substitution: Substitution
) -> None:
    """Raise before writing when the target or candidate substitution is bad."""
    if directory.exists():
        message = f"consumer directory {directory} already exists"
        raise ReleaseGateError(message)
    if case.source != "candidate":
        return
    missing = [
        name
        for name, *_ in case.roots
        if _is_first_party(name) and name not in substitution.records
    ]
    if missing:
        message = f"{case.name}: roots not in candidate set: {', '.join(missing)}"
        raise ReleaseGateError(message)


def _consumer_manifest(case: Case, mode: Mode, substitution: Substitution) -> str:
    """Render the standalone consumer ``Cargo.toml`` text."""
    patch = substitution if case.source == "candidate" else Substitution({})
    package = [
        "[package]",
        f'name = "{case.name}"',
        'version = "0.0.0"',
        f'edition = "{_edition(case.floor)}"',
        f'rust-version = "{case.floor}"',
        "publish = false",
        "",
        "[workspace]",
        f'resolver = "{mode.resolver}"',
        "",
        "[dependencies]",
        *(
            _dependency_line(name, requirement, features, default=default)
            for name, requirement, features, default in case.roots
        ),
        *patch.patch_lines(),
        "",
        _UNUSED_DEPENDENCY_LINT,
        case.extra_manifest,
    ]
    return "\n".join(package)


def write_cli_workspace(
    directory: Path,
    *,
    archive: CliArchive,
    substitution: Substitution,
    mode: Mode,
) -> None:
    """Create a workspace whose member is the unpacked CLI package.

    The CLI case builds the packaged ``cargo-bdd`` binary from its own archive
    as a workspace member rather than as a dependency of a canary root. The
    candidate repository patches every sibling, so the CLI resolves its real
    normal dependency graph while this package remains the local member.

    Parameters
    ----------
    directory:
        Workspace directory to create; must not already exist.
    archive:
        The unpacked CLI package made the workspace member.
    substitution:
        Candidate records and repository URL used to patch the release set.
    mode:
        Resolver and floor policy for the workspace configuration.

    Raises
    ------
    ReleaseGateError
        If *directory* already exists or the member manifest is missing.
    """
    if directory.exists():
        message = f"CLI workspace {directory} already exists"
        raise ReleaseGateError(message)
    member = archive.member
    if not (member / "Cargo.toml").is_file():
        message = f"unpacked CLI package {member} has no manifest"
        raise ReleaseGateError(message)
    directory.mkdir(parents=True)
    shutil.copytree(member, directory / archive.package_dir_name)
    (directory / ".cargo").mkdir()
    (directory / ".cargo" / "config.toml").write_text(
        f'[resolver]\nincompatible-rust-versions = "{mode.policy}"\n',
        encoding="utf-8",
    )
    lines = [
        "[workspace]",
        f'resolver = "{mode.resolver}"',
        f'members = ["{archive.package_dir_name}"]',
        *substitution.patch_lines(),
    ]
    (directory / "Cargo.toml").write_text("\n".join(lines) + "\n", encoding="utf-8")


def _is_first_party(name: str) -> bool:
    """Whether *name* is one of the repository's publishable crates."""
    return name.startswith("rstest-bdd") or name == "cargo-bdd"


def _edition(floor: str) -> str:
    """Return the newest edition the floor's compiler accepts."""
    major, minor = (int(part) for part in floor.split(".")[:2])
    if (major, minor) >= (1, 85):
        return "2024"
    return "2021"
