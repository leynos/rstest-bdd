"""Choose the build-cache root for published public-API comparisons.

The published diff writes a standalone downloader manifest under its target
directory. That directory must be absolute and outside the workspace: a relative
root makes the manifest location depend on the caller's working directory, and
one inside the workspace is rejected by Cargo as an unlisted package member.
The complete target path, with symlinks resolved, is checked so a symlinked
published leaf cannot place the manifest inside the workspace. This module owns
that choice so every source of a cache path is validated in one place.

The environment mapping and home directory are injected by the CLI edge, so
cache selection reads no ambient process environment or home directory. A
caller that supplies ``home=None`` reports that the home directory is
unavailable rather than probing for one. Resolving a cache path still reads the
filesystem and can fail; that failure is reported as
:class:`PublishedTargetDirectoryError` rather than escaping to the CLI.
"""

import dataclasses
import typing as typ
from pathlib import Path

if typ.TYPE_CHECKING:
    import collections.abc as cabc


@dataclasses.dataclass(frozen=True, slots=True)
class CacheEnvironment:
    """The process inputs cache-root selection uses, captured at the edge.

    Attributes
    ----------
    environment : collections.abc.Mapping[str, str]
        Environment variables, including any ``XDG_CACHE_HOME`` setting.
    home : pathlib.Path | None
        The home directory used for the fallback cache, or ``None`` when the
        platform could not resolve one.
    """

    environment: cabc.Mapping[str, str]
    home: Path | None


class PublishedTargetDirectoryError(RuntimeError):
    """No cache root outside the workspace could be chosen for the diff.

    Also raised when a candidate cache path cannot be resolved on the
    filesystem, such as through a symlink loop.
    """

    def __init__(self, workspace: Path, detail: str) -> None:
        """Name the workspace and the reason its cache root is unusable."""
        super().__init__(
            f"could not choose a cache directory outside {workspace}: {detail};"
            " set XDG_CACHE_HOME to an absolute directory outside the workspace"
        )
        self.detail = detail


def cache_base(
    workspace: Path,
    leaf: Path,
    *,
    environment: cabc.Mapping[str, str],
    home: Path | None,
) -> Path:
    """Return a cache root whose *leaf* target stays outside *workspace*.

    Both the cache root and the published build *leaf* beneath it must stay
    outside the workspace, so the downloader manifest can never become a
    workspace member.

    Parameters
    ----------
    workspace : Path
        The resolved repository root.
    leaf : Path
        The published build path beneath the chosen cache root.
    environment : collections.abc.Mapping[str, str]
        Environment variables consulted for ``XDG_CACHE_HOME``.
    home : Path | None
        The home directory for the fallback cache, or ``None`` when it is
        unavailable.

    Returns
    -------
    Path
        A validated cache root.

    Raises
    ------
    PublishedTargetDirectoryError
        When neither an XDG cache root nor the home cache is usable, or a
        candidate path cannot be resolved on the filesystem.
    """
    xdg_root = _xdg_cache_root(environment, workspace, leaf)
    if xdg_root is not None:
        return xdg_root
    home_root, detail = _home_cache_root(home, workspace, leaf)
    if home_root is not None:
        return home_root
    raise PublishedTargetDirectoryError(workspace, detail)


def _xdg_cache_root(
    environment: cabc.Mapping[str, str],
    workspace: Path,
    leaf: Path,
) -> Path | None:
    """Return a usable XDG cache root, or `None` when it is unset or unusable."""
    xdg = environment.get("XDG_CACHE_HOME")
    if not xdg:
        return None
    return _validated_cache_root(Path(xdg), workspace, leaf)


def _home_cache_root(
    home: Path | None,
    workspace: Path,
    leaf: Path,
) -> tuple[Path | None, str]:
    """Return (validated home cache root, "") or `(None, nothing usable detail)`."""
    if home is None:
        return None, "the home directory is unavailable"
    cache = home / ".cache"
    root = _validated_cache_root(cache, workspace, leaf)
    if root is not None:
        return root, ""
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
    return None, detail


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
    """Return whether *candidate* resolves to *workspace* or below it.

    Parameters
    ----------
    candidate : Path
        The cache path to resolve.
    workspace : Path
        The resolved repository root.

    Returns
    -------
    bool
        Whether the resolved path is *workspace* or one of its descendants.

    Raises
    ------
    PublishedTargetDirectoryError
        When *candidate* cannot be resolved because of a symlink loop or
        another filesystem error.
    """
    try:
        try:
            resolved = candidate.resolve(strict=True)
        except FileNotFoundError:
            resolved = candidate.resolve()
    except (OSError, RuntimeError) as error:
        detail = f"could not resolve cache path {candidate}: {error}"
        raise PublishedTargetDirectoryError(workspace, detail) from error
    return resolved.is_relative_to(workspace)
