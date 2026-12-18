#!/usr/bin/env python3
"""Shared setup and trybuild recipe helpers for the warm-up allowlist.

The recipe builder needs one resolved repository layout, package facts and
feature selections for each lane. Keeping those values in a setup object keeps
the allowlist builder small and makes the feature forwarded to every trybuild
project explicit in one table.
"""

import dataclasses
import typing as typ

from warm_fixture_environment import instrumented_test_environment
from warm_fixture_recipes_trybuild import TrybuildRecipeRequest, build_trybuild_recipes
from warm_fixture_trybuild import host_target_triple
from warm_fixture_workspace import load_package_facts

if typ.TYPE_CHECKING:
    from pathlib import Path

    from warm_fixture_environment import InstrumentedBase
    from warm_fixture_recipe_model import Recipe, WarmupContext
    from warm_fixture_workspace import PackageFacts

_PACKAGE_PATHS = {
    "rstest-bdd": "crates/rstest-bdd",
    "gpui": "crates/rstest-bdd-harness-gpui",
    "tokio": "crates/rstest-bdd-harness-tokio",
    "server": "crates/rstest-bdd-server",
    "cargo-bdd": "crates/cargo-bdd",
}
_INSTRUMENTED_FEATURES = {
    "rstest-bdd": ("default", "diagnostics", "mutable_world_macro", "test-support"),
    "gpui": ("native-gpui-tests",),
    "tokio": (),
    "server": ("default", "test-support"),
}


@dataclasses.dataclass(frozen=True, slots=True)
class RecipeSetup:
    """Resolved repository paths, environment and bounds for one run."""

    root: Path
    timeout: float
    triple: str
    shared_target: Path
    scratch_root: Path
    profiles: Path
    ambient: dict[str, str]
    show_env_text: str


def build_setup(context: WarmupContext) -> RecipeSetup:
    """Resolve the layout and scratch directories for *context*."""
    root = context.root.resolve()
    scratch_root = root / "target" / "tests" / "warm-fixture-cache"
    profiles = scratch_root / "profiles"
    profiles.mkdir(parents=True, exist_ok=True)
    return RecipeSetup(
        root=root,
        timeout=context.command_timeout,
        triple=context.target_triple or host_target_triple(),
        shared_target=root / "crates" / "rstest-bdd" / ".." / ".." / "target",
        scratch_root=scratch_root,
        profiles=profiles,
        ambient=dict(context.ambient),
        show_env_text=context.show_env_text,
    )


def load_facts(root: Path) -> dict[str, PackageFacts]:
    """Load package metadata for every package the recipes model."""
    workspace = root / "Cargo.toml"
    return {
        name: load_package_facts(root / relative / "Cargo.toml", workspace)
        for name, relative in _PACKAGE_PATHS.items()
    }


def scoped(test_env: dict[str, str]) -> dict[str, str]:
    """Remove RUST_BACKTRACE as the trybuild scoped child does."""
    env = dict(test_env)
    env.pop("RUST_BACKTRACE", None)
    return env


def no_default_trybuild_recipes(
    setup: RecipeSetup, plain_rstest: dict[str, str]
) -> tuple[Recipe, ...]:
    """Build the no-default trybuild rstest-bdd build and check recipes."""
    request = TrybuildRecipeRequest(
        root=setup.root,
        family="rstest-bdd",
        target_root=setup.root / "target",
        features=("test-support",),
        test_env=scoped(plain_rstest),
        target_triple=setup.triple,
        lane_suffix="no-default",
        timeout=setup.timeout,
    )
    return build_trybuild_recipes(request)


def instrumented_trybuild_recipes(
    setup: RecipeSetup,
    base: InstrumentedBase,
    facts: dict[str, PackageFacts],
    family: str,
) -> tuple[Recipe, ...]:
    """Build one instrumented trybuild family's build and check recipes."""
    target_root = base.llvm_target if family == "rstest-bdd" else setup.root / "target"
    env = instrumented_test_environment(base, facts[family])
    if family == "rstest-bdd":
        env = scoped(env)
    request = TrybuildRecipeRequest(
        root=setup.root,
        family=family,
        target_root=target_root,
        features=_INSTRUMENTED_FEATURES[family],
        test_env=env,
        target_triple=setup.triple,
        lane_suffix="instrumented",
        timeout=setup.timeout,
    )
    return build_trybuild_recipes(request)
