#!/usr/bin/env python3
"""
Check or record the `rstest-bdd` public-API surface.

`rstest_bdd::prelude` is a glob-import target: adding a name to it can make a
downstream `use rstest_bdd::prelude::*;` ambiguous on a patch release, which
the Cargo Book classifies as a permitted minor change. `cargo-semver-checks`
does not report that hazard. This entry point records the surface with
`cargo public-api`, compares it with the working tree, and compares the working
tree with the last published release. A difference from the recording fails the
pull request until the recording is updated in the same change, so every
addition is visible in review.

Use ``make public-api`` to check and ``make update-public-api`` to record a
deliberate change. The recorded surface is ``tools/public-api/rstest-bdd.api``,
and the reviewed settings are ``tools/public-api/gate.toml``. The orchestration
lives in :mod:`public_api_gate`; the exit statuses are documented there.

`main` and `GateOptions` are importable without Cyclopts: the CLI dependency is
loaded only when the module runs as a script, so the in-process tests exercise
the entry point without instrumenting Cyclopts in the coverage measurement.
"""

import dataclasses
import math
import sys
import typing as typ
from pathlib import Path

from public_api_bounded import CHILD_TIMEOUT_SECONDS
from public_api_commands import (
    CONFIGURATION_PATH,
    CONFIGURATION_PATHS,
    PublicApiInvocation,
)
from public_api_configuration import ConfigurationError, read_configuration
from public_api_gate import run_gates
from public_api_outcome import EXIT_GATE_ERROR, GateOutcome

if typ.TYPE_CHECKING:
    import collections.abc as cabc

REPOSITORY_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_TOOLCHAIN = "nightly-2026-08-07"
DEFAULT_TOOL_VERSION = "0.53.0"


def _emit(outcome: GateOutcome) -> None:
    """Print an outcome to the stream its status deserves."""
    stream = sys.stdout if outcome.exit_code == 0 else sys.stderr
    for message in outcome.messages:
        print(message, file=stream)


@dataclasses.dataclass(frozen=True, slots=True)
class GateOptions:
    """Command-line options for one gate invocation.

    Attributes
    ----------
    tool_version : str
        Pinned `cargo-public-api` version.
    root : Path
        Repository root the configured paths resolve against.
    config : Path | None
        One gate configuration, or ``None`` for the defaults.
    cargo : str
        Cargo executable used to dispatch the tool.
    toolchain : str
        Rust toolchain that supplies rustdoc JSON.
    update : bool
        Whether to record the generated surface instead of checking it.
    timeout : float
        Wall-clock bound in seconds for each child command.
    """

    tool_version: str = DEFAULT_TOOL_VERSION
    root: Path = REPOSITORY_ROOT
    config: Path | None = None
    cargo: str = "cargo"
    toolchain: str = DEFAULT_TOOLCHAIN
    update: bool = False
    timeout: float = CHILD_TIMEOUT_SECONDS


DEFAULT_OPTIONS = GateOptions()


def _timeout_error(timeout: float) -> str | None:
    """Return why *timeout* cannot bound a child, or ``None`` when it can.

    ``float("inf")`` and NaN are accepted by the option parser, but a selector
    cannot wait for them: the wait raises ``OverflowError`` or ``ValueError``
    instead of ``TimeoutExpired``, leaving a live child with no deadline.
    Every bound the gate runs under must be a finite, positive number of
    seconds.

    Returns
    -------
    str | None
        A diagnostic naming the unusable bound, or ``None`` when it is usable.
    """
    if not math.isfinite(timeout) or timeout <= 0:
        return f"timeout must be a positive finite number of seconds, not {timeout!r}"
    return None


def main(options: GateOptions = DEFAULT_OPTIONS) -> int:
    """
    Check or record the `rstest-bdd` public API.

    Parameters
    ----------
    options : GateOptions
        The parsed options.

    Returns
    -------
    int
        The gate's exit status.
    """
    invalid_timeout = _timeout_error(options.timeout)
    if invalid_timeout is not None:
        print(invalid_timeout, file=sys.stderr)
        return EXIT_GATE_ERROR
    # Both an explicit `--config` and the defaults resolve against `--root`,
    # matching the `--root` help. An absolute `--config` is left as given.
    configuration_paths = (
        (options.root / options.config,)
        if options.config is not None
        else tuple(
            options.root / CONFIGURATION_PATH.parent / name
            for name in CONFIGURATION_PATHS
        )
    )
    try:
        invocations = tuple(
            PublicApiInvocation(
                root=options.root,
                cargo=options.cargo,
                toolchain=options.toolchain,
                configuration=read_configuration(path),
                timeout=options.timeout,
            )
            for path in configuration_paths
        )
    except ConfigurationError as error:
        print(error, file=sys.stderr)
        return EXIT_GATE_ERROR
    outcome = run_gates(
        invocations,
        update=options.update,
        tool_version=options.tool_version,
    )
    _emit(outcome)
    return outcome.exit_code


_HELP = {
    "tool_version": "Pinned cargo-public-api version.",
    "root": "Repository root the configured paths resolve against.",
    "config": (
        "One gate configuration; a relative path resolves against --root."
        " Defaults to every file in tools/public-api named by CONFIGURATION_PATHS."
    ),
    "cargo": "Cargo executable used to dispatch the tool.",
    "toolchain": "Rust toolchain that supplies rustdoc JSON.",
    "update": "Record the generated surface instead of checking it.",
    "timeout": "Wall-clock bound in seconds for each cargo-public-api child;"
    " a positive finite number.",
}


def _run_cli(argv: cabc.Sequence[str] | None = None) -> int:
    """
    Build the Cyclopts app and run it, mapping a usage error to status 2.

    Parameters
    ----------
    argv : collections.abc.Sequence[str] | None
        The arguments after the program name, or ``None`` for ``sys.argv``, so
        a test can drive the real parser in process.

    Returns
    -------
    int
        The gate's exit status, or cyclopts' own for a help request.
    """
    import cyclopts
    from cyclopts import Parameter
    from cyclopts.exceptions import CycloptsError

    @dataclasses.dataclass(frozen=True, slots=True)
    class _CliOptions:
        """The command-line surface, flattened by Cyclopts from `GateOptions`."""

        tool_version: typ.Annotated[str, Parameter(help=_HELP["tool_version"])] = (
            DEFAULT_TOOL_VERSION
        )
        root: typ.Annotated[Path, Parameter(help=_HELP["root"])] = REPOSITORY_ROOT
        config: typ.Annotated[Path | None, Parameter(help=_HELP["config"])] = None
        cargo: typ.Annotated[str, Parameter(help=_HELP["cargo"])] = "cargo"
        toolchain: typ.Annotated[str, Parameter(help=_HELP["toolchain"])] = (
            DEFAULT_TOOLCHAIN
        )
        update: typ.Annotated[bool, Parameter(help=_HELP["update"])] = False
        timeout: typ.Annotated[float, Parameter(help=_HELP["timeout"])] = (
            CHILD_TIMEOUT_SECONDS
        )

    def _cli(
        options: typ.Annotated[_CliOptions, Parameter(name="*")] | None = None,
    ) -> int:
        """Dispatch to `main` with the parsed options."""
        resolved = options if options is not None else _CliOptions()
        return main(
            GateOptions(
                tool_version=resolved.tool_version,
                root=resolved.root,
                config=resolved.config,
                cargo=resolved.cargo,
                toolchain=resolved.toolchain,
                update=resolved.update,
                timeout=resolved.timeout,
            )
        )

    # A usage error exits `1` by default, the status reserved for an unrecorded
    # decision, so `exit_on_error` is off and the error is mapped to `2` below.
    app: cyclopts.App = cyclopts.App(
        name="check-public-api",
        help="Check rstest-bdd public-API changes against the recorded surface.",
        exit_on_error=False,
    )
    app.default(_cli)
    try:
        return app(argv)
    except CycloptsError as error:
        # `--help` exits `0` inside cyclopts; only a parse failure lands here.
        print(error, file=sys.stderr)
        return EXIT_GATE_ERROR


if __name__ == "__main__":
    raise SystemExit(_run_cli())
