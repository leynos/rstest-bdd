"""Run library and adapter qualification cases on their floor toolchains.

Each case builds a fresh downstream consumer — a standalone workspace outside
the checkout, with no lockfile, an isolated ``CARGO_HOME`` and a scrubbed
environment — and resolves it with the exact floor compiler. The resolver-2
``allow`` result is the verdict; a resolver-3 ``fallback`` control is recorded
for diagnosis and never changes it. The CLI case lives in :mod:`release_cli`.
"""

from release_cargo import BUILD_TIMEOUT_SECONDS, RUN_TIMEOUT_SECONDS
from release_command import ReleaseGateError, run_command
from release_consumer import AS_CONSUMER, CONTROL, Substitution, write_consumer
from release_graph import CargoGraph, too_new_active
from release_repository import active_packages, source_problems
from release_result import (
    CaseExecution,
    Evidence,
    RunResult,
    RunSpec,
    failed,
    passed,
)
from release_run_context import CanaryRun, CaseContext
from release_support import (
    case_cargo,
    chain_failure,
    offender_chains,
    resolve,
    supports_resolver3,
)

#: Packages every library/adapter active graph must not reach.
LIBRARY_FORBIDDEN = ("cargo-bdd", "ortho_config")


def gpui_native_prerequisites() -> list[str]:
    """Return the missing Ubuntu native build prerequisites for GPUI.

    The adapter compiles against the system fontconfig, xkbcommon, X11 and
    Wayland development packages the ``published-gpui`` CI job installs. A
    host without them cannot compile the GPUI case, so the operator runs it on
    a runner that provides them (CI or an Ubuntu 24.04 container).

    Returns
    -------
    list[str]
        Missing prerequisites; empty when the host can compile GPUI.
    """
    import shutil

    missing: list[str] = []
    if shutil.which("pkg-config") is None:
        missing.append("pkg-config")
        return missing
    outcome = run_command(
        [
            "pkg-config",
            "--exists",
            "fontconfig",
            "xkbcommon",
            "xkbcommon-x11",
            "x11",
            "xcur",
            "xcb",
            "wayland-client",
        ],
        timeout=60,
    )
    if not outcome.is_success:
        missing.append("fontconfig xkbcommon xkbcommon-x11 x11 xcur xcb wayland-client")
    return missing


def _build(run: CanaryRun, graph: CargoGraph, evidence: Evidence) -> RunResult:
    """Build the resolved consumer with ``--locked`` and run its canary."""
    case = run.context.case
    spec = RunSpec(case=case, mode=run.mode)
    build = run.cargo(
        ("build", "--locked", "--offline"),
        run.directory,
        timeout=BUILD_TIMEOUT_SECONDS,
    )
    if not build.is_success:
        status = "timeout" if build.timed_out else f"exit {build.exit_code}"
        return failed(
            spec,
            "build",
            f"cargo build failed ({status}): {build.stderr.strip()[-2500:]}",
            Evidence(
                packages=evidence.packages,
                offenders=tuple(too_new_active(graph, case.floor)),
                digest=evidence.digest,
            ),
        )
    if not case.run:
        return passed(spec, evidence)
    ran = run.cargo(
        ("run", "--locked", "--offline", "--quiet"),
        run.directory,
        timeout=RUN_TIMEOUT_SECONDS,
    )
    if not ran.is_success:
        status = "timeout" if ran.timed_out else f"exit {ran.exit_code}"
        return failed(
            spec,
            "run",
            f"canary run failed ({status}): {ran.stderr.strip()[-2000:]}",
            evidence,
        )
    return passed(spec, evidence)


def _graph_problems(graph: CargoGraph, run: CanaryRun) -> list[str]:
    """Return source, root and forbidden-package problems for *graph*.

    Parameters
    ----------
    graph:
        The resolved graph.
    run:
        The case run inputs and candidate archives.

    Returns
    -------
    list[str]
        Problems found; empty when the graph is valid.
    """
    case = run.context.case
    candidate_mode = case.source == "candidate"
    problems = source_problems(
        graph, run.archives, run.context.repository, expect_candidate=candidate_mode
    )
    if candidate_mode:
        missing = [name for name, *_ in case.roots if not graph.active_paths(name)]
        if missing:
            problems.append(f"roots missing from active graph: {', '.join(missing)}")
    return problems


def _verdict_failure(
    graph: CargoGraph, spec: RunSpec, evidence: Evidence
) -> RunResult | None:
    """Return the floor or forbidden-package failure, or ``None`` when clean."""
    case = spec.case
    offenders = too_new_active(graph, case.floor)
    if offenders:
        return failed(
            spec,
            "graph",
            f"active packages declare a floor above {case.floor}: "
            f"{offender_chains(offenders)}",
            Evidence(
                packages=evidence.packages,
                offenders=tuple(offenders),
                digest=evidence.digest,
            ),
        )
    forbidden = [name for name in LIBRARY_FORBIDDEN if graph.active_paths(name)]
    if forbidden:
        return failed(
            spec,
            "graph",
            "library graph reaches forbidden packages: "
            f"{chain_failure(graph, forbidden, None)}",
            evidence,
        )
    return None


def run_canary_mode(run: CanaryRun) -> RunResult:
    """Run one library/adapter case under one resolver mode.

    Parameters
    ----------
    run:
        The Cargo binding, case inputs, resolver mode, consumer directory,
        candidate archives and whether this is the resolver-3 control.

    Returns
    -------
    RunResult
        The recorded outcome.

    Notes
    -----
    The control is never compiled or run: it records the graph verdict and
    exists to show what resolver 3 would have selected, not to certify a
    build.
    """
    case = run.context.case
    spec = RunSpec(case=case, mode=run.mode)
    verdict = not run.control
    try:
        write_consumer(
            run.directory,
            case,
            run.mode,
            Substitution(
                run.archives if case.source == "candidate" else {},
                run.context.repository if case.source == "candidate" else "",
            ),
        )
    except ReleaseGateError as error:
        return failed(spec, "write", str(error))
    graph, digest, error = resolve(run.cargo, run.directory)
    if graph is None:
        return failed(spec, "resolve", error, Evidence(digest=digest))
    evidence = Evidence(packages=active_packages(graph), digest=digest)
    problems = _graph_problems(graph, run)
    if problems:
        return failed(spec, "graph", "; ".join(problems), evidence)
    if verdict:
        failure = _verdict_failure(graph, spec, evidence)
        if failure is not None:
            return failure
    if run.control or not run.context.build:
        return passed(spec, evidence, stage="graph-only")
    return _build(run, graph, evidence)


def run_library_case(context: CaseContext) -> CaseExecution:
    """Run the resolver-2 verdict and resolver-3 control for a canary case.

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
    verdict = run_canary_mode(
        CanaryRun(
            cargo=cargo,
            context=context,
            mode=AS_CONSUMER,
            directory=case_dir / "consumer",
            archives=archives,
        )
    )
    control = None
    if supports_resolver3(context.case.floor):
        control = run_canary_mode(
            CanaryRun(
                cargo=cargo,
                context=context,
                mode=CONTROL,
                directory=case_dir / "control",
                archives=archives,
                control=True,
            )
        )
    return CaseExecution(verdict=verdict, control=control)
