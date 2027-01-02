"""Locate the exact Rust toolchain a floor names.

The release gate builds each consumer with the precise release compiler its
declared ``rust-version`` names (``1.88.0``, ``1.89.0``, ``1.100.0``) rather
than the workspace nightly. The gate never installs a toolchain itself: a
missing toolchain fails the gate with a message naming the exact ``rustup
toolchain install`` command, so qualification cannot silently download a
compiler.
"""

import dataclasses as dc
from pathlib import Path

from release_command import ReleaseGateError, run_command


@dc.dataclass(frozen=True, slots=True)
class Toolchain:
    """An installed Rust toolchain.

    Attributes
    ----------
    version:
        Exact release, such as ``1.88.0``.
    cargo:
        Absolute path to that toolchain's ``cargo``.
    """

    version: str
    cargo: Path


def installed_toolchain(version: str) -> Toolchain:
    """Return the installed toolchain named by *version*.

    Parameters
    ----------
    version:
        Exact release, such as ``1.88.0``.

    Returns
    -------
    Toolchain
        The installed toolchain and its ``cargo`` path.

    Raises
    ------
    ReleaseGateError
        If ``rustup`` cannot locate the toolchain, with the install command.
    """
    outcome = run_command(
        ["rustup", "which", "--toolchain", version, "cargo"], timeout=60
    )
    if not outcome.is_success:
        install = f"rustup toolchain install {version} --profile minimal"
        message = (
            f"Rust toolchain {version} is not installed; run `{install}`: "
            f"{outcome.stderr.strip()[-500:]}"
        )
        raise ReleaseGateError(message)
    return Toolchain(version=version, cargo=Path(outcome.stdout.strip()))


def rustc_version(toolchain: Toolchain) -> str:
    """Return the ``rustc --version`` output for *toolchain*.

    Parameters
    ----------
    toolchain:
        The toolchain to query.

    Returns
    -------
    str
        The version line, used as evidence in the report.
    """
    rustc = toolchain.cargo.with_name("rustc")
    outcome = run_command([str(rustc), "--version"], timeout=60)
    outcome.require(f"rustc --version for {toolchain.version}")
    return outcome.stdout.strip()


def cargo_version(toolchain: Toolchain) -> str:
    """Return the ``cargo --version`` output for *toolchain*.

    Parameters
    ----------
    toolchain:
        The toolchain whose Cargo is queried.

    Returns
    -------
    str
        The version line, recorded beside the compiler version.
    """
    outcome = run_command([str(toolchain.cargo), "--version"], timeout=60)
    outcome.require(f"cargo --version for {toolchain.version}")
    return outcome.stdout.strip()
