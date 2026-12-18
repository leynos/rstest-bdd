"""Choose the build-cache root for published public-API comparisons.

The published diff writes a standalone downloader manifest under its target
directory. That directory must be absolute and outside the workspace: a relative
root makes the manifest location depend on the caller's working directory, and
one inside the workspace is rejected by Cargo as an unlisted package member.
The complete target path, with symlinks resolved, is checked so a symlinked
published leaf cannot place the manifest inside the workspace. This module owns
that choice so every source of a cache path is validated in one place.
"""

import os
from pathlib import Path


class PublishedTargetDirectoryError(RuntimeError):
    """No cache root outside the workspace could be chosen for the diff."""

    def __init__(self, workspace: Path, detail: str) -> None:
        """Name the workspace and the reason its cache root is unusable."""
        super().__init__(
            f"could not choose a cache directory outside {workspace}: {detail};"
            " set XDG_CACHE_HOME to an absolute directory outside the workspace"
        )


def cache_base(workspace: Path, leaf: Path) -> Path:
    """Return a cache root whose *leaf* target stays outside *workspace*.

    Both the cache root and the published build *leaf* beneath it must stay
    outside the workspace, so the downloader manifest can never become a
    workspace member. A cache failure is reported as
    `PublishedTargetDirectoryError` when neither an XDG cache root nor the
    home cache is usable.

    Returns
    -------
    Path
        A validated cache root.
    """
    xdg_root = _xdg_cache_root(workspace, leaf)
    return xdg_root if xdg_root is not None else _home_cache_root(workspace, leaf)


def _xdg_cache_root(workspace: Path, leaf: Path) -> Path | None:
    """Return a usable XDG cache root, or `None` when it is unset or unusable."""
    xdg = os.environ.get("XDG_CACHE_HOME")
    if not xdg:
        return None
    return _validated_cache_root(Path(xdg), workspace, leaf)


def _home_cache_root(workspace: Path, leaf: Path) -> Path:
    """Return the validated home cache root, or raise."""
    try:
        home = Path.home()
    except RuntimeError as error:
        detail = f"the home directory is unavailable ({error})"
        raise PublishedTargetDirectoryError(workspace, detail) from error
    cache = home / ".cache"
    root = _validated_cache_root(cache, workspace, leaf)
    if root is not None:
        return root
    if not cache.is_absolute():
        detail = (
            f"the default cache directory {cache} is not an absolute path"
            " outside the workspace"
        )
    else:
        detail = (
            f"the default cache directory {cache} does not place the published"
            " build outside the workspace"
        )
    raise PublishedTargetDirectoryError(workspace, detail)


def _validated_cache_root(candidate: Path, workspace: Path, leaf: Path) -> Path | None:
    """Return *candidate* when absolute and both it and *leaf* stay outside."""
    if candidate.is_absolute() and _is_usable_root(candidate, workspace, leaf):
        return candidate
    return None


def _is_usable_root(root: Path, workspace: Path, leaf: Path) -> bool:
    """Return whether neither *root* nor its *leaf* target lies in *workspace*."""
    return not (
        _is_within_workspace(root, workspace)
        or _is_within_workspace(root / leaf, workspace)
    )


def _is_within_workspace(candidate: Path, workspace: Path) -> bool:
    """Return whether *candidate* resolves to *workspace* or below it."""
    return candidate.resolve().is_relative_to(workspace)
