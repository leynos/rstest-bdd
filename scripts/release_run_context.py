"""Shared inputs for running one release qualification case.

The runner and the CLI runner both need the same case, candidate, scratch
directory, scrubbed environment, candidate repository URL and build switch.
Grouping them in one record keeps the public runner signatures to one
parameter and lets the CLI runner unpack the same fields.
"""

import dataclasses as dc
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_archives import ArchiveRecord
    from release_cargo import Cargo
    from release_consumer import Case, Mode
    from release_inventory import CandidateSet


@dc.dataclass(frozen=True, slots=True)
class CaseContext:
    """Everything one case run needs beyond its own matrix definition.

    Attributes
    ----------
    case:
        The matrix case to run.
    candidate:
        The inspected candidate archives.
    scratch:
        Gate scratch directory.
    inherited:
        Gate environment to scrub.
    repository:
        Candidate Git repository URL.
    target:
        Host target triple used to filter target-specific dependencies.
    build:
        Whether to compile and run the canary, or stop after the graph
        verdict.
    """

    case: Case
    candidate: CandidateSet
    scratch: Path
    inherited: cabc.Mapping[str, str]
    repository: str
    target: str = ""
    build: bool = True

    def for_case(self, case: Case) -> CaseContext:
        """Return the same context with *case* substituted."""
        return dc.replace(self, case=case)


@dc.dataclass(frozen=True, slots=True)
class CanaryRun:
    """One library/adapter case resolving under one mode.

    Attributes
    ----------
    cargo:
        The floor Cargo bound to the isolated environment.
    context:
        The case run inputs.
    mode:
        Resolver mode to write and judge.
    directory:
        Consumer directory to create.
    archives:
        Candidate archives keyed by name.
    control:
        Whether this is the resolver-3 comparison.
    """

    cargo: Cargo
    context: CaseContext
    mode: Mode
    directory: Path
    archives: cabc.Mapping[str, ArchiveRecord]
    control: bool = False
