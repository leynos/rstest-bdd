"""Package the publishable release train into a retained candidate directory.

Preparation is separate from inspection and upload. This module reads the
release train from ``lading.toml`` and runs ``cargo package`` for each crate in
order, with temporary sibling patches so unpublished workspace crates can
package, into a dedicated target directory. The resulting ``.crate`` files
are copied to a retained candidate directory whose path the caller owns; the
normalized manifests they carry do not include those temporary patches.
"""

import json
import shutil
import typing as typ

from release_command import ReleaseGateError, run_command
from release_inventory import CandidateSet, inspect_package_dir

#: File in the candidate directory recording the packaged source revision.
REVISION_STAMP = ".source-revision"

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
        quoted = json.dumps(str(targets[name]), ensure_ascii=False)
        patch_args.extend(["--config", f"patch.crates-io.{name}.path={quoted}"])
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


def source_revision(repository: Path) -> str:
    """Return the Git commit the repository is at.

    Parameters
    ----------
    repository:
        Repository root.

    Returns
    -------
    str
        Full commit hash.
    """
    outcome = run_command(["git", "rev-parse", "HEAD"], cwd=repository, timeout=60)
    outcome.require("git rev-parse HEAD")
    return outcome.stdout.strip()


def worktree_is_clean(repository: Path) -> bool:
    """Return whether *repository* has no tracked or untracked package inputs.

    Ignored files (build output such as ``target/``) stay exempt: Cargo's
    default packaged file set excludes them, so they cannot make an archive
    differ from its recorded revision. A non-ignored untracked file, however,
    would be packaged into an archive stamped with a commit that does not
    contain it.

    Returns
    -------
    bool
        Whether ``git status --porcelain`` reports no tracked change or
        untracked non-ignored file.
    """
    outcome = run_command(
        ["git", "status", "--porcelain"],
        cwd=repository,
        timeout=60,
    )
    outcome.require("git status --porcelain")
    return not outcome.stdout.strip()


def ensure_clean_tree(repository: Path) -> None:
    """Refuse to package a candidate from a working tree with local changes.

    Raises
    ------
    ReleaseGateError
        If any tracked file differs from the recorded revision or an
        untracked, non-ignored file would enter the packaged archives.
    """
    if not worktree_is_clean(repository):
        message = (
            "working tree has uncommitted or untracked files; commit them "
            "before packaging a release candidate so the archives match the "
            "recorded revision"
        )
        raise ReleaseGateError(message)


def read_stamp(destination: Path) -> str | None:
    """Return the source revision stamped into *destination*, if readable."""
    stamp = destination / REVISION_STAMP
    if not stamp.is_file():
        return None
    return stamp.read_text(encoding="utf-8").strip() or None


def _write_stamp(destination: Path, revision: str) -> None:
    """Write *revision* into the candidate directory's stamp file."""
    (destination / REVISION_STAMP).write_text(revision + "\n", encoding="utf-8")


def _clear_stale(destination: Path) -> None:
    """Remove stale archives and stamp from *destination* before repackaging."""
    if not destination.exists():
        return
    for archive in destination.glob("*.crate"):
        archive.unlink()
    stamp = destination / REVISION_STAMP
    if stamp.exists():
        stamp.unlink()


def retain_candidate(
    repository: Path,
    archives: cabc.Sequence[Path],
    destination: Path,
    *,
    source_revision: str,
) -> CandidateSet:
    """Copy *archives* into *destination*, stamp the revision and inspect them.

    A destination that holds archives stamped with another revision is stale
    and is cleared before the new archives are copied. The stamp binds the
    retained candidate to the commit it was packaged from so qualification
    cannot reuse archives of unknown origin.

    Parameters
    ----------
    repository:
        Repository root holding ``lading.toml`` and the workspace manifest.
    archives:
        The ``.crate`` files to retain.
    destination:
        Candidate directory to create or refresh.
    source_revision:
        Git commit the archives were packaged from.

    Returns
    -------
    CandidateSet
        The inspected candidate archives in release order.
    """
    ensure_clean_tree(repository)
    _clear_stale(destination)
    destination.mkdir(parents=True, exist_ok=True)
    for archive in archives:
        shutil.copy2(archive, destination / archive.name)
    _write_stamp(destination, source_revision)
    return inspect_package_dir(repository, destination)
