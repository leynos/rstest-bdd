#!/usr/bin/env python3
"""Build trybuild and Tokio test-mode warm-up recipes.

Each trybuild family gets one build-mode recipe and one check-mode recipe over
a generated dependency project staged from the real source manifest. The
trybuild commands mirror ``build_dependencies``: no ``--message-format=json``,
whose rustc error-format arguments would change sccache's key, and no per-test
diagnostic width. The Tokio test-mode recipe writes the documented positive
generated source, refreshes the staged lockfile with ``cargo metadata``, runs a
single locked check and removes the source again; it never writes the negative
source or compares diagnostics.
"""

import dataclasses
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

from warm_fixture_environment import ProfileRedirect, env_for_directory
from warm_fixture_manifest import TrybuildInput
from warm_fixture_manifest_validation import source_has_lib_target
from warm_fixture_recipe_model import CommandSpec, Recipe
from warm_fixture_staging import (
    TrybuildPaths,
    remove_file,
    stage_tokio_positive_source,
    stage_trybuild_project,
)
from warm_fixture_trybuild import (
    trybuild_child_environment,
    trybuild_feature_args,
    trybuild_rustflags_toml,
)

#: Project layout defaults for each trybuild source package.
TRYBUILD_PACKAGES: dict[str, tuple[str, str, str]] = {
    "rstest-bdd": ("crates/rstest-bdd", "rstest-bdd", "rstest-bdd"),
    "gpui": (
        "crates/rstest-bdd-harness-gpui",
        "rstest-bdd-harness-gpui",
        "gpui",
    ),
    "tokio": (
        "crates/rstest-bdd-harness-tokio",
        "rstest-bdd-harness-tokio",
        "tokio",
    ),
    "server": ("crates/rstest-bdd-server", "rstest-bdd-server", "server"),
}


def trybuild_inputs(root: Path, family: str) -> TrybuildInput:
    """Build the source-manifest input for one trybuild family."""
    relative, crate_name, _ = TRYBUILD_PACKAGES[family]
    source_dir = root / relative
    manifest = source_dir / "Cargo.toml"
    return TrybuildInput(
        workspace_manifest=root / "Cargo.toml",
        source_manifest=manifest,
        source_dir=source_dir,
        project_name=f"{crate_name}-tests",
        has_lib=source_has_lib_target(source_dir, manifest),
    )


@dataclasses.dataclass(frozen=True, slots=True)
class TrybuildRecipeRequest:
    """Inputs for building one trybuild family's build and check recipes."""

    root: Path
    family: str
    target_root: Path
    features: tuple[str, ...]
    test_env: dict[str, str]
    target_triple: str
    lane_suffix: str
    timeout: float


def build_trybuild_recipes(request: TrybuildRecipeRequest) -> tuple[Recipe, ...]:
    """Return the build and check recipes for one trybuild family.

    Parameters
    ----------
    request : TrybuildRecipeRequest
        Repository paths, family identity, feature selection, environment and
        lane naming for the two recipes.

    Returns
    -------
    tuple[Recipe, ...]
        The build-mode and check-mode recipes.
    """
    paths = TrybuildPaths(
        target_root=request.target_root,
        crate_name=TRYBUILD_PACKAGES[request.family][1],
    )
    inputs = trybuild_inputs(request.root, request.family)
    child_env = trybuild_child_environment(request.test_env, paths.child_target)
    flags = trybuild_rustflags_toml(request.test_env)
    feature_args = trybuild_feature_args(request.features)

    def stage() -> None:
        """Stage the generated trybuild project before compilation."""
        stage_trybuild_project(inputs, paths, TRYBUILD_PACKAGES[request.family][2])

    return tuple(
        Recipe(
            name=f"trybuild-{request.family}-{mode}-{request.lane_suffix}",
            commands=(
                CommandSpec(
                    argv=(
                        "cargo",
                        "--offline",
                        f"--config=build.rustflags={flags}",
                        f"--config=target.{request.target_triple}.rustflags={flags}",
                        mode,
                        "--target",
                        request.target_triple,
                        "--bin",
                        inputs.project_name,
                        *feature_args,
                    ),
                    cwd=paths.crate_dir,
                    env=dict(child_env),
                    timeout=request.timeout,
                ),
            ),
            prepare=stage,
        )
        for mode in ("build", "check")
    )


def build_tokio_test_mode_recipe(
    *,
    root: Path,
    tokio_test_env: dict[str, str],
    timeout: float,
    profile_directory: Path,
) -> Recipe:
    """Return the Tokio positive test-mode check recipe.

    Parameters
    ----------
    root : Path
        Repository root.
    tokio_test_env : dict[str, str]
        Modelled Tokio integration-test process environment.
    timeout : float
        Per-command wall-clock bound.
    profile_directory : Path
        Disposable scratch directory used for coverage profile redirection.

    Returns
    -------
    Recipe
        The positive test-mode check recipe with cleanup of the written source.
    """
    target_root = root / "target"
    paths = TrybuildPaths(
        target_root=target_root, crate_name="rstest-bdd-harness-tokio"
    )
    check_target = target_root / "tests" / "generated-check"
    env = env_for_directory(
        tokio_test_env,
        check_target,
        ProfileRedirect("child_scratch", profile_directory, 0),
    )
    env["CARGO_TARGET_DIR"] = str(check_target)
    env["CARGO_NET_OFFLINE"] = "true"
    inputs = trybuild_inputs(root, "tokio")
    source_holder: list[Path] = []

    def stage() -> None:
        """Stage the Tokio project and its positive generated source."""
        stage_trybuild_project(inputs, paths, "tokio")
        source_holder[:] = [stage_tokio_positive_source(root, paths.crate_dir)]

    def cleanup() -> None:
        """Remove the transient positive generated source."""
        for source in source_holder:
            remove_file(source)
        source_holder.clear()

    metadata = CommandSpec(
        argv=("cargo", "metadata", "--offline", "--format-version", "1"),
        cwd=paths.crate_dir,
        env=dict(env),
        timeout=timeout,
    )
    command = CommandSpec(
        argv=(
            "cargo",
            "check",
            "--offline",
            "--locked",
            "--test",
            "generated_harness_blocks",
        ),
        cwd=paths.crate_dir,
        env=env,
        timeout=timeout,
    )
    return Recipe(
        name="tokio-generated-check-instrumented",
        commands=(metadata, command),
        prepare=stage,
        cleanup=cleanup,
    )
