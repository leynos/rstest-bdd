"""Allowlist, command-shape and environment contract tests for warm-up recipes."""

from pathlib import Path

import pytest
from warm_fixture_recipe_model import Recipe, WarmupContext
from warm_fixture_recipes import build_recipes

REPO_ROOT = Path(__file__).resolve().parents[2]
TARGET = REPO_ROOT / "target"
SHARED_TARGET = REPO_ROOT / "crates" / "rstest-bdd" / ".." / ".." / "target"
SCRATCH = TARGET / "tests" / "warm-fixture-cache"
CI_FLAGS = "-D warnings -Zthreads=8 -Clink-arg=-fuse-ld=mold"

EXPECTED_NAMES = [
    "doctest-dependencies",
    "no-default-features-tests",
    "prelude-fixtures-no-default",
    "feature-rebuild-no-default",
    "feature-addition-no-default",
    "trybuild-rstest-bdd-build-no-default",
    "trybuild-rstest-bdd-check-no-default",
    "ui-clippy-no-default",
    "prelude-fixtures-instrumented",
    "feature-rebuild-instrumented",
    "feature-addition-instrumented",
    "cargo-bdd-diagnostics-fixture",
    "cargo-bdd-unsupported-dump-steps",
    "trybuild-rstest-bdd-build-instrumented",
    "trybuild-rstest-bdd-check-instrumented",
    "ui-clippy-instrumented",
    "trybuild-gpui-build-instrumented",
    "trybuild-gpui-check-instrumented",
    "trybuild-tokio-build-instrumented",
    "trybuild-tokio-check-instrumented",
    "tokio-generated-check-instrumented",
    "trybuild-server-build-instrumented",
    "trybuild-server-check-instrumented",
]


def _show_env(target: Path = TARGET) -> str:
    """Return captured-style show-env output for *target*."""
    return "\n".join([
        f"LLVM_PROFILE_FILE='{target}/cov-%p-%18m.profraw'",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER=1",
        "RUSTC_WRAPPER=/bin/cargo-llvm-cov",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER_PRE_EXISTING=/bin/sccache",
        "CARGO_LLVM_COV=1",
        "CARGO_LLVM_COV_SHOW_ENV=1",
        f"CARGO_LLVM_COV_TARGET_DIR={target}",
        f"CARGO_LLVM_COV_BUILD_DIR={target}",
    ])


def _build(
    ambient: dict[str, str] | None = None,
    *,
    root: Path = REPO_ROOT,
    triple: str | None = None,
) -> list[Recipe]:
    """Build the real allowlist with a configurable ambient environment."""
    env = {
        "HOME": "/home/runner",
        "PATH": "/usr/bin",
        "RUSTFLAGS": CI_FLAGS,
        **(ambient or {}),
    }
    return list(
        build_recipes(
            WarmupContext(
                root=root,
                ambient=env,
                show_env_text=_show_env(root / "target"),
                target_triple=triple,
            )
        )
    )


def _by_name(recipes: list[Recipe]) -> dict[str, Recipe]:
    """Index recipes by name."""
    return {recipe.name: recipe for recipe in recipes}


def _cargo_subcommand(argv: tuple[str, ...]) -> str:
    """Return the cargo subcommand after cargo's global options."""
    index = 1
    while index < len(argv):
        argument = argv[index]
        if argument == "--color":
            index += 2
            continue
        if not argument.startswith("-"):
            return argument
        index += 1
    return ""


def _assert_build_only(recipes: list[Recipe]) -> None:
    """Assert no recipe runs tests, doctests or a shell."""
    for recipe in recipes:
        for command in recipe.commands:
            argv = list(command.argv)
            assert argv[0] == "cargo", f"{recipe.name} must invoke cargo directly"
            for shell_token in ("sh", "bash", "-c"):
                assert shell_token not in argv, (
                    f"{recipe.name} must not construct a shell command"
                )
            assert "--doc" not in argv, f"{recipe.name} must not run doctests"
            assert "run" not in argv, f"{recipe.name} must not run binaries"
            assert all(isinstance(part, str) for part in command.argv), (
                f"{recipe.name} argv parts must all be strings"
            )
            if _cargo_subcommand(command.argv) == "test":
                assert "--no-run" in argv, (
                    f"{recipe.name} must pass --no-run whenever it invokes cargo test"
                )
            assert command.cwd.is_absolute(), f"{recipe.name} needs an absolute cwd"
            assert command.timeout > 0, f"{recipe.name} needs a positive timeout"


def test_allowlist_is_exact_and_ordered() -> None:
    """The driver executes only the 23 ordered allowlisted recipes."""
    recipes = _build()
    assert [recipe.name for recipe in recipes] == EXPECTED_NAMES, (
        "the recipe allowlist and order must stay explicit and stable"
    )
    assert len(set(EXPECTED_NAMES)) == len(EXPECTED_NAMES), "names must be unique"
    _assert_build_only(recipes)


def test_ambient_graph_recipes_cover_doctest_and_no_default_shapes() -> None:
    """The first recipes build workspace libraries without running tests."""
    indexed = _by_name(_build())
    doctest = indexed["doctest-dependencies"]
    expected_doctest = [
        (
            "cargo",
            "test",
            "--offline",
            "--no-run",
            "--workspace",
            "--all-features",
            "--lib",
        ),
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
    ]
    assert [command.argv for command in doctest.commands] == expected_doctest, (
        "doctest dependency warming uses the two deliberate build-only commands"
    )
    no_default = indexed["no-default-features-tests"].commands[0].argv
    expected_no_default = (
        "cargo",
        "test",
        "--offline",
        "--no-run",
        "-p",
        "rstest-bdd",
        "--all-targets",
        "--no-default-features",
    )
    assert no_default == expected_no_default, (
        "the no-default graph builds every rstest-bdd target without running it"
    )


@pytest.mark.parametrize("lane", ["no-default", "instrumented"])
def test_nested_fixture_recipes_match_lane_layout(lane: str) -> None:
    """Prelude, rebuild and addition recipes use the lane's target and profile."""
    indexed = _by_name(_build())
    prelude = indexed[f"prelude-fixtures-{lane}"]
    assert [command.cwd.name for command in prelude.commands] == [
        "prelude_only",
        "macros_direct",
        "renamed_rstest",
    ], "all three runnable prelude fixtures are warmed"
    for command in prelude.commands:
        assert command.argv == (
            "cargo",
            "test",
            "--locked",
            "--offline",
            "--no-run",
        ), "prelude fixtures run the locked build-only test command"
        assert command.env["CARGO_TARGET_DIR"] == str(SHARED_TARGET), (
            "nested fixture builds use the lexical shared target"
        )
    if lane == "instrumented":
        profile = prelude.commands[0].env["LLVM_PROFILE_FILE"]
        assert profile == str(SCRATCH / "profiles" / "nested-0-%p.profraw"), (
            "instrumented nested builds redirect coverage into child scratch"
        )
        assert prelude.commands[0].env["RUSTC_WRAPPER"] == "/bin/cargo-llvm-cov", (
            "instrumented builds keep the coverage wrapper"
        )
        assert "__CARGO_LLVM_COV_RUSTC_WRAPPER" in prelude.commands[0].env, (
            "instrumented builds keep the wrapper marker"
        )
    else:
        assert "LLVM_PROFILE_FILE" not in prelude.commands[0].env, (
            "the no-default lane is not instrumented"
        )
        assert "CARGO_LLVM_COV" not in prelude.commands[0].env, (
            "the no-default lane has no coverage control variable"
        )
    rebuild = indexed[f"feature-rebuild-{lane}"]
    assert rebuild.prepare is not None, "rebuild staging must be prepared"
    assert rebuild.cleanup is None, "rebuild staging has no cleanup hook"
    rebuild_cmd = rebuild.commands[0]
    assert rebuild_cmd.cwd == (
        SHARED_TARGET / "tests" / "rebuild-invalidation" / "fixture"
    ), "rebuild warming must run in the staged scratch fixture"
    assert "--no-run" in rebuild_cmd.argv, "rebuild warming must not run tests"
    assert "test" in rebuild_cmd.argv, "rebuild warming must compile test targets"
    assert rebuild_cmd.env["CARGO_NET_OFFLINE"] == "true", (
        "rebuild warming must stay offline"
    )
    addition = indexed[f"feature-addition-{lane}"]
    assert addition.prepare is not None, "addition staging must be prepared"
    subcommands = [
        cmd.argv[3] if cmd.argv[1] == "--color" else cmd.argv[1]
        for cmd in addition.commands
    ]
    assert subcommands == ["metadata", "test"], (
        "feature addition runs metadata preflight before the build-only compile"
    )
    assert addition.commands[1].cwd == (
        SHARED_TARGET / "tests" / "feature-addition" / "fixture"
    ), "addition warming must run in the staged scratch fixture"


def test_cargo_bdd_recipes_reproduce_environment_chain() -> None:
    """CLI fixture warming uses empty homes and the canonical workspace target."""
    indexed = _by_name(_build())
    for name, target in (
        ("cargo-bdd-diagnostics-fixture", "diagnostics_fixture"),
        ("cargo-bdd-unsupported-dump-steps", "unsupported_dump_steps"),
    ):
        command = indexed[name].commands[0]
        assert command.cwd == (
            REPO_ROOT / "crates" / "cargo-bdd" / "tests" / "fixtures" / "minimal"
        ), "the CLI fixture warming must run in the minimal fixture"
        expected_argv = (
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
        assert command.argv == expected_argv, (
            "the fixture test target is built without running it"
        )
        env = command.env
        assert env["CARGO_TARGET_DIR"] == str(REPO_ROOT / "target"), (
            "the CLI child targets the canonical workspace target"
        )
        empty = SCRATCH / "cargo-bdd-empty-home"
        assert env["HOME"] == str(empty / "home"), (
            "the CLI child HOME must be the empty discovery root"
        )
        assert env["XDG_CONFIG_HOME"] == str(empty / "xdg-config-home"), (
            "the CLI child XDG_CONFIG_HOME must be empty"
        )
        assert env["XDG_CONFIG_DIRS"] == str(empty / "xdg-config-dirs"), (
            "the CLI child XDG_CONFIG_DIRS must be empty"
        )
        assert env["CARGO_NET_OFFLINE"] == "true", (
            "the CLI child must be forced offline"
        )
        assert not any(key.startswith("CARGO_BDD_") for key in env), (
            "the CLI child must drop CARGO_BDD_ variables"
        )
        assert env["LLVM_PROFILE_FILE"] == str(
            SCRATCH / "profiles" / "nested-0-%p.profraw"
        ), "the nested CLI child must use scratch coverage profiling"
        assert env["RUSTC_WRAPPER"] == "/bin/cargo-llvm-cov", (
            "the CLI child must keep the coverage wrapper"
        )
