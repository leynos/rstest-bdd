"""Build and smoke-test the packaged ``cargo-bdd`` binary at its 1.89 floor.

The CLI case is deliberately not a canary dependency: the packaged
``cargo-bdd`` archive is unpacked as the member of its own fresh workspace,
its siblings are substituted from the candidate repository, and the real
binary is built with ``--locked`` and run for ``--version`` and ``--help``.
The active graph must include ``ortho_config`` and the candidate harness and
must not include any package above the CLI floor.
"""

import dataclasses as dc
import tarfile
import typing as typ
from pathlib import Path

from release_cargo import BUILD_TIMEOUT_SECONDS, RUN_TIMEOUT_SECONDS, Cargo
from release_command import ReleaseGateError, run_command
from release_consumer import (
    AS_CONSUMER,
    CONTROL,
    CliArchive,
    Mode,
    Substitution,
    reset_directory,
    write_cli_workspace,
)
from release_metadata import too_new_active
from release_result import (
    CaseExecution,
    Evidence,
    RunResult,
    RunSpec,
    failed,
    passed,
)
from release_support import case_cargo, resolve, supports_resolver3
from release_verdict import GraphInputs, judge_cli_graph

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_archives import ArchiveRecord
    from release_graph import CargoGraph
    from release_run_context import CaseContext


@dc.dataclass(frozen=True, slots=True)
class CliRun:
    """One CLI resolver mode ready to create its workspace.

    Attributes
    ----------
    cargo:
        The floor Cargo bound to the isolated environment.
    context:
        The case run inputs.
    mode:
        Resolver mode to write and judge.
    workspace:
        Workspace directory to create.
    archive:
        The unpacked CLI package used as the workspace member.
    archives:
        Candidate archives keyed by name.
    control:
        Whether this is the resolver-3 comparison, which stops after the
        graph verdict.
    """

    cargo: Cargo
    context: CaseContext
    mode: Mode
    workspace: Path
    archive: CliArchive
    archives: cabc.Mapping[str, ArchiveRecord]
    control: bool = False


@dc.dataclass(frozen=True, slots=True)
class CliBuild:
    """The resolved CLI workspace ready to compile and smoke.

    Attributes
    ----------
    cargo:
        The floor Cargo bound to the isolated environment.
    context:
        The case run inputs.
    mode:
        Resolver mode that produced the graph.
    workspace:
        The resolved workspace directory.
    graph:
        The resolved graph.
    evidence:
        Dependency evidence to record on the result.
    """

    cargo: Cargo
    context: CaseContext
    mode: Mode
    workspace: Path
    graph: CargoGraph
    evidence: Evidence


def _run_cli_mode(run: CliRun) -> RunResult:
    """Run the CLI member-workspace case under one resolver mode.

    Parameters
    ----------
    run:
        The Cargo binding, case inputs, resolver mode, workspace, unpacked CLI
        archive, candidate archives and control switch.

    Returns
    -------
    RunResult
        The recorded outcome.
    """
    context = run.context
    case = context.case
    mode = run.mode
    spec = RunSpec(case=case, mode=mode)
    try:
        write_cli_workspace(
            run.workspace,
            archive=run.archive,
            substitution=Substitution(run.archives, context.repository),
            mode=mode,
        )
    except ReleaseGateError as error:
        return failed(spec, "write", str(error))
    graph, digest, error = resolve(
        run.cargo, run.workspace, "cargo-bdd", run.context.target or None
    )
    if graph is None:
        return failed(spec, "resolve", error, Evidence(digest=digest))
    result, evidence = judge_cli_graph(
        graph,
        case,
        mode,
        GraphInputs(
            archives=run.archives,
            repository=context.repository,
            expect_candidate=case.source == "candidate",
            digest=digest,
            control=run.control,
        ),
    )
    if result.status != "pass":
        return result
    if run.control or not context.build:
        return result
    return _build_cli(
        CliBuild(
            cargo=run.cargo,
            context=context,
            mode=mode,
            workspace=run.workspace,
            graph=graph,
            evidence=evidence,
        )
    )


def _cli_smoke_failure(
    build: CliBuild, spec: RunSpec, target: Path
) -> RunResult | None:
    """Run the built binary's version and help checks, or return failure."""
    for flag in ("--version", "--help"):
        smoke = run_command(
            [str(target), flag],
            cwd=build.workspace,
            env=build.cargo.environment,
            timeout=RUN_TIMEOUT_SECONDS,
        )
        if not smoke.is_success:
            return failed(
                spec,
                "run",
                f"cargo-bdd {flag} failed: {smoke.stderr.strip()[-1500:]}",
                build.evidence,
            )
    return None


def _build_cli(build: CliBuild) -> RunResult:
    """Build the CLI binary and run its version and help smoke checks."""
    case = build.context.case
    spec = RunSpec(case=case, mode=build.mode)
    outcome = build.cargo(
        ("build", "--locked", "--offline", "-p", "cargo-bdd", "--bin", "cargo-bdd"),
        build.workspace,
        timeout=BUILD_TIMEOUT_SECONDS,
    )
    if not outcome.is_success:
        return failed(
            spec,
            "build",
            f"cargo build failed ({outcome.status}): {outcome.stderr.strip()[-2500:]}",
            Evidence(
                packages=build.evidence.packages,
                offenders=tuple(
                    too_new_active(build.graph, case.floor, build.graph.root)
                ),
                digest=build.evidence.digest,
                graph=build.evidence.graph,
            ),
        )
    target = Path(build.cargo.environment["CARGO_TARGET_DIR"]) / "debug" / "cargo-bdd"
    failure = _cli_smoke_failure(build, spec, target)
    return failure if failure is not None else passed(spec, build.evidence)


def _unpack_cli_archive(context: CaseContext) -> CliArchive:
    """Unpack the packaged CLI archive into the case scratch directory."""
    archives = context.candidate.by_name
    archive_root = context.scratch / "cli-archive"
    reset_directory(archive_root)
    archive_root.mkdir(parents=True, exist_ok=True)
    cli_archive = archives["cargo-bdd"].path
    with tarfile.open(cli_archive, "r:gz") as tar:
        tar.extractall(archive_root, filter="data")
    return CliArchive(archive_root, cli_archive.stem)


def run_cli_case(context: CaseContext) -> CaseExecution:
    """Run the resolver-2 verdict and resolver-3 control for the CLI case.

    Parameters
    ----------
    context:
        The case, candidate, scratch, environment, repository and build
        switch.

    Returns
    -------
    CaseExecution
        Verdict and control results.
    """
    cargo, case_dir = case_cargo(context.case, context.scratch, context.inherited)
    archives = context.candidate.by_name
    archive = _unpack_cli_archive(context)
    verdict = _run_cli_mode(
        CliRun(
            cargo=cargo,
            context=context,
            mode=AS_CONSUMER,
            workspace=case_dir / "consumer",
            archive=archive,
            archives=archives,
        )
    )
    control = None
    if supports_resolver3(context.case.floor):
        control = _run_cli_mode(
            CliRun(
                cargo=cargo,
                context=context,
                mode=CONTROL,
                workspace=case_dir / "control",
                archive=archive,
                archives=archives,
                control=True,
            )
        )
    return CaseExecution(verdict=verdict, control=control)
