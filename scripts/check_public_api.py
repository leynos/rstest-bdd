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
import sys
import typing as typ
from pathlib import Path

from public_api_commands import (
    CONFIGURATION_PATH,
    CONFIGURATION_PATHS,
    ConfigurationError,
    PublicApiInvocation,
    read_configuration,
)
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
    """

    tool_version: str = DEFAULT_TOOL_VERSION
    root: Path = REPOSITORY_ROOT
    config: Path | None = None
    cargo: str = "cargo"
    toolchain: str = DEFAULT_TOOLCHAIN
    update: bool = False


DEFAULT_OPTIONS = GateOptions()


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


def _run_cli(argv: cabc.Sequence[str] | None = None) -> int:
    """
    Build the Cyclopts app and run it, mapping a usage error to status 2.

    Parameters
    ----------
    argv : collections.abc.Sequence[str] | None
        The arguments after the program name, or ``None`` to use
        ``sys.argv``. The parameter exists so a test can drive the real parser
        in process without replacing the process's own command line.

    Returns
    -------
    int
        The gate's exit status, or cyclopts' own for a help request.
    """
    import cyclopts
    from cyclopts import Parameter
    from cyclopts.exceptions import CycloptsError

    # A usage error exits `1` by default, the status reserved for an unrecorded
    # decision. Re-raise it instead so this entry point can report it as `2`.
    app = cyclopts.App(
        name="check-public-api",
        help="Check rstest-bdd public-API changes against the recorded surface.",
        exit_on_error=False,
    )

    @dataclasses.dataclass(frozen=True, slots=True)
    class _CliOptions:
        """The command-line surface, flattened by Cyclopts from `GateOptions`."""

        tool_version: typ.Annotated[
            str, Parameter(help="Pinned cargo-public-api version.")
        ] = DEFAULT_TOOL_VERSION
        root: typ.Annotated[
            Path,
            Parameter(help="Repository root the configured paths resolve against."),
        ] = REPOSITORY_ROOT
        config: typ.Annotated[
            Path | None,
            Parameter(
                help=(
                    "One gate configuration; a relative path resolves against"
                    " --root. Defaults to every file in tools/public-api named by"
                    " CONFIGURATION_PATHS."
                )
            ),
        ] = None
        cargo: typ.Annotated[
            str, Parameter(help="Cargo executable used to dispatch the tool.")
        ] = "cargo"
        toolchain: typ.Annotated[
            str, Parameter(help="Rust toolchain that supplies rustdoc JSON.")
        ] = DEFAULT_TOOLCHAIN
        update: typ.Annotated[
            bool,
            Parameter(help="Record the generated surface instead of checking it."),
        ] = False

    @app.default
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
            )
        )

    try:
        return app(argv)
    except CycloptsError as error:
        # `--help` still exits `0` inside cyclopts; only a parse failure lands
        # here, and it is a gate error, not an unrecorded decision.
        print(error, file=sys.stderr)
        return EXIT_GATE_ERROR


if __name__ == "__main__":
    raise SystemExit(_run_cli())
