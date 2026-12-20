"""One configured way of reaching the pinned `cargo public-api` tool.

`PublicApiInvocation` holds the reviewed package, baseline version, feature
selection, toolchain, timeout, and the environment supplied to each child, and
builds the fixed argv for each tool operation. The published build directory is
resolved explicitly through the injected cache environment; `diff_argv` itself
is a pure argv builder.
"""

import dataclasses
import hashlib
import typing as typ
from pathlib import Path

from public_api_cache import (
    CacheEnvironment,
    PublishedTargetDirectoryError,
    cache_base,
)
from public_api_timeout import CHILD_TIMEOUT_SECONDS

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from public_api_configuration import GateConfiguration


@dataclasses.dataclass(frozen=True, slots=True)
class PublicApiInvocation:
    """One configured way of reaching `cargo public-api`.

    Attributes
    ----------
    root : Path
        Repository root the commands run in.
    cargo : str
        Cargo executable that dispatches the tool.
    toolchain : str
        Rust toolchain that supplies rustdoc JSON.
    configuration : GateConfiguration
        The reviewed settings for this surface.
    environment : collections.abc.Mapping[str, str]
        The environment supplied to each child, captured by the entry point.
    timeout : float
        Wall-clock bound in seconds for each child; a stall past it is a gate
        error rather than an indefinite wait.
    """

    root: Path
    cargo: str
    toolchain: str
    configuration: GateConfiguration
    environment: cabc.Mapping[str, str]
    timeout: float = CHILD_TIMEOUT_SECONDS

    def _feature_flags(self) -> tuple[str, ...]:
        """Return the Cargo feature selection forwarded to the tool."""
        flags: list[str] = []
        if self.configuration.all_features:
            flags.append("--all-features")
        if self.configuration.no_default_features:
            flags.append("--no-default-features")
        # One `--features` per name. A comma-joined value is copied verbatim
        # into the published dependency manifest as a single feature whose name
        # contains a comma, so the published comparison fails.
        for feature in self.configuration.features:
            flags.extend(("--features", feature))
        return tuple(flags)

    def base_argv(self) -> tuple[str, ...]:
        """Return the argv shared by the listing and diff operations."""
        return (
            self.cargo,
            f"+{self.toolchain}",
            "public-api",
            "--color",
            "never",
            "-p",
            self.configuration.package,
            *self._feature_flags(),
        )

    def version_argv(self) -> tuple[str, ...]:
        """Return the argv that reports the installed tool version."""
        return (self.cargo, f"+{self.toolchain}", "public-api", "--version")

    def published_target_dir(self, cache: CacheEnvironment) -> Path:
        """Return this selection's build root for the published comparison.

        `cargo-public-api` writes its downloader manifest under
        ``<target-dir>/cargo-public-api/build-root-for-published-crates``,
        keyed by crate name and version alone. Two runs with different feature
        selections would otherwise overwrite each other's manifest, so the
        target directory is keyed by the feature selection. It is stable across
        runs, so repeated builds with the same selection stay incremental.

        The directory stays outside the repository because the downloader
        manifest is a standalone Cargo package; inside the workspace Cargo
        rejects it as not being a member.

        Parameters
        ----------
        cache : CacheEnvironment
            The injected environment and home directory cache selection uses.

        Returns
        -------
        Path
            The build root for this selection's published comparison.

        Raises
        ------
        PublishedTargetDirectoryError
            When no cache root outside the workspace can be selected, or the
            workspace or cache path cannot be resolved on the filesystem.
        """
        configuration = self.configuration
        selection = "\n".join((
            f"all-features={configuration.all_features}",
            f"no-default-features={configuration.no_default_features}",
            *configuration.features,
        ))
        digest = hashlib.sha256(selection.encode("utf-8")).hexdigest()[:16]
        leaf = Path("rstest-bdd-public-api") / digest
        workspace = _resolved_workspace(self.root)
        try:
            root = cache_base(
                workspace,
                leaf,
                environment=cache.environment,
                home=cache.home,
            )
        except PublishedTargetDirectoryError as error:
            raise PublishedTargetDirectoryError(workspace, error.detail) from error
        return root / leaf

    def diff_argv(self, target_dir: Path) -> tuple[str, ...]:
        """Return the argv that diffs against the published release.

        Parameters
        ----------
        target_dir : Path
            The resolved published build directory.

        Returns
        -------
        tuple[str, ...]
            The fixed `cargo public-api diff` argv for this selection.
        """
        return (
            *self.base_argv(),
            "--target-dir",
            str(target_dir),
            "diff",
            self.configuration.published_version,
        )


def _resolved_workspace(root: Path) -> Path:
    """Resolve *root* and name a filesystem failure as a cache-choice error."""
    try:
        try:
            return root.resolve(strict=True)
        except FileNotFoundError:
            return root.resolve()
    except (OSError, RuntimeError) as error:
        detail = f"could not resolve workspace root {root}: {error}"
        raise PublishedTargetDirectoryError(root, detail) from error
