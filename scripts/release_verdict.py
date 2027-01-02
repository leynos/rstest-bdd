"""Judge a resolved library or adapter graph before compiling it.

A passing graph verdict requires valid first-party sources, every case root
reachable, no forbidden CLI-only package, and no active dependency whose
declared ``rust-version`` exceeds the case floor. The resolver-3 control is
judged by the same source and root checks but skips the floor verdict, since
it exists only to show what resolver 3 would have selected. The complete
resolved graph is attached to every result as evidence.
"""

import dataclasses as dc
import typing as typ

from release_evidence import graph_evidence
from release_graph import CargoGraph
from release_metadata import too_new_active
from release_repository import active_packages, source_problems
from release_result import Evidence, RunResult, RunSpec, failed, passed
from release_support import chain_failure, offender_chains

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from release_archives import ArchiveRecord
    from release_cases import Case
    from release_consumer import Mode
    from release_graph import ResolvedPackage

#: Packages every library/adapter active graph must not reach.
LIBRARY_FORBIDDEN = ("cargo-bdd", "ortho_config")
#: Packages the CLI active graph must reach.
CLI_REQUIRED = ("ortho_config", "rstest-bdd-harness")


@dc.dataclass(frozen=True, slots=True)
class GraphInputs:
    """Context needed to judge one resolved graph.

    Attributes
    ----------
    archives:
        Candidate or published archives keyed by name.
    repository:
        Candidate Git repository URL, empty in registry mode.
    expect_candidate:
        Whether first-party packages must come from *repository*.
    digest:
        Digest of the generated lockfile.
    control:
        Whether this is the resolver-3 comparison, which skips the floor
        verdict.
    """

    archives: cabc.Mapping[str, ArchiveRecord]
    repository: str
    expect_candidate: bool
    digest: str = ""
    control: bool = False


def _source_problems(graph: CargoGraph, case: Case, inputs: GraphInputs) -> list[str]:
    """Return source and root-reachability problems for *graph*."""
    problems = source_problems(
        graph,
        inputs.archives,
        inputs.repository,
        expect_candidate=inputs.expect_candidate,
    )
    if inputs.expect_candidate:
        missing = [name for name, *_ in case.roots if not graph.active_paths(name)]
        if missing:
            problems.append(f"roots missing from active graph: {', '.join(missing)}")
    return problems


def _forbidden_failure(
    graph: CargoGraph, spec: RunSpec, evidence: Evidence
) -> RunResult | None:
    """Return the forbidden-package failure, or ``None`` when clean."""
    forbidden = [name for name in LIBRARY_FORBIDDEN if graph.active_paths(name)]
    if not forbidden:
        return None
    return failed(
        spec,
        "graph",
        "library graph reaches forbidden packages: "
        f"{chain_failure(graph, forbidden, None)}",
        evidence,
    )


def _verdict_failure(
    graph: CargoGraph, case: Case, spec: RunSpec, evidence: Evidence
) -> RunResult | None:
    """Return the floor or forbidden-package failure, or ``None`` when clean."""
    offenders = too_new_active(graph, case.floor)
    if offenders:
        return failed(
            spec,
            "graph",
            f"active packages declare a floor above {case.floor}: "
            f"{offender_chains(offenders)}",
            dc.replace(evidence, offenders=tuple(offenders)),
        )
    return _forbidden_failure(graph, spec, evidence)


def judge_graph(
    graph: CargoGraph, case: Case, mode: Mode, inputs: GraphInputs
) -> tuple[RunResult, Evidence]:
    """Judge *graph* for *case* and return its result and evidence.

    Parameters
    ----------
    graph:
        The resolved consumer graph.
    case:
        Matrix case whose roots and floor are judged.
    mode:
        Resolver mode that produced *graph*.
    inputs:
        Source, digest and control context for the verdict.

    Returns
    -------
    tuple[RunResult, Evidence]
        The graph verdict (a failed result, or a graph-only pass) and the
        evidence attached to it.
    """
    spec = RunSpec(case=case, mode=mode)
    evidence = Evidence(
        packages=active_packages(graph),
        digest=inputs.digest,
        graph=graph_evidence(graph),
    )
    problems = _source_problems(graph, case, inputs)
    if problems:
        return failed(spec, "graph", "; ".join(problems), evidence), evidence
    if not inputs.control:
        failure = _verdict_failure(graph, case, spec, evidence)
        if failure is not None:
            return failure, evidence
    return passed(spec, evidence, stage="graph-only"), evidence


def _member_source_problems(graph: CargoGraph, inputs: GraphInputs) -> list[str]:
    """Check first-party sources, allowing the member CLI package itself.

    The unpacked ``cargo-bdd`` package is the workspace member rather than a
    patched dependency, so its source is a local path; every other
    first-party package must come from the candidate repository (or from
    crates.io when *expect_candidate* is false).

    Returns
    -------
    list[str]
        Source mismatches; empty when every package matches.
    """
    problems: list[str] = []
    for package in graph.packages.values():
        if package.name == "cargo-bdd":
            problems.extend(_member_problems(package, inputs.archives))
            continue
        subset = (
            {package.name: inputs.archives[package.name]}
            if package.name in inputs.archives
            else {}
        )
        problems.extend(
            source_problems(
                CargoGraph(
                    root=package.identity,
                    packages={package.identity: package},
                    nodes={},
                ),
                subset,
                inputs.repository,
                expect_candidate=inputs.expect_candidate,
            )
        )
    return problems


def _member_problems(
    package: ResolvedPackage, archives: cabc.Mapping[str, ArchiveRecord]
) -> list[str]:
    """Return source and version problems for the unpacked CLI member."""
    if package.source is not None:
        return [
            (
                f"cargo-bdd {package.version} resolved from {package.source}, "
                "not as the unpacked workspace member"
            )
        ]
    archive = archives.get("cargo-bdd")
    if archive is not None and package.version != archive.version:
        return [
            (
                f"cargo-bdd member is version {package.version}; "
                f"the qualified archive is {archive.version}"
            )
        ]
    return []


def _cli_graph_problems(graph: CargoGraph, inputs: GraphInputs) -> list[str]:
    """Return source, version and required-package problems for a CLI graph."""
    problems = _member_source_problems(graph, inputs)
    missing = [
        name for name in CLI_REQUIRED if not graph.active_paths(name, graph.root)
    ]
    if missing:
        problems.append(f"CLI graph misses required packages: {', '.join(missing)}")
    return problems


def judge_cli_graph(
    graph: CargoGraph, case: Case, mode: Mode, inputs: GraphInputs
) -> tuple[RunResult, Evidence]:
    """Judge the CLI member *graph* and return its result and evidence.

    Parameters
    ----------
    graph:
        The resolved CLI graph.
    case:
        The CLI matrix case.
    mode:
        Resolver mode that produced *graph*.
    inputs:
        Source, digest and control context for the verdict.

    Returns
    -------
    tuple[RunResult, Evidence]
        The graph verdict and the evidence attached to it.
    """
    spec = RunSpec(case=case, mode=mode)
    evidence = Evidence(
        packages=active_packages(graph, graph.root),
        digest=inputs.digest,
        graph=graph_evidence(graph),
    )
    problems = _cli_graph_problems(graph, inputs)
    if problems:
        return failed(spec, "graph", "; ".join(problems), evidence), evidence
    offenders = too_new_active(graph, case.floor, graph.root)
    if offenders:
        return (
            failed(
                spec,
                "graph",
                f"active CLI packages declare a floor above {case.floor}: "
                f"{offender_chains(offenders)}",
                dc.replace(evidence, offenders=tuple(offenders)),
            ),
            evidence,
        )
    return passed(spec, evidence, stage="graph-only"), evidence
