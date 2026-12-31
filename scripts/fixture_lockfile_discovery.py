#!/usr/bin/env python3
"""Discover the standalone fixture manifests the lockfile gate covers.

Standalone fixture crates opt out of the workspace with a ``[workspace]``
stanza, use local ``path =`` dependencies, and commit their own ``Cargo.lock``
so nested ``--locked`` invocations stay hermetic; a dependency bump therefore
stales them. Discovery lives apart from the gate's Cargo plumbing so the
validation gate, the refresh path, and the mutation lane's dependency prefetch
all resolve one fixture set, and so the gate script stays inside the 400-line
module budget.
"""

import tomllib
import typing as typ

from fixture_lockfile_reporting import FixtureLockfileError

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

#: Directory names the scan never descends into: build output, tool caches and
#: editor state can all hold generated manifests that are not fixtures. The uv
#: caches are the large ones: they hold unpacked third-party trees, and walking
#: them made a discovery pass that the per-invocation validator performs take
#: hundreds of milliseconds instead of tens.
EXCLUDED_DIRECTORIES = frozenset({
    ".git",
    ".uv-cache",
    ".uv-tools",
    ".venv",
    ".vtcode",
    "node_modules",
    "target",
})

#: Manifests that opt out of the workspace but resolve against artefacts staged
#: under ``target/`` by ``make stage-published-gpui-e2e``. They have no lockfile
#: to validate until that staging runs, so they stay on their own targets.
STAGED_FIXTURES = frozenset({"tests/fixtures/published-gpui-e2e"})


def iter_cargo_manifests(root: Path) -> cabc.Iterator[Path]:
    """Yield every ``Cargo.toml`` beneath *root*, pruning excluded directories.

    Walking manually (rather than ``Path.rglob``) keeps build output such as
    ``target/`` and nested scratch copies out of the discovery set. The walk
    descends only into real directories, so a symlink cannot send it back up
    its own tree and have the same subtree re-walked until the platform's
    symlink limit is reached.

    Yields
    ------
    Path
        The next manifest beneath *root*, outside the excluded directories.
    """
    stack = [root]
    while stack:
        directory = stack.pop()
        try:
            entries = sorted(directory.iterdir())
        except OSError:
            continue
        for entry in entries:
            if entry.name in EXCLUDED_DIRECTORIES:
                continue
            if entry.is_dir(follow_symlinks=False):
                stack.append(entry)
            elif entry.name == "Cargo.toml" and entry.is_file():
                yield entry


def _read_manifest(manifest: Path) -> dict[str, object] | None:
    """Parse *manifest* as TOML, or return None when it cannot be read.

    Classification reads the parsed document rather than the raw text so a
    comment or an unrelated string value can never pass for a declaration.

    Parameters
    ----------
    manifest : Path
        The manifest to parse.

    Returns
    -------
    dict[str, object] | None
        The manifest's tables, or None when the file is unreadable or is not
        valid TOML.
    """
    try:
        with manifest.open("rb") as handle:
            return tomllib.load(handle)
    except OSError, tomllib.TOMLDecodeError:
        return None


def _holds_path_key(value: object) -> bool:
    """Return whether *value* holds a ``path`` key anywhere beneath it."""
    match value:
        case dict():
            return "path" in value or any(
                _holds_path_key(item) for item in value.values()
            )
        case list():
            return any(_holds_path_key(item) for item in value)
        case _:
            return False


def _value_declares_local_source(key: str, value: dict[str, object]) -> bool:
    """Return whether *value* declares a local source for TOML table *key*."""
    if key.endswith("dependencies") or key in {"patch", "replace"}:
        return _holds_path_key(value)
    return _declares_local_source(value)


def _declares_local_source(table: cabc.Mapping[str, object]) -> bool:
    """Return whether *table* resolves a dependency from the local filesystem.

    Cargo reads dependency specifications from the ``dependencies``,
    ``dev-dependencies``, ``build-dependencies``, and ``workspace`` tables —
    including their ``target``-qualified and table-per-dependency spellings —
    and takes path overrides from the ``patch`` tables and the deprecated
    ``replace`` tables. Following every nested table reaches all of those
    spellings.

    Returns
    -------
    bool
        True when one of those specifications names a local path source.
    """
    for key, value in table.items():
        if isinstance(value, dict) and _value_declares_local_source(key, value):
            return True
    return False


def is_standalone_workspace(manifest: Path) -> bool:
    """Return whether *manifest* opts out of the root workspace.

    A fixture excludes itself from the enclosing workspace by declaring its own
    ``[workspace]`` section. The stanza usually carries no members, so the check
    looks for the section rather than for a member list.

    Parameters
    ----------
    manifest : Path
        The manifest under test.

    Returns
    -------
    bool
        True when the manifest declares its own ``[workspace]`` section.
    """
    data = _read_manifest(manifest)
    return data is not None and "workspace" in data


def has_path_dependency(manifest: Path) -> bool:
    """Return whether *manifest* declares at least one local ``path`` source.

    Parameters
    ----------
    manifest : Path
        The manifest under test.

    Returns
    -------
    bool
        True when at least one dependency resolves from the local filesystem.
    """
    data = _read_manifest(manifest)
    return data is not None and _declares_local_source(data)


def is_staged_fixture(manifest: Path, root: Path) -> bool:
    """Return whether *manifest* resolves against ``target/`` staged artefacts.

    The published-GPUI end-to-end fixture patches crates.io dependencies onto
    ``target/published-gpui-e2e/`` package extractions that only exist after
    ``make stage-published-gpui-e2e``. It therefore has no resolvable graph
    until staging runs and is validated by the dedicated targets instead.

    Parameters
    ----------
    manifest : Path
        The manifest under test.
    root : Path
        The repository root the manifest lives beneath.

    Returns
    -------
    bool
        True when the manifest belongs to a staged fixture directory.
    """
    try:
        return manifest.parent.relative_to(root).as_posix() in STAGED_FIXTURES
    except ValueError:
        return False


def is_workspace_root(manifest: Path, root: Path) -> bool:
    """Return whether *manifest* is the root workspace manifest itself.

    The root manifest resolves through the workspace resolver against the root
    lockfile, which the ordinary workspace build already validates. The fixture
    gate covers only the crates that opted out of that resolver.

    Parameters
    ----------
    manifest : Path
        The manifest under test.
    root : Path
        The repository root the manifest lives beneath.

    Returns
    -------
    bool
        True when *manifest* is the workspace root manifest.
    """
    return manifest == root / "Cargo.toml"


def discover_fixture_manifests(root: Path) -> list[Path]:
    """Return every standalone fixture manifest beneath *root*, sorted.

    A manifest qualifies when it opts out of the workspace with ``[workspace]``,
    uses a local ``path =`` dependency, and commits a sibling ``Cargo.lock``.

    Parameters
    ----------
    root : Path
        The repository root to scan.

    Returns
    -------
    list[Path]
        The sorted authoritative fixture manifests.

    Raises
    ------
    FixtureLockfileError
        No fixture manifest was found, so the gate's contract is broken.
    """
    manifests = [
        path
        for path in iter_cargo_manifests(root)
        if is_standalone_workspace(path)
        and has_path_dependency(path)
        and (path.parent / "Cargo.lock").is_file()
        and not is_staged_fixture(path, root)
        and not is_workspace_root(path, root)
    ]
    if not manifests:
        raise FixtureLockfileError(FixtureLockfileError.no_manifests_message())
    return sorted(manifests)


#: Fixtures no Nextest test route spawns Cargo against, by root-relative
#: directory.
#:
#: ``published-gpui-0-2-2`` is validated by its own ``make`` targets and
#: resolves ``gpui`` from crates.io rather than the workspace's vendored path,
#: so no test builds it. Prefetching it would spend a network round trip on
#: packages nothing under test needs, and the Nextest setup list deliberately
#: omits it. The ``tools/rust-glancer`` fixtures are spawned only by the
#: dedicated ``make test-rust-glancer`` route, which prefetches them itself
#: before its offline run, so Nextest never needs them. The workspace root is
#: also absent from this set: the root manifest is not a fixture, but its test
#: binaries do spawn Cargo, so it is added back explicitly by
#: :func:`discover_prefetched_manifests`.
UNSPAWNED_FIXTURES = frozenset({
    "tests/fixtures/published-gpui-0-2-2",
    "tools/rust-glancer/fixture",
    "tools/rust-glancer/fixture-renamed",
})


def is_unspawned(manifest: Path, root: Path) -> bool:
    """Return whether *manifest* belongs to a fixture no test spawns.

    Parameters
    ----------
    manifest : Path
        The fixture manifest to classify.
    root : Path
        The repository root :data:`UNSPAWNED_FIXTURES` entries are relative
        to.

    Returns
    -------
    bool
        True when the manifest's own directory is declared unspawned.
    """
    try:
        relative = manifest.parent.relative_to(root).as_posix()
    except ValueError:
        return False
    return relative in UNSPAWNED_FIXTURES


def discover_prefetched_manifests(root: Path) -> list[Path]:
    """Return the workspace root plus every fixture a test route spawns.

    This is the manifest set the Nextest setup scripts cover and therefore the
    set one ``make test`` invocation validates. Sharing the fixture discovery
    with the lockfile gate makes a new fixture enter both the gate and the
    setup list together; the one fixture no test spawns is excluded by
    :data:`UNSPAWNED_FIXTURES`, and the literal setup list's parity contract
    keeps that exclusion visible.

    Parameters
    ----------
    root : Path
        The repository root to scan.

    Returns
    -------
    list[Path]
        The root manifest followed by the spawned fixture manifests, sorted.

    Examples
    --------
    The root's own test binaries spawn Cargo, so the root comes first::

        discover_prefetched_manifests(root)[0] == root / "Cargo.toml"
    """
    fixtures = [
        manifest
        for manifest in discover_fixture_manifests(root)
        if not is_unspawned(manifest, root)
    ]
    return [root / "Cargo.toml", *fixtures]
