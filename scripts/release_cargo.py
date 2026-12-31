"""Isolated Cargo invocation for floor consumers.

The floor gate must see exactly what a fresh downstream resolver-2 consumer
sees, so every Cargo child runs with a scrubbed environment: no inherited
``CARGO_*``/``RUST*`` settings or wrappers, an isolated ``CARGO_HOME``, a
private target directory, and the floor toolchain first on ``PATH``. This
module owns the environment construction, the timeout constants and the small
Cargo wrapper; the case logic lives in :mod:`release_runner`.
"""

import os
import typing as typ

from release_command import CommandOutcome, run_command

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_toolchain import Toolchain

#: Wall-clock bound for resolving one consumer.
RESOLVE_TIMEOUT_SECONDS = 900.0
#: Wall-clock bound for building one consumer and its graph.
BUILD_TIMEOUT_SECONDS = 2400.0
#: Wall-clock bound for running a built canary.
RUN_TIMEOUT_SECONDS = 300.0

#: Prefixes of inherited variables that select compilers, flags or wrappers.
_SCRUBBED_PREFIXES = ("CARGO", "RUSTC", "RUSTDOC", "RUSTFLAGS", "RUSTUP_TOOLCHAIN")
#: Exact inherited variables this gate replaces or must not inherit.
_SCRUBBED_NAMES = frozenset({
    "RUSTUP_HOME",
    "PYTEST_ADDOPTS",
    "GIT_DIR",
    "GIT_WORK_TREE",
})


def prepare_environment(
    inherited: cabc.Mapping[str, str],
    toolchain: Toolchain,
    cargo_home: Path,
    target_dir: Path,
) -> dict[str, str]:
    """Return a scrubbed environment for a floor consumer.

    Parameters
    ----------
    inherited:
        The gate's environment.
    toolchain:
        Toolchain whose ``bin`` directory goes first on ``PATH``.
    cargo_home:
        Isolated ``CARGO_HOME``.
    target_dir:
        Private target directory, so the checkout's target is untouched.

    Returns
    -------
    dict[str, str]
        The complete child environment, without inherited compiler or Cargo
        settings and with the floor toolchain selected explicitly.
    """
    kept = {
        key: value
        for key, value in inherited.items()
        if not (key.startswith(_SCRUBBED_PREFIXES) or key in _SCRUBBED_NAMES)
    }
    path = os.pathsep.join([
        str(toolchain.cargo.parent),
        kept.get("PATH", "/usr/bin:/bin"),
    ])
    return {
        **kept,
        "CARGO_HOME": str(cargo_home),
        "CARGO_TARGET_DIR": str(target_dir),
        "PATH": path,
        "RUSTUP_TOOLCHAIN": toolchain.version,
    }


class Cargo:
    """Run Cargo for one floor toolchain and isolated environment.

    Attributes
    ----------
    toolchain:
        The toolchain whose ``cargo`` is invoked.
    environment:
        Complete environment for the child.
    """

    def __init__(
        self,
        toolchain: Toolchain,
        environment: cabc.Mapping[str, str],
    ) -> None:
        """Bind a Cargo invocation to *toolchain* and *environment*."""
        self.toolchain = toolchain
        self.environment = dict(environment)

    def __call__(
        self,
        args: cabc.Sequence[str],
        cwd: Path,
        *,
        timeout: float = RESOLVE_TIMEOUT_SECONDS,
    ) -> CommandOutcome:
        """Run ``cargo`` with *args* from *cwd*."""
        return run_command(
            [str(self.toolchain.cargo), *args],
            cwd=cwd,
            env=self.environment,
            timeout=timeout,
        )
