#!/usr/bin/env python3
"""Synthesize the cache-relevant environments of Cargo child processes.

Sccache hashes the compiler command line and the ``CARGO_*`` environment of the
rustc process. The warm-up driver never runs tests, so it must reproduce the
environment a test process would hand to each nested Cargo invocation. This
module implements the repository's ``nested_cargo`` filtering rules, the
coverage environment printed by ``cargo llvm-cov show-env``, the package
variables exposed to test processes, the cargo-bdd CLI environment chain and
trybuild's child environment.
"""

import dataclasses
import os
import shlex
import shutil
import typing as typ
from pathlib import Path

from warm_fixture_errors import fail

if typ.TYPE_CHECKING:
    from warm_fixture_workspace import PackageFacts

SHOW_ENV_LEAKS = frozenset({
    "CARGO_LLVM_COV_SHOW_ENV",
    "CARGO_LLVM_COV_TARGET_DIR",
    "CARGO_LLVM_COV_BUILD_DIR",
})
COVERAGE_ENV_UNSETS = (
    "CARGO_PROFILE_DEV_CODEGEN_BACKEND",
    "CARGO_PROFILE_TEST_CODEGEN_BACKEND",
)
#: Environment prefixes stripped by Rust's ``strip_outer_build_vars``.
STRIPPED_PREFIXES = ("CARGO_PKG_", "CARGO_LLVM_COV")
#: Environment prefixes removed before installing a package's test variables.
_OWN_PREFIXES = ("CARGO_PKG_", "CARGO_MANIFEST_", "CARGO_BIN_EXE_")


@dataclasses.dataclass(frozen=True, slots=True)
class ProfileRedirect:
    """How a nested command's coverage profile path is handled."""

    destination: str = "caller"
    directory: Path | None = None
    sequence: int = 0


#: Shared default describing a caller-owned profile destination.
_CALLER_PROFILE = ProfileRedirect()


@dataclasses.dataclass(frozen=True, slots=True)
class InstrumentedBase:
    """The instrumented test-process base environment and target layout."""

    env: dict[str, str]
    target_directory: Path

    @property
    def llvm_target(self) -> Path:
        """Coverage target directory."""
        return self.target_directory / "llvm-cov-target"


def parse_show_env(text: str) -> dict[str, str]:
    """Parse the ``KEY=VALUE`` lines printed by ``cargo llvm-cov show-env``.

    Parameters
    ----------
    text : str
        Complete show-env output.

    Returns
    -------
    dict[str, str]
        Parsed variables with shell-quoted values joined by single spaces.

    """
    values: dict[str, str] = {}
    for line in text.splitlines():
        if not line.strip():
            continue
        key, separator, raw = line.partition("=")
        if not separator or not key.isidentifier():
            fail(f"invalid cargo llvm-cov show-env line: {line!r}")
        try:
            parts = shlex.split(raw)
        except ValueError as error:
            fail(f"invalid quoted value for show-env key {key!r}: {error}")
        values[key] = " ".join(parts)
    return values


def _default_cargo_home(env: dict[str, str]) -> None:
    """Add Cargo's default home when the environment names none."""
    home = env.get("HOME")
    if "CARGO_HOME" not in env and home:
        env["CARGO_HOME"] = str(Path(home) / ".cargo")


def _strip_leaks(env: dict[str, str]) -> dict[str, str]:
    """Return *env* without show-env leak variables or outer codegen pins."""
    result = {key: value for key, value in env.items() if key not in SHOW_ENV_LEAKS}
    for key in COVERAGE_ENV_UNSETS:
        result.pop(key, None)
    return result


def instrumented_base(ambient: dict[str, str], show_env_text: str) -> InstrumentedBase:
    """Build the instrumented test environment base from show-env output.

    Parameters
    ----------
    ambient : dict[str, str]
        The process environment the warm-up is running in.
    show_env_text : str
        Output of ``cargo llvm-cov show-env``.

    Returns
    -------
    InstrumentedBase
        The merged environment and Cargo's coverage target directory.

    """
    printed = parse_show_env(show_env_text)
    target = printed.get("CARGO_LLVM_COV_TARGET_DIR", "target")
    build = printed.get("CARGO_LLVM_COV_BUILD_DIR", target)
    if target != build:
        fail("cargo llvm-cov show-env reported different target and build directories")
    env = _strip_leaks(ambient)
    env.update({
        key: value for key, value in printed.items() if key not in SHOW_ENV_LEAKS
    })
    for key in COVERAGE_ENV_UNSETS:
        env.pop(key, None)
    profile = env.get("LLVM_PROFILE_FILE")
    if profile:
        env["LLVM_PROFILE_FILE"] = str(
            Path(target) / "llvm-cov-target" / Path(profile).name
        )
    _default_cargo_home(env)
    return InstrumentedBase(env=env, target_directory=Path(target))


def _package_overlay(
    base: dict[str, str],
    facts: PackageFacts,
    *,
    nextest: bool,
    bin_dir: Path,
) -> dict[str, str]:
    """Install package variables over a copy of *base*."""
    env = {
        key: value for key, value in base.items() if not key.startswith(_OWN_PREFIXES)
    }
    env.update(facts.package_environment(nextest=nextest, bin_dir=bin_dir))
    _default_cargo_home(env)
    return env


def plain_test_environment(
    ambient: dict[str, str],
    facts: PackageFacts,
    target_root: Path,
) -> dict[str, str]:
    """Build a plain ``cargo test`` process environment for *facts*.

    Parameters
    ----------
    ambient : dict[str, str]
        The ambient environment.
    facts : PackageFacts
        Metadata for the package whose test process is modelled.
    target_root : Path
        Cargo's target directory for the lane.

    Returns
    -------
    dict[str, str]
        Environment variables matching plain Cargo's test process.
    """
    base = _strip_leaks(ambient)
    return _package_overlay(base, facts, nextest=False, bin_dir=target_root / "debug")


def instrumented_test_environment(
    base: InstrumentedBase, facts: PackageFacts
) -> dict[str, str]:
    """Build a nextest-under-coverage test process environment for *facts*.

    Parameters
    ----------
    base : InstrumentedBase
        Base produced by :func:`instrumented_base`.
    facts : PackageFacts
        Metadata for the package whose test process is modelled.

    Returns
    -------
    dict[str, str]
        Environment variables matching the instrumented test process.
    """
    return _package_overlay(
        base.env, facts, nextest=True, bin_dir=base.llvm_target / "debug"
    )


def strip_outer_build_vars(env: dict[str, str]) -> dict[str, str]:
    """Mirror Rust's ``strip_outer_build_vars`` filtering rule.

    Parameters
    ----------
    env : dict[str, str]
        Environment inherited from an outer test process.

    Returns
    -------
    dict[str, str]
        The environment without the jobserver, package or coverage variables
        the Rust helper removes.
    """
    return {
        key: value
        for key, value in env.items()
        if key != "CARGO_MAKEFLAGS"
        and not key.startswith("CARGO_PKG_")
        and not key.startswith(STRIPPED_PREFIXES[1])
    }


def resolve_target_directory(target: str, cwd: Path) -> str:
    """Resolve *target* lexically, as the Rust nested-Cargo helper does.

    An absolute value keeps its exact lexical spelling, including ``..``
    segments, because sccache hashes that spelling. A relative value is joined
    to *cwd* without collapsing segments.

    Parameters
    ----------
    target : str
        Target directory inherited from the test environment or fallback.
    cwd : Path
        Working directory used to resolve a relative target.

    Returns
    -------
    str
        The lexically resolved target directory.
    """
    path = Path(target)
    return target if path.is_absolute() else str(cwd / path)


def _profile_destination(
    source_env: dict[str, str], redirect: ProfileRedirect
) -> str | None:
    """Return the redirected profile path, preserving caller profiles."""
    inherited = source_env.get("LLVM_PROFILE_FILE")
    if inherited is None:
        return None
    if redirect.destination == "caller":
        return inherited
    if redirect.destination != "child_scratch":
        fail(f"unknown profile destination {redirect.destination!r}")
    if redirect.directory is None:
        fail("child-scratch profile redirection needs a scratch directory")
    return str(redirect.directory / f"nested-{redirect.sequence}-%p.profraw")


def nested_cargo_environment(
    test_env: dict[str, str],
    fallback_target: Path | str,
    cwd: Path,
    redirect: ProfileRedirect = _CALLER_PROFILE,
) -> dict[str, str]:
    """Apply the nested-Cargo filtering, target and profile rules to *test_env*.

    Parameters
    ----------
    test_env : dict[str, str]
        The modelled test process environment.
    fallback_target : Path | str
        Target directory used when the test environment inherits none.
    cwd : Path
        Working directory used to resolve a relative target directory.
    redirect : ProfileRedirect
        Profile-path policy for the child process.

    Returns
    -------
    dict[str, str]
        The filtered environment with ``CARGO_TARGET_DIR`` resolved.
    """
    env = strip_outer_build_vars(test_env)
    inherited_target = test_env.get("CARGO_TARGET_DIR")
    target = inherited_target or str(fallback_target)
    env["CARGO_TARGET_DIR"] = resolve_target_directory(target, cwd)
    redirected = _profile_destination(test_env, redirect)
    if redirected is not None:
        env["LLVM_PROFILE_FILE"] = redirected
    return env


def env_for_directory(
    test_env: dict[str, str],
    directory: Path,
    redirect: ProfileRedirect = _CALLER_PROFILE,
) -> dict[str, str]:
    """Mirror Rust's ``env_for_directory`` over an arbitrary environment.

    The inherited ``CARGO_TARGET_DIR`` is deliberately dropped before filtering
    so *directory* becomes the target, as the Rust helper does.

    Parameters
    ----------
    test_env : dict[str, str]
        Modelled test process environment.
    directory : Path
        Target directory forced for the child process.
    redirect : ProfileRedirect
        Profile-path policy for the child process.

    Returns
    -------
    dict[str, str]
        The filtered environment with the requested target directory.
    """
    without_target = {
        key: value for key, value in test_env.items() if key != "CARGO_TARGET_DIR"
    }
    return nested_cargo_environment(without_target, directory, directory, redirect)


def _empty_configuration_home(empty_root: Path) -> dict[str, str]:
    """Create and return the cargo-bdd CLI empty configuration roots."""
    names = {
        "HOME": "home",
        "XDG_CONFIG_HOME": "xdg-config-home",
        "XDG_CONFIG_DIRS": "xdg-config-dirs",
    }
    shutil.rmtree(empty_root, ignore_errors=True)
    values: dict[str, str] = {}
    for key, child in names.items():
        directory = empty_root / child
        directory.mkdir(parents=True, exist_ok=True)
        values[key] = str(directory)
    return values


def cli_child_environment(
    test_env: dict[str, str],
    workspace_root: Path,
    empty_root: Path,
) -> dict[str, str]:
    """Build the cargo-bdd CLI child environment chain's first stage.

    Parameters
    ----------
    test_env : dict[str, str]
        Environment of the cargo-bdd integration test process.
    workspace_root : Path
        Repository root; canonicalized as the Rust CLI test helper does.
    empty_root : Path
        Disposable directory holding empty HOME and XDG roots.

    Returns
    -------
    dict[str, str]
        Filtered environment handed to the CLI subcommand.
    """
    env = {
        key: value
        for key, value in test_env.items()
        if not key.startswith("CARGO_BDD_")
    }
    home_value = env.get("HOME", "")
    redirects = _empty_configuration_home(empty_root)
    for key, directory in (("CARGO_HOME", ".cargo"), ("RUSTUP_HOME", ".rustup")):
        if key in env:
            continue
        if home_value:
            env[key] = str(Path(home_value) / directory)
    env.update(redirects)
    if os.name == "nt":
        env = {
            key: value
            for key, value in env.items()
            if key.lower() != "cargo_net_offline"
        }
    env["CARGO_NET_OFFLINE"] = "true"
    fallback = Path(workspace_root).resolve() / "target"
    return nested_cargo_environment(env, fallback, workspace_root)
