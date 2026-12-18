#!/usr/bin/env python3
"""Build the explicit allowlist of fixture-cache warm-up recipes.

The allowlist covers the doctest dependency graph, the no-default-features test
graph, and the nested fixture preparation families in both their uninstrumented
no-default shape and their instrumented coverage shape. Every path, command and
environment is derived from the checked-in workspace and the modelled test
process; nothing is discovered dynamically.
"""

import dataclasses
import typing as typ
from pathlib import Path

from warm_fixture_environment import (
    InstrumentedBase,
    ProfileRedirect,
    env_for_directory,
    instrumented_base,
    instrumented_test_environment,
    nested_cargo_environment,
    plain_test_environment,
)
from warm_fixture_recipe_model import CommandSpec, Recipe, WarmupContext
from warm_fixture_recipes_cli import CargoBddRecipeRequest, build_cargo_bdd_recipes
from warm_fixture_recipes_setup import (
    RecipeSetup,
    build_setup,
    instrumented_trybuild_recipes,
    load_facts,
    no_default_trybuild_recipes,
)
from warm_fixture_recipes_trybuild import build_tokio_test_mode_recipe
from warm_fixture_staging import stage_addition_fixture, stage_rebuild_fixture

if typ.TYPE_CHECKING:
    from warm_fixture_workspace import PackageFacts

_PRELUDE_FIXTURES = ("prelude_only", "macros_direct", "renamed_rstest")
_UI_CLIPPY_BIN = "step_return_dispatch_lint_clean"
_UI_CLIPPY_RELATIVE = Path("tests/ui_lints/Cargo.toml")


@dataclasses.dataclass(frozen=True, slots=True)
class NestedRecipeRequest:
    """Inputs for one lane's nested fixture recipes."""

    root: Path
    test_env: dict[str, str]
    shared_target: Path
    profile_directory: Path
    lane: str
    timeout: float


def _spec(
    argv: tuple[str, ...], cwd: Path, env: dict[str, str], timeout: float
) -> CommandSpec:
    """Construct a command with a copied environment."""
    return CommandSpec(argv=argv, cwd=cwd, env=dict(env), timeout=timeout)


def _ambient_recipes(
    root: Path, ambient: dict[str, str], timeout: float
) -> tuple[Recipe, ...]:
    """Return the ambient doctest and no-default-features recipes."""
    env = dict(ambient)
    doctest_commands = (
        _spec(
            (
                "cargo",
                "test",
                "--offline",
                "--no-run",
                "--workspace",
                "--all-features",
                "--lib",
            ),
            root,
            env,
            timeout,
        ),
        _spec(
            (
                "cargo",
                "build",
                "--offline",
                "--profile",
                "test",
                "-p",
                "gpui-counter",
                "-p",
                "japanese-ledger",
                "-p",
                "todo-cli",
                "-p",
                "tokio-reminders",
                "--lib",
            ),
            root,
            env,
            timeout,
        ),
    )
    no_default = _spec(
        (
            "cargo",
            "test",
            "--offline",
            "--no-run",
            "-p",
            "rstest-bdd",
            "--all-targets",
            "--no-default-features",
        ),
        root,
        env,
        timeout,
    )
    return (
        Recipe(name="doctest-dependencies", commands=doctest_commands),
        Recipe(name="no-default-features-tests", commands=(no_default,)),
    )


def _fixture_environment(request: NestedRecipeRequest, sequence: int) -> dict[str, str]:
    """Build the nested-Cargo environment for a scratch fixture family."""
    package_dir = request.root / "crates" / "rstest-bdd"
    return nested_cargo_environment(
        request.test_env,
        request.shared_target,
        package_dir,
        ProfileRedirect("child_scratch", request.profile_directory, sequence),
    )


def _prelude_recipe(request: NestedRecipeRequest) -> Recipe:
    """Build the recipe compiling the three runnable prelude fixtures."""
    env = _fixture_environment(request, 0)
    fixtures_root = request.root / "crates" / "rstest-bdd" / "tests" / "fixtures"
    argv = ("cargo", "test", "--locked", "--offline", "--no-run")
    commands = tuple(
        _spec(argv, fixtures_root / fixture, env, request.timeout)
        for fixture in _PRELUDE_FIXTURES
    )
    return Recipe(name=f"prelude-fixtures-{request.lane}", commands=commands)


def _prepare_rebuild(request: NestedRecipeRequest) -> None:
    """Stage the rebuild-invalidation scratch fixture in place."""
    stage_rebuild_fixture(request.root, request.shared_target)


def _prepare_addition(request: NestedRecipeRequest) -> None:
    """Stage the feature-addition scratch fixture in place."""
    stage_addition_fixture(request.root, request.shared_target)


def _rebuild_recipe(request: NestedRecipeRequest) -> Recipe:
    """Build the recipe staging and compiling the rebuild fixture."""
    env = _fixture_environment(request, 1)
    env["CARGO_NET_OFFLINE"] = "true"
    scratch = request.shared_target / "tests" / "rebuild-invalidation" / "fixture"
    argv = (
        "cargo",
        "--color",
        "never",
        "test",
        "--no-run",
        "--locked",
        "--offline",
        "--color=never",
    )
    command = _spec(argv, scratch, env, request.timeout)
    return Recipe(
        name=f"feature-rebuild-{request.lane}",
        commands=(command,),
        prepare=lambda: _prepare_rebuild(request),
    )


def _addition_recipe(request: NestedRecipeRequest) -> Recipe:
    """Build the recipe staging and compiling the feature-addition fixture."""
    env = _fixture_environment(request, 2)
    env["CARGO_NET_OFFLINE"] = "true"
    scratch = request.shared_target / "tests" / "feature-addition" / "fixture"
    metadata = _spec(
        (
            "cargo",
            "--color",
            "never",
            "metadata",
            "--locked",
            "--offline",
            "--format-version",
            "1",
        ),
        scratch,
        env,
        request.timeout,
    )
    compile_command = _spec(
        (
            "cargo",
            "--color",
            "never",
            "test",
            "--no-run",
            "--locked",
            "--offline",
            "--color=never",
        ),
        scratch,
        env,
        request.timeout,
    )
    return Recipe(
        name=f"feature-addition-{request.lane}",
        commands=(metadata, compile_command),
        prepare=lambda: _prepare_addition(request),
    )


def _ui_clippy_recipe(request: NestedRecipeRequest) -> Recipe:
    """Build the UI-lint Clippy preparation recipe."""
    package_dir = request.root / "crates" / "rstest-bdd"
    target_dir = package_dir / "target" / "tests" / "ui_lints_clippy"
    env = env_for_directory(request.test_env, target_dir)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["CARGO_NET_OFFLINE"] = "true"
    argv = (
        "cargo",
        "clippy",
        "--locked",
        "--offline",
        "--manifest-path",
        str(package_dir / _UI_CLIPPY_RELATIVE),
        "--bin",
        _UI_CLIPPY_BIN,
    )
    command = _spec(argv, package_dir, env, request.timeout)
    return Recipe(name=f"ui-clippy-{request.lane}", commands=(command,))


def _nested_recipes(request: NestedRecipeRequest) -> tuple[Recipe, ...]:
    """Return the prelude, rebuild and addition recipes for one lane."""
    return (
        _prelude_recipe(request),
        _rebuild_recipe(request),
        _addition_recipe(request),
    )


def _tokio_test_mode_recipe(
    setup: RecipeSetup, base: InstrumentedBase, facts: dict[str, PackageFacts]
) -> Recipe:
    """Build the Tokio positive test-mode check recipe."""
    env = instrumented_test_environment(base, facts["tokio"])
    return build_tokio_test_mode_recipe(
        root=setup.root,
        tokio_test_env=env,
        timeout=setup.timeout,
        profile_directory=setup.profiles,
    )


def build_recipes(context: WarmupContext) -> tuple[Recipe, ...]:
    """Build the ordered allowlist of warm-up recipes.

    Parameters
    ----------
    context : WarmupContext
        Repository root, ambient environment, show-env output and bounds.

    Returns
    -------
    tuple[Recipe, ...]
        The serial allowlist.
    """
    setup = build_setup(context)
    facts = load_facts(setup.root)
    base = instrumented_base(setup.ambient, setup.show_env_text)
    plain = plain_test_environment(
        setup.ambient, facts["rstest-bdd"], setup.root / "target"
    )
    inst = instrumented_test_environment(base, facts["rstest-bdd"])
    no_default_lane = NestedRecipeRequest(
        root=setup.root,
        test_env=plain,
        shared_target=setup.shared_target,
        profile_directory=setup.profiles,
        lane="no-default",
        timeout=setup.timeout,
    )
    instrumented_lane = NestedRecipeRequest(
        root=setup.root,
        test_env=inst,
        shared_target=setup.shared_target,
        profile_directory=setup.profiles,
        lane="instrumented",
        timeout=setup.timeout,
    )
    return (
        *_ambient_recipes(setup.root, setup.ambient, setup.timeout),
        *_nested_recipes(no_default_lane),
        *no_default_trybuild_recipes(setup, plain),
        _ui_clippy_recipe(no_default_lane),
        *_nested_recipes(instrumented_lane),
        *build_cargo_bdd_recipes(
            CargoBddRecipeRequest(
                root=setup.root,
                facts=facts["cargo-bdd"],
                test_env=instrumented_test_environment(base, facts["cargo-bdd"]),
                scratch_root=setup.scratch_root,
                timeout=setup.timeout,
            )
        ),
        *instrumented_trybuild_recipes(setup, base, facts, "rstest-bdd"),
        _ui_clippy_recipe(instrumented_lane),
        *instrumented_trybuild_recipes(setup, base, facts, "gpui"),
        *instrumented_trybuild_recipes(setup, base, facts, "tokio"),
        _tokio_test_mode_recipe(setup, base, facts),
        *instrumented_trybuild_recipes(setup, base, facts, "server"),
    )
