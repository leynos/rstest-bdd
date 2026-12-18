"""Choose the build-cache root for published public-API comparisons.

The published diff writes a standalone downloader manifest under its target
directory. That directory must be absolute and outside the workspace: a relative
root makes the manifest location depend on the caller's working directory, and
one inside the workspace is rejected by Cargo as an unlisted package member.
This module owns that choice so every source of a cache path is validated in
one place.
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


def cache_base(workspace: Path) -> Path:
    """Return an absolute cache root outside *workspace*.

    A cache failure is reported as `PublishedTargetDirectoryError` when neither
    an XDG cache root nor the home cache is usable.

    Returns
    -------
    Path
        A validated cache root.
    """
    xdg_root = _xdg_cache_root(workspace)
    return xdg_root if xdg_root is not None else _home_cache_root(workspace)


def _xdg_cache_root(workspace: Path) -> Path | None:
    """Return a usable XDG cache root, or `None` when it is unset or unusable."""
    xdg = os.environ.get("XDG_CACHE_HOME")
    return _validated_cache_root(Path(xdg), workspace) if xdg else None


def _home_cache_root(workspace: Path) -> Path:
    """Return the validated home cache root, or raise."""
    try:
        home = Path.home()
    except RuntimeError as error:
        detail = f"the home directory is unavailable ({error})"
        raise PublishedTargetDirectoryError(workspace, detail) from error
    cache = home / ".cache"
    root = _validated_cache_root(cache, workspace)
    if root is not None:
        return root
    detail = (
        f"the default cache directory {cache} is not an absolute path"
        " outside the workspace"
    )
    raise PublishedTargetDirectoryError(workspace, detail)


def _validated_cache_root(candidate: Path, workspace: Path) -> Path | None:
    """Return *candidate* when it is absolute and outside *workspace*."""
    if candidate.is_absolute() and not candidate.resolve().is_relative_to(workspace):
        return candidate
    return None
