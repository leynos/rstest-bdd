"""Admission requires complete, current evidence in the qualification report.

A passing verdict that stopped at the graph stage, a missing resolver-3 control
record, a diagnostic control that failed (which must not govern admission), and
a report produced by another Cargo binary are each judged here.
"""

import json
import typing as typ

import pytest
from release_admission_gate import AdmissionContext, publish_candidate
from release_admit import Admission, AdmissionExpectations, check_admission
from release_candidate_support import release_candidate_dir
from release_cases import case_features, required_cases
from release_command import ReleaseGateError
from release_inventory import CandidateSet, inspect_package_dir
from release_publish import Publisher
from release_result import RunResult

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

TOOLCHAINS = {
    "1.88": "rustc 1.88.0 (6b00bc388 2025-06-23)",
    "1.89": "rustc 1.89.0 (29483883e 2025-08-04)",
    "1.100": "rustc 1.100.0 (0ef1bc386 2026-11-09)",
}
CARGO_VERSIONS = {
    "1.88": "cargo 1.88.0 (729d660f5 2025-06-23)",
    "1.89": "cargo 1.89.0 (e275c1e22 2025-08-04)",
    "1.100": "cargo 1.100.0 (3acc79c0c 2026-11-05)",
}
TARGET = "x86_64-unknown-linux-gnu"
REVISION = "abc123"
FAKE_TOKEN = "not-a-real-token"  # ruff: ignore[hardcoded-password-string] - fake test value


def _result(case_name: str, mode: str, policy: str, floor: str) -> dict[str, object]:
    """Return a passing result document for one case and mode."""
    return RunResult(
        case=case_name,
        mode=mode,
        policy=policy,
        floor=floor,
        status="pass",
    ).to_json()


def _control_result(case_name: str, floor: str) -> dict[str, object]:
    """Return the graph-only resolver-3 control document."""
    result = _result(case_name, "3", "fallback", floor)
    result["stage"] = "graph-only"
    return result


def _report(candidate: CandidateSet) -> dict[str, object]:
    """Return a passing report document for *candidate*."""
    cases = [
        {
            "name": case.name,
            "floor": case.floor,
            "features": list(case_features(case)),
            "verdict": _result(case.name, "2", "allow", case.floor),
            "control": _control_result(case.name, case.floor),
        }
        for case in required_cases()
    ]
    return {
        "schema_version": 1,
        "source_revision": REVISION,
        "target": TARGET,
        "release_version": candidate.release_version,
        "toolchains": dict(TOOLCHAINS),
        "cargo_versions": dict(CARGO_VERSIONS),
        "archives": [archive.to_json() for archive in candidate.archives],
        "cases": cases,
        "verdict": "pass",
    }


def _candidate(tmp_path: Path) -> CandidateSet:
    """Return a complete synthetic candidate."""
    package_dir = release_candidate_dir(tmp_path / "repo", tmp_path / "package")
    return inspect_package_dir(tmp_path / "repo", package_dir)


def _admit(report: dict[str, object], candidate: CandidateSet) -> Admission:
    """Check *report* against *candidate* with the expected headers."""
    return check_admission(
        report,
        candidate,
        AdmissionExpectations(
            expected_revision=REVISION,
            expected_target=TARGET,
            toolchains=TOOLCHAINS,
            cargo_versions=CARGO_VERSIONS,
        ),
    )


def _cases(report: dict[str, object]) -> list[dict[str, object]]:
    """Return the report's case records."""
    return typ.cast("list[dict[str, object]]", report["cases"])


def test_refuses_passing_verdict_at_incomplete_stage(tmp_path: Path) -> None:
    """A passing verdict labelled with a graph stage lacks build evidence."""
    candidate = _candidate(tmp_path)
    report = _report(candidate)
    typ.cast("dict[str, object]", _cases(report)[0]["verdict"])["stage"] = "graph"

    admission = _admit(report, candidate)

    assert not admission.admitted, "an incomplete success stage must refuse"
    assert any("stage 'graph'" in p for p in admission.problems), admission.problems


def test_refuses_missing_resolver3_control(tmp_path: Path) -> None:
    """A required case without its resolver-3 control record is incomplete."""
    candidate = _candidate(tmp_path)
    report = _report(candidate)
    _cases(report)[0]["control"] = None

    admission = _admit(report, candidate)

    assert not admission.admitted, "a missing control record must refuse"
    assert any("control record is missing" in p for p in admission.problems), (
        admission.problems
    )


def test_control_verdict_does_not_govern_admission(tmp_path: Path) -> None:
    """A failed diagnostic control does not reject a passing resolver-2 verdict."""
    candidate = _candidate(tmp_path)
    report = _report(candidate)
    typ.cast("dict[str, object]", _cases(report)[0]["control"])["status"] = "fail"

    admission = _admit(report, candidate)

    assert admission.admitted, admission.problems


def test_refuses_wrong_cargo_version(tmp_path: Path) -> None:
    """A report produced by a different Cargo is not evidence for the floor."""
    candidate = _candidate(tmp_path)
    report = _report(candidate)
    typ.cast("dict[str, object]", report["cargo_versions"])["1.88"] = (
        "cargo 1.89.0 (000000000 2025-01-01)"
    )

    admission = _admit(report, candidate)

    assert not admission.admitted, "the wrong Cargo must refuse"
    assert any("cargo 1.88" in p for p in admission.problems), admission.problems


def test_incomplete_evidence_cannot_reach_upload(tmp_path: Path) -> None:
    """Incomplete evidence blocks before any upload transport is contacted."""
    candidate = _candidate(tmp_path)
    report = _report(candidate)
    typ.cast("dict[str, object]", _cases(report)[0]["verdict"])["stage"] = "graph"
    report_path = tmp_path / "report.json"
    report_path.write_text(json.dumps(report), encoding="utf-8")
    attempts: list[str] = []

    def _transport(
        url: str, body: bytes, headers: cabc.Mapping[str, str]
    ) -> tuple[int, bytes]:
        """Record any upload attempt."""
        attempts.append(url)
        return 200, b"{}"

    def _lookup(name: str, version: str, base: str) -> dict[str, object] | None:
        """Report every version as absent from the index."""
        return None

    publisher = Publisher(transport=_transport, lookup=_lookup, token=FAKE_TOKEN)
    with pytest.raises(ReleaseGateError, match="admission refused"):
        publish_candidate(
            candidate,
            publisher,
            AdmissionContext(
                report_path=report_path,
                revision=REVISION,
                target=TARGET,
                toolchains=TOOLCHAINS,
                cargo_versions=CARGO_VERSIONS,
            ),
        )

    assert not attempts, f"no upload may be attempted: {attempts}"
