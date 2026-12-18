#!/usr/bin/env python3
"""Build cargo-bdd CLI fixture warm-up recipes.

The CLI smoke tests spawn ``cargo-bdd`` with a filtered environment whose
target directory is the canonical workspace ``target`` and whose configuration
home roots are empty. The binary then runs ``cargo metadata`` and a nested
build of each fixture test target with a second filtered environment. These
recipes reproduce that environment chain and compile the two fixture test
targets with ``cargo test --no-run``.
"""

import dataclasses
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

    from warm_fixture_workspace import PackageFacts

from warm_fixture_environment import (
    ProfileRedirect,
    cli_child_environment,
    nested_cargo_environment,
)
from warm_fixture_recipe_model import CommandSpec, Recipe

#: Fixture integration-test targets built by the CLI smoke tests.
CLI_FIXTURE_TARGETS = ("diagnostics_fixture", "unsupported_dump_steps")


@dataclasses.dataclass(frozen=True, slots=True)
class CargoBddRecipeRequest:
    """Inputs for building the cargo-bdd fixture recipes."""

    root: Path
    facts: PackageFacts
    test_env: dict[str, str]
    scratch_root: Path
    timeout: float


def build_cargo_bdd_recipes(request: CargoBddRecipeRequest) -> tuple[Recipe, ...]:
    """Return one recipe for each cargo-bdd fixture test target.

    Parameters
    ----------
    request : CargoBddRecipeRequest
        Repository paths, package facts, modelled test environment, scratch
        root and command bound.

    Returns
    -------
    tuple[Recipe, ...]
        One recipe per fixture test target.
    """
    root = request.root.resolve()
    fixture_dir = root / "crates" / "cargo-bdd" / "tests" / "fixtures" / "minimal"
    scratch_root = request.scratch_root
    profiles = scratch_root / "profiles"
    profiles.mkdir(parents=True, exist_ok=True)
    cli_env = cli_child_environment(
        request.test_env,
        root,
        scratch_root / "cargo-bdd-empty-home",
    )
    build_env = nested_cargo_environment(
        cli_env,
        root / "target",
        fixture_dir,
        ProfileRedirect("child_scratch", profiles, 0),
    )
    recipes: list[Recipe] = []
    for target in CLI_FIXTURE_TARGETS:
        argv = (
            "cargo",
            "test",
            "--no-run",
            "--message-format=json",
            "--all-features",
            "--package",
            "rstest-bdd-cli-fixture",
            "--test",
            target,
        )
        recipe_name = f"cargo-bdd-{target.replace('_', '-')}"
        recipes.append(
            Recipe(
                name=recipe_name,
                commands=(
                    CommandSpec(
                        argv=argv,
                        cwd=fixture_dir,
                        env=dict(build_env),
                        timeout=request.timeout,
                    ),
                ),
            )
        )
    return tuple(recipes)
