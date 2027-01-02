"""Run library and adapter qualification cases on their floor toolchains.

Each case builds a fresh downstream consumer — a standalone workspace outside
the checkout, with no lockfile, an isolated ``CARGO_HOME`` and a scrubbed
environment — and resolves it with the exact floor compiler. The resolver-2
``allow`` result is the verdict; a resolver-3 ``fallback`` control is recorded
for diagnosis and never changes it. The CLI case lives in :mod:`release_cli`.
"""

import re
import typing as typ
from pathlib import Path

from release_cargo import BUILD_TIMEOUT_SECONDS, RUN_TIMEOUT_SECONDS
from release_command import CommandOutcome, ReleaseGateError, run_command
from release_consumer import AS_CONSUMER, CONTROL, Substitution, write_consumer
from release_metadata import exact_toolchain, too_new_active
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
from release_toolchain import installed_toolchain, rustc_version

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_cases import Case
    from release_graph import CargoGraph

#: Packages every library/adapter active graph must not reach.
LIBRARY_FORBIDDEN = ("cargo-bdd", "ortho_config")
#: ``pkg-config`` modules the gpui 0.2.2 Linux build probes or links against.
GPUI_PKG_CONFIG_MODULES = (
    "xkbcommon-x11",
    "xcb-render",
    "xcb-shape",
    "xcb-xfixes",
)
#: Canary marker for a generated ``#[scenario]`` test.
_HAS_SCENARIO = re.compile(r"#\[scenario\s*\(")
#: Cargo arguments that compile and run the generated scenario test offline.
_TEST_ARGS = ("test", "--locked", "--offline")


def gpui_native_prerequisites() -> list[str]:
    """Return the missing Ubuntu native build prerequisites for GPUI.

    The Linux branches of the gpui 0.2.2 graph probe ``pkg-config`` for
    ``xkbcommon-x11``, ``xcb-render``, ``xcb-shape`` and ``xcb-xfixes`` (via
    ``x11``'s ``xlib`` and ``xcb``'s extension features), link ``X11-xcb``
    directly for ``xcb``'s ``xlib_xcb`` feature, and link ``xkbcommon`` and
    ``xkbcommon-x11``. Fontconfig and Wayland are loaded with ``dlopen`` and
    FreeType falls back to its vendored source. On Debian and Ubuntu, the
    extension packages pull ``libx11-dev`` and ``libx11-xcb-dev`` in
    transitively, so probing the four modules tests the whole chain.

    Returns
    -------
    list[str]
        Missing prerequisites; empty when the host can compile GPUI.
    """
    import shutil

    if shutil.which("pkg-config") is None:
        return ["pkg-config"]
    modules = GPUI_PKG_CONFIG_MODULES
    all_modules_present = run_command(
        ["pkg-config", "--exists", *modules], timeout=60
    ).is_success
    if all_modules_present and _gpui_x11_headers_present():
        return []
    missing = [
        module
        for module in modules
        if not run_command(["pkg-config", "--exists", module], timeout=60).is_success
    ]
    if not _gpui_x11_headers_present():
        missing.append("X11 headers (libx11-dev, libx11-xcb-dev)")
    return missing


def _gpui_x11_headers_present() -> bool:
    """Return whether the X11 C headers the xcb ``xlib_xcb`` feature links exist."""
    return (
        Path("/usr/include/X11/Xlib.h").is_file()
        and Path("/usr/include/X11/Xlib-xcb.h").is_file()
    )


def _build_failure(
    run: CanaryRun, graph: CargoGraph, evidence: Evidence, build: CommandOutcome
) -> RunResult:
    """Return the build-stage failure for a completed build command."""
    case = run.context.case
    return failed(
        RunSpec(case=case, mode=run.mode),
        "build",
        f"cargo build failed ({build.status}): {build.stderr.strip()[-2500:]}",
        Evidence(
            packages=evidence.packages,
            offenders=tuple(too_new_active(graph, case.floor)),
            digest=evidence.digest,
        ),
    )


def _scenario_test_failure(
    run: CanaryRun, spec: RunSpec, evidence: Evidence
) -> RunResult | None:
    """Run the scenario test when the canary declares one, or return failure."""
    if not _HAS_SCENARIO.search(run.context.case.canary):
        return None
    tests = run.cargo(_TEST_ARGS, run.directory, timeout=RUN_TIMEOUT_SECONDS)
    if tests.is_success:
        return None
    return failed(
        spec,
        "test",
        f"scenario test failed ({tests.status}): "
        f"{tests.stdout.strip()[-1500:]} {tests.stderr.strip()[-1500:]}",
        evidence,
    )


def _canary_failure(
    run: CanaryRun, spec: RunSpec, evidence: Evidence
) -> RunResult | None:
    """Run the compiled canary unless the case is build-only."""
    if not run.context.case.run:
        return None
    ran = run.cargo(
        ("run", "--locked", "--offline", "--quiet"),
        run.directory,
        timeout=RUN_TIMEOUT_SECONDS,
    )
    if ran.is_success:
        return None
    return failed(
        spec,
        "run",
        f"canary run failed ({ran.status}): {ran.stderr.strip()[-2000:]}",
        evidence,
    )


def _build(run: CanaryRun, graph: CargoGraph, evidence: Evidence) -> RunResult:
    """Build the resolved consumer with ``--locked`` and run its canary.

    ``cargo build`` compiles the canary binary and its dependency graph; it
    does not run ``#[scenario]`` tests. A case whose canary declares a
    scenario therefore also runs ``cargo test --locked --offline`` so the
    generated scenario test executes, while every case still runs its binary.

    Returns
    -------
    RunResult
        The recorded outcome.
    """
    case = run.context.case
    spec = RunSpec(case=case, mode=run.mode)
    build = run.cargo(
        ("build", "--locked", "--offline"),
        run.directory,
        timeout=BUILD_TIMEOUT_SECONDS,
    )
    if not build.is_success:
        return _build_failure(run, graph, evidence, build)
    failure = _scenario_test_failure(run, spec, evidence)
    if failure is None:
        failure = _canary_failure(run, spec, evidence)
    return failure if failure is not None else passed(spec, evidence)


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


def _write_run_consumer(run: CanaryRun) -> str | None:
    """Write the consumer workspace; return the error text on failure."""
    case = run.context.case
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
        return str(error)
    return None


def _graph_failure(
    run: CanaryRun, spec: RunSpec, graph: CargoGraph, evidence: Evidence
) -> RunResult | None:
    """Return the graph or floor failure, or ``None`` when the graph is clean."""
    problems = _graph_problems(graph, run)
    if problems:
        return failed(spec, "graph", "; ".join(problems), evidence)
    if run.control:
        return None
    return _verdict_failure(graph, spec, evidence)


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
    problem = _write_run_consumer(run)
    if problem is not None:
        return failed(spec, "write", problem)
    graph, digest, error = resolve(
        run.cargo, run.directory, target=run.context.target or None
    )
    if graph is None:
        return failed(spec, "resolve", error, Evidence(digest=digest))
    evidence = Evidence(packages=active_packages(graph), digest=digest)
    failure = _graph_failure(run, spec, graph, evidence)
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


def host_target() -> str:
    """Return the host target triple."""
    outcome = run_command(["rustc", "-vV"], timeout=60)
    outcome.require("rustc -vV")
    for line in outcome.stdout.splitlines():
        if line.startswith("host: "):
            return line.removeprefix("host: ").strip()
    message = "rustc -vV did not report a host triple"
    raise ReleaseGateError(message)


def toolchain_versions(cases: cabc.Sequence[Case]) -> dict[str, str]:
    """Return ``rustc --version`` text for each floor the cases use."""
    versions: dict[str, str] = {}
    for case in cases:
        if case.floor in versions:
            continue
        toolchain = installed_toolchain(exact_toolchain(case.floor))
        versions[case.floor] = rustc_version(toolchain)
    return versions


def check_gpui_prerequisites(cases: cabc.Sequence[Case], *, build: bool) -> None:
    """Refuse a compiling GPUI case on a host without its native libraries."""
    if not build or not any(case.name == "gpui-adapter" for case in cases):
        return
    missing = gpui_native_prerequisites()
    if missing:
        message = (
            "gpui-adapter cannot compile here: missing native build prerequisites "
            f"({', '.join(missing)}). Run the GPUI case on Ubuntu 24.04 with the "
            "published-gpui packages, or use --graph-only for a resolver-only "
            "rehearsal."
        )
        raise ReleaseGateError(message)
