"""Decide whether a qualification report admits the candidate for upload.

Admission binds release authority to the evidence actually produced. Before any
credential is read or any byte uploaded, this module compares the candidate
archives on disk with the report's recorded digests and the report's source
revision, target, rustc and Cargo toolchains and required case matrix. A
missing result, a failed resolver-2 verdict, a passing verdict that stopped at
the graph stage without compiling, a missing resolver-3 control record for a
floor that supports resolver 3, or an archive whose bytes changed since
qualification all block admission. The control's own verdict is diagnostic and
does not govern admission.
"""

import dataclasses as dc
import typing as typ

from release_archives import archive_digest
from release_cases import case_features, required_cases
from release_command import ReleaseGateError
from release_report import load_report
from release_support import supports_resolver3

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    from release_inventory import CandidateSet


@dc.dataclass(frozen=True, slots=True)
class AdmissionExpectations:
    """What the admission check expects the report to match.

    Attributes
    ----------
    expected_revision:
        Source revision the release must come from.
    expected_target:
        Target triple the report must record.
    toolchains:
        Rust compiler versions the report must record, keyed by floor.
    cargo_versions:
        Cargo versions the report must record, keyed by floor.
    """

    expected_revision: str | None = None
    expected_target: str | None = None
    toolchains: cabc.Mapping[str, str] | None = None
    cargo_versions: cabc.Mapping[str, str] | None = None


@dc.dataclass(frozen=True, slots=True)
class Admission:
    """The result of checking a report against candidate archives.

    Attributes
    ----------
    admitted:
        Whether upload may proceed.
    problems:
        Every reason admission was refused; empty when admitted.
    """

    admitted: bool
    problems: tuple[str, ...]

    def require(self) -> None:
        """Raise :class:`ReleaseGateError` when admission refused."""
        if not self.admitted:
            message = "candidate admission refused:\n" + "\n".join(self.problems)
            raise ReleaseGateError(message)


def _name_keyed(
    entries: object,
) -> dict[str, dict[str, object]]:
    """Return named dictionary entries keyed by name from *entries*."""
    named: dict[str, dict[str, object]] = {}
    if isinstance(entries, list):
        for entry in entries:
            named.update(_single_named(entry))
    return named


def _single_named(entry: object) -> dict[str, dict[str, object]]:
    """Return ``{name: entry}`` for a named dictionary record, else empty."""
    if not isinstance(entry, dict):
        return {}
    name = entry.get("name")
    if not isinstance(name, str):
        return {}
    return {name: entry}


def _recorded_digests(report: cabc.Mapping[str, object]) -> dict[str, str]:
    """Return archive digests keyed by package name from *report*."""
    return {
        name: _digest_text(entry)
        for name, entry in _name_keyed(report.get("archives")).items()
    }


def _digest_text(entry: cabc.Mapping[str, object]) -> str:
    """Return the recorded sha256 text for one archive entry."""
    sha = entry.get("sha256")
    return sha if isinstance(sha, str) else ""


def _case_entries(report: cabc.Mapping[str, object]) -> dict[str, dict[str, object]]:
    """Return case records keyed by name from *report*."""
    return _name_keyed(report.get("cases"))


def _check_features(
    name: str, case: cabc.Mapping[str, object], features: cabc.Sequence[str]
) -> list[str]:
    """Return a problem when the recorded feature selection differs."""
    recorded = case.get("features")
    if isinstance(recorded, list) and sorted(map(str, recorded)) == sorted(features):
        return []
    problem = (
        f"{name}: recorded features {recorded!r} are not the required"
        f" selection {list(features)!r}"
    )
    return [problem]


def _check_verdict(name: str, case: cabc.Mapping[str, object], floor: str) -> list[str]:
    """Return problems with the resolver-2 verdict and resolver-3 control."""
    problems: list[str] = []
    verdict = case.get("verdict")
    if not isinstance(verdict, dict):
        return [f"{name}: verdict is missing"]
    if case.get("floor") != floor:
        problems.append(
            f"{name}: recorded floor {case.get('floor')!r} is not {floor!r}"
        )
    if verdict.get("floor") != floor:
        problems.append(
            f"{name}: verdict ran at floor {verdict.get('floor')!r}, not {floor!r}"
        )
    status = verdict.get("status")
    stage = verdict.get("stage")
    if status != "pass":
        problems.append(
            f"{name}: resolver-2 verdict is {status!r}"
            + (f" at stage {stage!r}" if isinstance(stage, str) else "")
        )
    elif stage == "graph-only":
        problems.append(
            f"{name}: graph-only evidence cannot certify a compiling release"
        )
    elif stage is not None:
        problems.append(
            f"{name}: passing verdict stopped at stage {stage!r}; "
            "compiled build evidence is required"
        )
    if not _is_resolver(verdict, "2", "allow"):
        problems.append(
            f"{name}: verdict was not produced by resolver 2 with allow "
            f"(mode={verdict.get('mode')!r}, policy={verdict.get('policy')!r})"
        )
    problems.extend(_control_problems(name, case, floor))
    return problems


def _control_problems(
    name: str, case: cabc.Mapping[str, object], floor: str
) -> list[str]:
    """Return problems with the resolver-3 control record."""
    control = case.get("control")
    if not isinstance(control, dict):
        if supports_resolver3(floor):
            return [f"{name}: resolver-3 control record is missing"]
        return []
    problems: list[str] = []
    if not _is_resolver(control, "3", "fallback"):
        problems.append(
            f"{name}: control is not resolver 3 fallback "
            f"(mode={control.get('mode')!r}, policy={control.get('policy')!r})"
        )
    elif control.get("floor") != floor:
        problems.append(
            f"{name}: control ran at floor {control.get('floor')!r}, not {floor!r}"
        )
    return problems


def _is_resolver(record: cabc.Mapping[str, object], resolver: str, policy: str) -> bool:
    """Return whether *record* was produced by *resolver* with *policy*."""
    return record.get("mode") == resolver and record.get("policy") == policy


def _check_digests(
    report: cabc.Mapping[str, object], candidate: CandidateSet
) -> list[str]:
    """Return problems with the report's archived digests."""
    problems: list[str] = []
    recorded = _recorded_digests(report)
    for archive in candidate.archives:
        actual = archive_digest(archive.path)
        if archive.name not in recorded:
            problems.append(f"{archive.name}: no digest recorded in the report")
        elif recorded[archive.name] != actual:
            problems.append(
                f"{archive.name}: archive digest {actual} differs from the "
                f"qualified digest {recorded[archive.name]}"
            )
    extra = sorted(set(recorded) - {a.name for a in candidate.archives})
    if extra:
        problems.append(
            f"report records archives not in the candidate: {', '.join(extra)}"
        )
    return problems


def _check_toolchains(
    report: cabc.Mapping[str, object], expected: cabc.Mapping[str, str]
) -> list[str]:
    """Return problems with the report's recorded compiler versions."""
    recorded = report.get("toolchains")
    if not isinstance(recorded, dict):
        return ["report records no toolchain versions"]
    return _version_problems(recorded, expected, "toolchain")


def _version_problems(
    recorded: cabc.Mapping[str, object],
    expected: cabc.Mapping[str, str],
    label: str,
) -> list[str]:
    """Return mismatches between *recorded* and *expected* version text."""
    problems: list[str] = []
    for version, wanted in expected.items():
        got = recorded.get(version)
        if got != wanted:
            problems.append(
                f"{label} {version}: report records {got!r}, expected {wanted!r}"
            )
    return problems


def _check_cargo_versions(
    report: cabc.Mapping[str, object], expected: cabc.Mapping[str, str]
) -> list[str]:
    """Return problems with the report's recorded Cargo versions."""
    recorded = report.get("cargo_versions")
    if not isinstance(recorded, dict):
        return ["report records no Cargo versions"]
    return _version_problems(recorded, expected, "cargo")


def _stamp_problems(
    candidate: CandidateSet, expected_revision: str | None
) -> list[str]:
    """Return a problem when the candidate stamp names another revision."""
    stamped = candidate.source_revision
    if expected_revision is None or stamped is None:
        return []
    if stamped == expected_revision:
        return []
    return [
        (
            f"candidate archives were packaged from {stamped!r}, not the release "
            f"revision {expected_revision!r}"
        )
    ]


def _check_report_header(
    report: cabc.Mapping[str, object],
    candidate: CandidateSet,
    expectations: AdmissionExpectations,
) -> list[str]:
    """Return problems with the report header, version and archives."""
    problems: list[str] = []
    if report.get("schema_version") != 1:
        problems.append(
            f"report schema_version is {report.get('schema_version')!r}, expected 1"
        )
    if (
        expectations.expected_revision is not None
        and report.get("source_revision") != expectations.expected_revision
    ):
        problems.append(
            f"report source_revision {report.get('source_revision')!r} is not "
            f"the candidate revision {expectations.expected_revision!r}"
        )
    if (
        expectations.expected_target is not None
        and report.get("target") != expectations.expected_target
    ):
        problems.append(
            f"report target {report.get('target')!r} is not "
            f"{expectations.expected_target!r}"
        )
    if report.get("verdict") != "pass":
        problems.append(f"report verdict is {report.get('verdict')!r}, expected 'pass'")
    problems.extend(_stamp_problems(candidate, expectations.expected_revision))
    if report.get("release_version") != candidate.release_version:
        problems.append(
            f"report release_version {report.get('release_version')!r} is not "
            f"{candidate.release_version!r}"
        )
    problems.extend(_check_digests(report, candidate))
    return problems


def _check_matrix(report: cabc.Mapping[str, object]) -> list[str]:
    """Return problems with the required case matrix recorded in *report*."""
    problems: list[str] = []
    cases = _case_entries(report)
    for case in required_cases():
        record = cases.get(case.name)
        if record is None:
            problems.append(f"{case.name}: required case has no recorded result")
            continue
        features = tuple(case_features(case))
        problems.extend(_check_features(case.name, record, features))
        problems.extend(_check_verdict(case.name, record, case.floor))
    return problems


def check_admission(
    report: cabc.Mapping[str, object],
    candidate: CandidateSet,
    expectations: AdmissionExpectations | None = None,
) -> Admission:
    """Return whether *report* admits *candidate* for upload.

    Parameters
    ----------
    report:
        The parsed qualification report.
    candidate:
        The candidate archives that would be uploaded, freshly inspected.
    expectations:
        Revision, target and toolchains the report must record.

    Returns
    -------
    Admission
        Whether upload may proceed, with every problem found.
    """
    expected = expectations or AdmissionExpectations()
    problems = _check_report_header(report, candidate, expected)
    problems.extend(_check_matrix(report))
    if expected.toolchains:
        problems.extend(_check_toolchains(report, expected.toolchains))
    if expected.cargo_versions:
        problems.extend(_check_cargo_versions(report, expected.cargo_versions))
    return Admission(admitted=not problems, problems=tuple(problems))


def admit_report_file(
    report_path: Path,
    candidate: CandidateSet,
    expectations: AdmissionExpectations | None = None,
) -> Admission:
    """Load *report_path* and check it against *candidate*."""
    report = load_report(report_path)
    return check_admission(report, candidate, expectations)
