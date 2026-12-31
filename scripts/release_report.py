"""Build, write and read the qualification report.

The report is the evidence admission binds to. It records the source
revision, the target and the exact compiler versions used, every candidate
archive with its SHA-256, each case's feature set and active dependency graph,
and the verdict of the resolver-2 run beside its resolver-3 control. It is
written next to the retained candidate and never reused as a future
resolution input: consumers are fresh and keep their generated lockfiles only
for diagnostics.
"""

import dataclasses as dc
import json
import typing as typ

from release_cases import case_features, required_cases
from release_command import ReleaseGateError, run_command

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_inventory import CandidateSet
    from release_result import CaseExecution, RunResult

#: Schema version of the report document.
SCHEMA_VERSION = 1


@dc.dataclass(frozen=True, slots=True)
class CaseRecord:
    """One case's evidence in the report.

    Attributes
    ----------
    name:
        Case identifier from the matrix.
    floor:
        Consumer's declared floor and toolchain version.
    features:
        Enabled feature selections rendered as strings.
    verdict:
        The resolver-2 verdict result.
    control:
        The resolver-3 control result, if the floor supports it.
    """

    name: str
    floor: str
    features: tuple[str, ...]
    verdict: RunResult
    control: RunResult | None

    @property
    def passed(self) -> bool:
        """Whether the resolver-2 verdict passed."""
        return self.verdict.status == "pass"

    def to_json(self) -> dict[str, object]:
        """Return a JSON-compatible record."""
        return {
            "name": self.name,
            "floor": self.floor,
            "features": list(self.features),
            "verdict": self.verdict.to_json(),
            "control": self.control.to_json() if self.control else None,
        }


@dc.dataclass(frozen=True, slots=True)
class QualificationReport:
    """The evidence one qualification run produced.

    Attributes
    ----------
    source_revision:
        Git commit the candidate was packaged from.
    target:
        Target triple the consumers were built for.
    rustc_versions:
        Mapping of toolchain to ``rustc --version`` text.
    candidate:
        Inspected candidate archives.
    cases:
        One record per case, in matrix order.
    """

    source_revision: str
    target: str
    rustc_versions: tuple[tuple[str, str], ...]
    candidate: CandidateSet
    cases: tuple[CaseRecord, ...]

    @property
    def passed(self) -> bool:
        """Whether every required case passed its resolver-2 verdict."""
        required = {case.name for case in required_cases()}
        present = {record.name for record in self.cases}
        if required - present:
            return False
        return all(record.passed for record in self.cases if record.name in required)

    def to_json(self) -> dict[str, object]:
        """Return the JSON document stored beside the candidate."""
        return {
            "schema_version": SCHEMA_VERSION,
            "source_revision": self.source_revision,
            "target": self.target,
            "release_version": self.candidate.release_version,
            "toolchains": dict(self.rustc_versions),
            "archives": [archive.to_json() for archive in self.candidate.archives],
            "cases": [case.to_json() for case in self.cases],
            "verdict": "pass" if self.passed else "fail",
        }


def source_revision(repository: Path) -> str:
    """Return the Git commit the working tree is at.

    Parameters
    ----------
    repository:
        Repository root.

    Returns
    -------
    str
        Full commit hash.
    """
    outcome = run_command(["git", "rev-parse", "HEAD"], cwd=repository, timeout=60)
    outcome.require("git rev-parse HEAD")
    return outcome.stdout.strip()


@dc.dataclass(frozen=True, slots=True)
class ReportHeader:
    """The run identity recorded beside the case results.

    Attributes
    ----------
    revision:
        Source revision the candidate came from.
    target:
        Target triple.
    rustc_versions:
        Compiler version text keyed by toolchain.
    """

    revision: str
    target: str
    rustc_versions: cabc.Mapping[str, str]


def build_report(
    candidate: CandidateSet,
    executions: cabc.Mapping[str, CaseExecution],
    header: ReportHeader,
) -> QualificationReport:
    """Assemble a report from the candidate, case results and run header.

    Parameters
    ----------
    candidate:
        The inspected candidate archives.
    executions:
        Case results keyed by case name.
    header:
        Revision, target and compiler versions of the run.

    Returns
    -------
    QualificationReport
        The report document.
    """
    cases = tuple(
        CaseRecord(
            name=case.name,
            floor=case.floor,
            features=tuple(case_features(case)),
            verdict=executions[case.name].verdict,
            control=executions[case.name].control,
        )
        for case in required_cases()
        if case.name in executions
    )
    return QualificationReport(
        source_revision=header.revision,
        target=header.target,
        rustc_versions=tuple(sorted(header.rustc_versions.items())),
        candidate=candidate,
        cases=cases,
    )


def write_report(path: Path, report: QualificationReport) -> None:
    """Write *report* as JSON to *path*, creating parents as needed."""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        json.dumps(report.to_json(), indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def load_report(path: Path) -> dict[str, object]:
    """Read a report document from *path*.

    Parameters
    ----------
    path:
        Report path.

    Returns
    -------
    dict[str, object]
        The parsed document.

    Raises
    ------
    ReleaseGateError
        If the file is absent, unreadable or not a JSON object.
    """
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        message = f"cannot read qualification report {path}: {error}"
        raise ReleaseGateError(message) from error
    if not isinstance(raw, dict):
        message = f"qualification report {path} is not a JSON object"
        raise ReleaseGateError(message)
    return typ.cast("dict[str, object]", raw)
