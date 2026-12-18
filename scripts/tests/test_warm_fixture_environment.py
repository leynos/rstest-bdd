"""Environment-synthesis contract tests for the fixture warm-up driver."""

import typing as typ

import pytest
from warm_fixture_environment import (
    InstrumentedBase,
    ProfileRedirect,
    cli_child_environment,
    env_for_directory,
    instrumented_base,
    instrumented_test_environment,
    nested_cargo_environment,
    parse_show_env,
    plain_test_environment,
    resolve_target_directory,
    strip_outer_build_vars,
)
from warm_fixture_errors import WarmupError
from warm_fixture_trybuild import (
    trybuild_child_environment,
    trybuild_feature_args,
    trybuild_rustflags_toml,
)
from warm_fixture_workspace import PackageFacts

if typ.TYPE_CHECKING:
    from pathlib import Path


def _facts(tmp_path: Path) -> PackageFacts:
    """Build package facts with distinguishable values."""
    manifest = tmp_path / "Cargo.toml"
    return PackageFacts(
        name="demo-pkg",
        manifest_dir=tmp_path,
        manifest_path=manifest,
        version="1.2.3",
        authors=("A One", "B Two"),
        description="Demo",
        homepage="",
        license="ISC",
        license_file="",
        readme="README.md",
        repository="https://example.test/demo",
        rust_version="1.88",
        bin_names=("demo-bin",),
    )


def test_parse_show_env_reads_quoted_values_and_rejects_bad_lines() -> None:
    """Show-env parsing joins shell-quoted values and names malformed lines."""
    parsed = parse_show_env("A='one two'\nB=\"three\"\n\n")
    assert parsed == {"A": "one two", "B": "three"}, (
        "quoted show-env values should be parsed and joined"
    )
    with pytest.raises(WarmupError, match="invalid cargo llvm-cov show-env line"):
        parse_show_env("not a variable line")
    with pytest.raises(WarmupError, match="invalid quoted value"):
        parse_show_env("A='unterminated")


def test_instrumented_base_rebases_profile_and_strips_leaks(tmp_path: Path) -> None:
    """The show-env merge rebases the profile and removes leak variables."""
    target = tmp_path / "target"
    show = "\n".join([
        f"CARGO_LLVM_COV_TARGET_DIR={target}",
        f"CARGO_LLVM_COV_BUILD_DIR={target}",
        "CARGO_LLVM_COV_SHOW_ENV=1",
        f"LLVM_PROFILE_FILE='{tmp_path / 'ignored' / 'run-%8m.profraw'}'",
        "RUSTC_WRAPPER=/bin/cargo-llvm-cov",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER=1",
    ])
    base = instrumented_base(
        {
            "HOME": str(tmp_path / "home"),
            "CARGO_LLVM_COV_SHOW_ENV": "1",
            "CARGO_PROFILE_DEV_CODEGEN_BACKEND": "cranelift",
            "KEEP": "yes",
        },
        show,
    )
    assert base.llvm_target == target / "llvm-cov-target", (
        "the coverage target must append llvm-cov-target"
    )
    assert base.env["LLVM_PROFILE_FILE"] == str(
        target / "llvm-cov-target" / "run-%8m.profraw"
    ), "the profile path must be rebased under the coverage target"
    assert "CARGO_LLVM_COV_SHOW_ENV" not in base.env, "show-env must drop its leak flag"
    assert "CARGO_PROFILE_DEV_CODEGEN_BACKEND" not in base.env, (
        "codegen backend pins must be removed"
    )
    assert base.env["__CARGO_LLVM_COV_RUSTC_WRAPPER"] == "1", (
        "the coverage wrapper marker must survive"
    )
    assert base.env["CARGO_HOME"] == str(tmp_path / "home" / ".cargo"), (
        "a default Cargo home must be derived from HOME"
    )
    assert base.env["KEEP"] == "yes", "unrelated variables must survive"


def test_instrumented_base_rejects_mismatched_target_directories(
    tmp_path: Path,
) -> None:
    """A show-env target/build disagreement is rejected."""
    show = "\n".join([
        f"CARGO_LLVM_COV_TARGET_DIR={tmp_path / 'a'}",
        f"CARGO_LLVM_COV_BUILD_DIR={tmp_path / 'b'}",
    ])
    with pytest.raises(WarmupError, match="different target and build directories"):
        instrumented_base({}, show)


def test_plain_and_nextest_package_environments_differ(tmp_path: Path) -> None:
    """Plain Cargo exposes manifest path and README where nextest omits them."""
    facts = _facts(tmp_path)
    target = tmp_path / "target"
    plain = plain_test_environment({"HOME": str(tmp_path / "home")}, facts, target)
    assert plain["CARGO_MANIFEST_PATH"] == str(facts.manifest_path), (
        "plain Cargo exposes the manifest path to tests"
    )
    assert plain["CARGO_PKG_README"] == "README.md", (
        "plain Cargo exposes the package README"
    )
    assert plain["CARGO_PKG_RUST_VERSION"] == "1.88", (
        "plain Cargo keeps the raw rust-version"
    )
    assert plain["CARGO_PKG_AUTHORS"] == "A One:B Two", (
        "multiple authors must be colon-separated"
    )
    assert plain["CARGO_BIN_EXE_demo-bin"] == str(target / "debug" / "demo-bin"), (
        "binary paths must point at the plain target directory"
    )
    assert plain["CARGO_HOME"] == str(tmp_path / "home" / ".cargo"), (
        "plain Cargo tests inherit the home-derived CARGO_HOME"
    )
    base = InstrumentedBase(
        env={"HOME": str(tmp_path / "home")}, target_directory=target
    )
    nextest = instrumented_test_environment(base, facts)
    assert "CARGO_MANIFEST_PATH" not in nextest, "nextest omits the manifest path"
    assert "CARGO_PKG_README" not in nextest, "nextest omits the README"
    assert nextest["CARGO_PKG_RUST_VERSION"] == "1.88.0", (
        "nextest normalizes rust-version to three components"
    )
    assert nextest["CARGO_BIN_EXE_demo-bin"] == str(
        target / "llvm-cov-target" / "debug" / "demo-bin"
    ), "instrumented binaries live under llvm-cov-target"
    assert nextest["CARGO_HOME"] == str(tmp_path / "home" / ".cargo"), (
        "nextest launched through Cargo inherits the home-derived CARGO_HOME"
    )


def test_strip_outer_build_vars_matches_rust_prefix_rules() -> None:
    """Exact jobserver, package and coverage variables are stripped only."""
    env = {
        "CARGO_MAKEFLAGS": "jobserver",
        "CARGO_MAKEFLAGS_EXTRA": "keep",
        "CARGO_PKG_NAME": "pkg",
        "CARGO_LLVM_COV": "1",
        "CARGO_LLVM_COV_TARGET_DIR": "/x",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER": "1",
        "RUSTC_WRAPPER": "/bin/sccache",
    }
    stripped = strip_outer_build_vars(env)
    assert "CARGO_MAKEFLAGS" not in stripped, "the jobserver must be stripped"
    assert "CARGO_PKG_NAME" not in stripped, "package variables must be stripped"
    assert "CARGO_LLVM_COV" not in stripped, "coverage variables must be stripped"
    assert "CARGO_LLVM_COV_TARGET_DIR" not in stripped, (
        "prefixed coverage variables must be stripped"
    )
    assert stripped["CARGO_MAKEFLAGS_EXTRA"] == "keep", (
        "only an exact jobserver variable is stripped"
    )
    assert stripped["__CARGO_LLVM_COV_RUSTC_WRAPPER"] == "1", (
        "double-underscore wrapper vars must survive"
    )
    assert stripped["RUSTC_WRAPPER"] == "/bin/sccache", (
        "the compiler wrapper must survive"
    )


def test_resolve_target_directory_preserves_absolute_lexical_spelling(
    tmp_path: Path,
) -> None:
    """Absolute lexical target paths keep ``..`` for sccache key parity."""
    lexical = str(tmp_path / "crates" / "rstest-bdd" / ".." / ".." / "target")
    assert resolve_target_directory(lexical, tmp_path) == lexical, (
        "absolute lexical spelling must be preserved"
    )
    assert resolve_target_directory("relative/target", tmp_path) == str(
        tmp_path / "relative" / "target"
    ), "relative targets must be joined to the cwd"


def test_nested_cargo_environment_applies_target_and_profile_rules(
    tmp_path: Path,
) -> None:
    """Child-scratch redirects the profile; caller keeps the inherited one."""
    test_env = {
        "CARGO_PKG_NAME": "pkg",
        "CARGO_LLVM_COV": "1",
        "CARGO_TARGET_DIR": "relative-target",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER": "1",
        "LLVM_PROFILE_FILE": str(tmp_path / "caller.profraw"),
    }
    scratch = tmp_path / "profiles"
    child = nested_cargo_environment(
        test_env,
        tmp_path / "fallback",
        tmp_path,
        ProfileRedirect("child_scratch", scratch, 2),
    )
    assert child["CARGO_TARGET_DIR"] == str(tmp_path / "relative-target"), (
        "a relative target must resolve against the process cwd"
    )
    assert child["LLVM_PROFILE_FILE"] == str(scratch / "nested-2-%p.profraw"), (
        "child-scratch profiles must use the sequence-specific path"
    )
    assert "CARGO_PKG_NAME" not in child, "nested builds drop outer package vars"
    assert "CARGO_LLVM_COV" not in child, "nested builds drop coverage control vars"
    assert child["__CARGO_LLVM_COV_RUSTC_WRAPPER"] == "1", (
        "the wrapper marker survives nested filtering"
    )
    caller = env_for_directory(test_env, tmp_path / "isolated")
    assert caller["CARGO_TARGET_DIR"] == str(tmp_path / "isolated"), (
        "env_for_directory must replace an inherited target"
    )
    assert caller["LLVM_PROFILE_FILE"] == str(tmp_path / "caller.profraw"), (
        "caller profiles must be preserved"
    )
    fallback_env = nested_cargo_environment({}, tmp_path / "fallback", tmp_path)
    assert fallback_env["CARGO_TARGET_DIR"] == str(tmp_path / "fallback"), (
        "the fallback target applies when none is inherited"
    )
    assert "LLVM_PROFILE_FILE" not in fallback_env, (
        "an uninstrumented child must not gain a profile path"
    )


def test_cli_child_environment_filters_and_redirects_home(tmp_path: Path) -> None:
    """The cargo-bdd child drops its config prefix and redirects home roots."""
    root = tmp_path / "repo"
    root.mkdir()
    test_env = {
        "HOME": str(tmp_path / "home"),
        "CARGO_HOME": str(tmp_path / "cargo-home"),
        "CARGO_BDD_MODE": "test",
        "CARGO_PKG_NAME": "cargo-bdd",
        "__CARGO_LLVM_COV_RUSTC_WRAPPER": "1",
        "LLVM_PROFILE_FILE": str(tmp_path / "caller.profraw"),
    }
    env = cli_child_environment(test_env, root, tmp_path / "empty-home")
    assert "CARGO_BDD_MODE" not in env, "CARGO_BDD_ variables must be dropped"
    assert "CARGO_PKG_NAME" not in env, "the CLI child drops package vars"
    assert env["HOME"] == str(tmp_path / "empty-home" / "home"), (
        "HOME must point at the empty discovery root"
    )
    assert env["XDG_CONFIG_HOME"] == str(tmp_path / "empty-home" / "xdg-config-home"), (
        "XDG_CONFIG_HOME must point at the empty discovery root"
    )
    assert env["CARGO_HOME"] == str(tmp_path / "cargo-home"), (
        "an explicit Cargo home must be carried through"
    )
    assert env["RUSTUP_HOME"] == str(tmp_path / "home" / ".rustup"), (
        "RUSTUP_HOME must derive from the original HOME"
    )
    assert env["CARGO_NET_OFFLINE"] == "true", "the CLI child must be forced offline"
    assert env["CARGO_TARGET_DIR"] == str(root.resolve() / "target"), (
        "the CLI child fallback must be the canonical workspace target"
    )
    assert env["LLVM_PROFILE_FILE"] == str(tmp_path / "caller.profraw"), (
        "the CLI child keeps the caller profile"
    )
    assert env["__CARGO_LLVM_COV_RUSTC_WRAPPER"] == "1", (
        "the CLI child keeps the coverage wrapper marker"
    )
    assert (tmp_path / "empty-home" / "home").is_dir(), (
        "empty discovery roots must be created"
    )


def test_trybuild_environment_flags_and_feature_arguments(tmp_path: Path) -> None:
    """Trybuild child rules, rustflags and feature forwarding are exact."""
    env = trybuild_child_environment(
        {"RUSTFLAGS": "-C instrument-coverage", "KEEP": "1"}, tmp_path / "target"
    )
    assert "RUSTFLAGS" not in env, "trybuild removes RUSTFLAGS from children"
    assert env["CARGO_INCREMENTAL"] == "0", "trybuild disables incremental compilation"
    assert env["CARGO_TARGET_DIR"] == str(tmp_path / "target"), (
        "trybuild redirects the child target"
    )
    assert env["KEEP"] == "1", "unrelated variables survive trybuild filtering"
    rendered = trybuild_rustflags_toml({"RUSTFLAGS": "-C instrument-coverage"})
    assert rendered == (
        '["--cfg", "trybuild", "--verbose", "-A", "dead_code", '
        '"-C", "instrument-coverage"]'
    ), "coverage flags must match trybuild's dependency build"
    assert not trybuild_feature_args(None), "None forwards no feature flags"
    assert trybuild_feature_args(()) == (
        "--no-default-features",
        "--features",
        "",
    ), "an empty feature tuple must be forwarded explicitly"
    assert trybuild_feature_args(("a", "b")) == (
        "--no-default-features",
        "--features",
        "a,b",
    ), "features must be comma-joined"
