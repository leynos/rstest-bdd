#!/usr/bin/env python3
"""Trybuild environment, flags and target-layout helpers for warm-up recipes.

Trybuild's pinned implementation removes ``RUSTFLAGS``, sets
``CARGO_INCREMENTAL=0`` and points ``CARGO_TARGET_DIR`` at the shared trybuild
target when it invokes Cargo. It also renders rustflags as a TOML array for
Cargo's ``--config`` option and forwards the test binary's enabled features.
This module centralizes those rules so every trybuild warm-up recipe uses the
same child environment and command arguments.
"""

import os
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

from warm_fixture_errors import fail


def trybuild_child_environment(
    test_env: dict[str, str], target_directory: Path
) -> dict[str, str]:
    """Apply trybuild's child environment changes to *test_env*.

    Parameters
    ----------
    test_env : dict[str, str]
        The modelled test-process environment.
    target_directory : Path
        Cargo target directory shared by the generated trybuild projects.

    Returns
    -------
    dict[str, str]
        The child environment with ``RUSTFLAGS`` removed, ``CARGO_INCREMENTAL``
        set to ``0`` and ``CARGO_TARGET_DIR`` redirected.
    """
    env = dict(test_env)
    env.pop("RUSTFLAGS", None)
    env["CARGO_INCREMENTAL"] = "0"
    env["CARGO_TARGET_DIR"] = str(target_directory)
    return env


def trybuild_rustflags_toml(test_env: dict[str, str]) -> str:
    """Render trybuild's dependency-build rustflags array as TOML.

    This matches ``cargo(project)`` in trybuild's ``build_dependencies``, whose
    rustc invocations carry no diagnostic-width flag. The per-test builds add
    ``--diagnostic-width=140``, but sccache filters that argument from its key.

    Parameters
    ----------
    test_env : dict[str, str]
        Modelled test-process environment; its ``RUSTFLAGS`` substring controls
        the coverage flag, mirroring trybuild's own check.

    Returns
    -------
    str
        A TOML array suitable as a Cargo ``--config`` value.
    """
    flags = ["--cfg", "trybuild", "--verbose", "-A", "dead_code"]
    if "-C instrument-coverage" in test_env.get("RUSTFLAGS", ""):
        flags.extend(["-C", "instrument-coverage"])
    rendered = ", ".join(
        '"' + flag.replace("\\", "\\\\").replace('"', '\\"') + '"' for flag in flags
    )
    return f"[{rendered}]"


def trybuild_feature_args(features: tuple[str, ...] | None) -> tuple[str, ...]:
    """Return trybuild's Cargo feature arguments for *features*.

    ``None`` forwards no flag, while an empty tuple forwards
    ``--no-default-features --features ""`` exactly as trybuild does.

    Returns
    -------
    tuple[str, ...]
        The Cargo feature arguments.
    """
    if features is None:
        return ()
    return ("--no-default-features", "--features", ",".join(features))


def host_target_triple() -> str:
    """Return the Linux host target triple trybuild passes to Cargo.

    Returns
    -------
    str
        The host target triple.
    """
    machine = os.uname().machine if hasattr(os, "uname") else ""
    mapping = {
        "x86_64": "x86_64-unknown-linux-gnu",
        "aarch64": "aarch64-unknown-linux-gnu",
    }
    if os.name != "posix" or machine not in mapping:
        fail(f"unsupported warm-up host for trybuild target triple: {machine!r}")
    return mapping[machine]
