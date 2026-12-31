"""Shared helpers for the library and CLI case runners.

Both runners resolve a workspace with the exact floor toolchain and render the
same failure evidence. This module holds those shared pieces — lockfile
generation and metadata parsing, offender rendering, the per-case Cargo
binding, and the resolver-3 capability check — so the two runners do not
duplicate them.
"""

import hashlib
import typing as typ

from release_cargo import Cargo, prepare_environment
from release_command import ReleaseGateError
from release_metadata import exact_toolchain, parse_metadata
from release_toolchain import installed_toolchain

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_consumer import Case
    from release_graph import CargoGraph


def resolve(
    cargo: Cargo,
    directory: Path,
    root_name: str | None = None,
    target: str | None = None,
) -> tuple[CargoGraph | None, str, str]:
    """Generate a lockfile and read the graph; return graph, digest or error.

    Parameters
    ----------
    cargo:
        The floor Cargo bound to the isolated environment.
    directory:
        The consumer workspace.
    root_name:
        Package whose node is the root of a virtual workspace.
    target:
        Host target triple for ``--filter-platform``; omitted in the offline
        fixture, which has no platform-specific dependencies.

    Returns
    -------
    tuple[CargoGraph | None, str, str]
        The graph or ``None``, the lockfile digest, and the failure text.
    """
    lock = cargo(("generate-lockfile",), directory)
    if not lock.is_success:
        status = "timeout" if lock.timed_out else f"exit {lock.exit_code}"
        detail = lock.stderr.strip()[-2000:]
        return None, "", f"cargo generate-lockfile failed ({status}): {detail}"
    metadata_args = ["metadata", "--format-version", "1", "--locked"]
    if target:
        metadata_args.extend(["--filter-platform", target])
    meta = cargo(tuple(metadata_args), directory)
    if not meta.is_success:
        status = "timeout" if meta.timed_out else f"exit {meta.exit_code}"
        detail = meta.stderr.strip()[-2000:]
        return None, "", f"cargo metadata failed ({status}): {detail}"
    digest = ""
    lock_path = directory / "Cargo.lock"
    if lock_path.is_file():
        digest = hashlib.sha256(lock_path.read_bytes()).hexdigest()
    try:
        return parse_metadata(meta.stdout, root_name), digest, ""
    except ReleaseGateError as error:
        return None, digest, str(error)


def offender_chains(offenders: cabc.Sequence[dict[str, object]]) -> str:
    """Render offender records with their active dependency chains."""
    return "; ".join(
        f"{o['name']} {o['version']} ({o['rust_version']}) via "
        + " -> ".join(typ.cast("list[str]", o["path"]))
        for o in offenders
    )


def chain_failure(
    graph: CargoGraph,
    names: cabc.Sequence[str],
    root: str | None,
) -> str:
    """Render reachable packages with their active chains."""
    parts = [
        " -> ".join(chain) for name in names for chain in graph.active_paths(name, root)
    ]
    return "; ".join(parts)


def case_cargo(
    case: Case,
    scratch: Path,
    inherited: cabc.Mapping[str, str],
) -> tuple[Cargo, Path]:
    """Return the case's :class:`Cargo` and its case directory.

    Returns
    -------
    tuple[Cargo, Path]
        The Cargo binding and the per-case scratch directory.
    """
    toolchain = installed_toolchain(exact_toolchain(case.floor))
    cargo_home = scratch / "cargo-home"
    cargo_home.mkdir(parents=True, exist_ok=True)
    target_dir = scratch / "target" / case.name
    environment = prepare_environment(inherited, toolchain, cargo_home, target_dir)
    return Cargo(toolchain, environment), scratch / "cases" / case.name


def supports_resolver3(floor: str) -> bool:
    """Return whether the floor compiler understands resolver 3."""
    major, minor, *_ = (int(part) for part in floor.split(".")[:2])
    return (major, minor) >= (1, 84)
