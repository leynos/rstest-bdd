"""Trybuild, UI-clippy and Tokio generated-check warm-up recipe contracts."""

import typing as typ

import pytest
from test_warm_fixture_recipes import (
    CI_FLAGS,
    REPO_ROOT,
    SCRATCH,
    TARGET,
    _build,
    _by_name,
)
from warm_fixture_recipes_trybuild import TRYBUILD_PACKAGES

if typ.TYPE_CHECKING:
    from pathlib import Path


@pytest.mark.parametrize(
    ("family", "lane", "target_root", "features"),
    [
        ("rstest-bdd", "no-default", REPO_ROOT / "target", "test-support"),
        (
            "rstest-bdd",
            "instrumented",
            TARGET / "llvm-cov-target",
            "default,diagnostics,mutable_world_macro,test-support",
        ),
        ("gpui", "instrumented", REPO_ROOT / "target", "native-gpui-tests"),
        ("tokio", "instrumented", REPO_ROOT / "target", ""),
        ("server", "instrumented", REPO_ROOT / "target", "default,test-support"),
    ],
)
def test_trybuild_recipes_match_family_target_feature_and_flags(
    family: str,
    lane: str,
    target_root: Path,
    features: str,
) -> None:
    """Trybuild recipe commands target the right generated project and features."""
    indexed = _by_name(_build())
    crate_name = TRYBUILD_PACKAGES[family][1]
    child_target = target_root / "tests" / "trybuild"
    expected_flags = '["--cfg", "trybuild", "--verbose", "-A", "dead_code"]'
    for mode in ("build", "check"):
        command = indexed[f"trybuild-{family}-{mode}-{lane}"].commands[0]
        assert command.cwd == child_target / crate_name, (
            f"{family} {mode} must run in the generated crate directory"
        )
        expected_argv = (
            "cargo",
            "--offline",
            f"--config=build.rustflags={expected_flags}",
            f"--config=target.x86_64-unknown-linux-gnu.rustflags={expected_flags}",
            mode,
            "--target",
            "x86_64-unknown-linux-gnu",
            "--bin",
            f"{crate_name}-tests",
            "--no-default-features",
            "--features",
            features,
        )
        assert command.argv == expected_argv, (
            f"{family} {mode} command must match trybuild's cargo invocation"
        )
        env = command.env
        assert env["CARGO_TARGET_DIR"] == str(child_target), (
            f"{family} {mode} must use the shared trybuild target"
        )
        assert "RUSTFLAGS" not in env, (
            f"{family} {mode} must remove RUSTFLAGS from the child"
        )
        assert env["CARGO_INCREMENTAL"] == "0", (
            f"{family} {mode} must disable incremental compilation"
        )
        if lane == "instrumented":
            assert env["RUSTC_WRAPPER"] == "/bin/cargo-llvm-cov", (
                f"{family} {mode} must keep the coverage wrapper"
            )
        else:
            assert "LLVM_PROFILE_FILE" not in env, (
                f"{family} {mode} no-default build is not instrumented"
            )


def test_trybuild_flags_forward_coverage_when_rustflags_request_it() -> None:
    """Coverage flags are added only when the inherited RUSTFLAGS asks for them."""
    indexed = _by_name(_build({"RUSTFLAGS": f"{CI_FLAGS} -C instrument-coverage"}))
    command = indexed["trybuild-rstest-bdd-build-instrumented"].commands[0]
    assert '"-C", "instrument-coverage"]' in command.argv[2], (
        "instrument coverage must be forwarded to trybuild's cargo config"
    )
    plain = _by_name(_build())["trybuild-rstest-bdd-build-instrumented"].commands[0]
    assert '"-C", "instrument-coverage"' not in plain.argv[2], (
        "coverage must not be added when RUSTFLAGS lacks the exact flag"
    )


def test_ui_clippy_and_tokio_check_recipes_use_dedicated_targets() -> None:
    """UI clippy and Tokio positive checks use their isolated target layouts."""
    indexed = _by_name(_build())
    for lane in ("no-default", "instrumented"):
        clippy = indexed[f"ui-clippy-{lane}"].commands[0]
        assert clippy.cwd == REPO_ROOT / "crates" / "rstest-bdd", (
            "UI clippy must run from the rstest-bdd package"
        )
        expected_argv = (
            "cargo",
            "clippy",
            "--locked",
            "--offline",
            "--manifest-path",
            str(
                REPO_ROOT
                / "crates"
                / "rstest-bdd"
                / "tests"
                / "ui_lints"
                / "Cargo.toml"
            ),
            "--bin",
            "step_return_dispatch_lint_clean",
        )
        assert clippy.argv == expected_argv, (
            "UI clippy warms the real lint crate without running it"
        )
        expected_target = (
            REPO_ROOT / "crates" / "rstest-bdd" / "target" / "tests" / "ui_lints_clippy"
        )
        assert clippy.env["CARGO_TARGET_DIR"] == str(expected_target), (
            "UI clippy must use its fixed isolated target"
        )
        assert clippy.env["CARGO_NET_OFFLINE"] == "true", (
            "UI clippy warming must stay offline"
        )
    tokio = indexed["tokio-generated-check-instrumented"]
    assert tokio.prepare is not None, "Tokio warming must stage its generated source"
    assert tokio.cleanup is not None, "Tokio warming must clean up its staged source"
    metadata, command = tokio.commands
    generated_crate = TARGET / "tests" / "trybuild" / "rstest-bdd-harness-tokio"
    assert metadata.argv == (
        "cargo",
        "metadata",
        "--offline",
        "--format-version",
        "1",
    ), "Tokio warming must refresh the staged lockfile before the locked check"
    assert metadata.cwd == generated_crate, (
        "the lockfile refresh must run in the generated Tokio crate"
    )
    assert command.argv == (
        "cargo",
        "check",
        "--offline",
        "--locked",
        "--test",
        "generated_harness_blocks",
    ), "Tokio test-mode warming only type-checks the positive generated source"
    assert command.cwd == generated_crate, (
        "Tokio warming must run in the generated Tokio crate"
    )
    for item in (metadata, command):
        assert item.env["CARGO_TARGET_DIR"] == str(
            TARGET / "tests" / "generated-check"
        ), "Tokio warming must use the generated-check target"
        assert item.env["CARGO_NET_OFFLINE"] == "true", (
            "Tokio warming must stay offline"
        )
        assert item.env["LLVM_PROFILE_FILE"] == str(
            SCRATCH / "profiles" / "nested-0-%p.profraw"
        ), "Tokio warming must redirect coverage profiles into scratch"


def test_target_triple_override_reaches_trybuild_commands() -> None:
    """An explicit target triple is used for both config keys and --target."""
    indexed = _by_name(_build(triple="aarch64-unknown-linux-gnu"))
    argv = indexed["trybuild-server-build-instrumented"].commands[0].argv
    assert any(
        part.startswith("--config=target.aarch64-unknown-linux-gnu.rustflags=")
        for part in argv
    ), "the target-specific rustflags config must name the selected triple"
    target_index = argv.index("--target")
    assert argv[target_index + 1] == "aarch64-unknown-linux-gnu", (
        "the --target argument must name the selected triple"
    )
