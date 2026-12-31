"""Package the publishable release train into a retained candidate directory.

Preparation is separate from inspection and upload. This module reads the
release train from ``lading.toml`` and runs ``cargo package`` for each crate in
order, with temporary sibling patches so unpublished workspace crates can
package, into a dedicated target directory. The resulting ``.crate`` files
are copied to a retained candidate directory whose path the caller owns; the
normalized manifests they carry do not include those temporary patches.
"""

import shutil
import typing as typ

from release_command import ReleaseGateError, run_command
from release_inventory import CandidateSet, inspect_package_dir

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path


def package_train(
    repository: Path,
    targets: cabc.Mapping[str, Path],
    *,
    target_dir: Path,
    packages: cabc.Sequence[str],
) -> list[Path]:
    """Package *packages* from *repository* into *target_dir*.

    Parameters
    ----------
    repository:
        Workspace root.
    targets:
        Local crate paths keyed by package name, patched into crates.io for the
        duration of packaging so unpublished siblings resolve.
    target_dir:
        Cargo target directory to write ``package/*.crate`` into.
    packages:
        Package names to package, in release order.

    Returns
    -------
    list[Path]
        The produced ``.crate`` files.

    Raises
    ------
    ReleaseGateError
        If Cargo is unavailable or packaging fails.
    """
    patch_args: list[str] = []
    for name in sorted(targets):
        patch_args.extend([
            "--config",
            f"patch.crates-io.{name}.path={targets[name]}",
        ])
    selected: list[str] = []
    for name in packages:
        selected.extend(["-p", name])
    outcome = run_command(
        [
            "cargo",
            "package",
            "--allow-dirty",
            "--no-verify",
            "--target-dir",
            str(target_dir),
            *selected,
            *patch_args,
        ],
        cwd=repository,
        timeout=1200,
    )
    outcome.require("cargo package")
    archives = sorted((target_dir / "package").glob("*.crate"))
    if not archives:
        message = f"cargo package wrote no archives into {target_dir / 'package'}"
        raise ReleaseGateError(message)
    return archives


def retain_candidate(
    repository: Path,
    archives: cabc.Sequence[Path],
    destination: Path,
) -> CandidateSet:
    """Copy *archives* into *destination* and inspect them.

    Parameters
    ----------
    repository:
        Repository root holding ``lading.toml`` and the workspace manifest.
    archives:
        The ``.crate`` files to retain.
    destination:
        Candidate directory to create; stale archives are not carried over.

    Returns
    -------
    CandidateSet
        The inspected candidate archives in release order.

    Raises
    ------
    ReleaseGateError
        If the destination already holds archives or the set is invalid.
    """
    if destination.exists():
        stale = sorted(destination.glob("*.crate"))
        if stale:
            message = (
                f"candidate directory {destination} already holds archives; "
                "remove it before preparing a new candidate"
            )
            raise ReleaseGateError(message)
    destination.mkdir(parents=True, exist_ok=True)
    for archive in archives:
        shutil.copy2(archive, destination / archive.name)
    return inspect_package_dir(repository, destination)
