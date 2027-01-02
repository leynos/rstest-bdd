"""Admission binds release authority to the evidence actually produced.

These tests build a passing report for a synthetic candidate, then alter one
thing at a time — a digest, the revision, the target, a toolchain, a feature
selection, the matrix — and require admission to refuse. The final test drives
the guarded publisher against a fake upload transport and asserts the refused
candidate never reaches it.
"""

import collections.abc as cabc  # ruff: ignore[typing-only-standard-library-import] - runtime annotation use
import json
import typing as typ

import pytest
from release_admission_gate import AdmissionContext, publish_candidate
from release_admit import Admission, AdmissionExpectations, check_admission
from release_candidate_support import (
    CrateOptions,
    ManifestSpec,
    release_candidate_dir,
    write_crate,
)
from release_cases import case_features, required_cases
from release_command import ReleaseGateError
from release_inventory import CandidateSet, inspect_package_dir
from release_publish import Publisher
from release_result import CaseExecution, RunResult

if typ.TYPE_CHECKING:
    from pathlib import Path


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


def _report_for(
    candidate: CandidateSet, *, revision: str = "abc123"
) -> dict[str, object]:
    """Return the passing report document for *candidate*."""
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
        "source_revision": revision,
        "target": "x86_64-unknown-linux-gnu",
        "release_version": candidate.release_version,
        "toolchains": {
            "1.88": "rustc 1.88.0 (6b00bc388 2025-06-23)",
            "1.89": "rustc 1.89.0 (29483883e 2025-08-04)",
            "1.100": "rustc 1.100.0 (0ef1bc386 2026-11-09)",
        },
        "cargo_versions": {
            "1.88": "cargo 1.88.0 (729d660f5 2025-06-23)",
            "1.89": "cargo 1.89.0 (e275c1e22 2025-08-04)",
            "1.100": "cargo 1.100.0 (3acc79c0c 2026-11-05)",
        },
        "archives": [archive.to_json() for archive in candidate.archives],
        "cases": cases,
        "verdict": "pass",
    }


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


def test_admits_a_complete_fresh_report(tmp_path: Path) -> None:
    """A report covering every required case and digest is admitted."""
    candidate = _candidate(tmp_path)

    admission = _admit(_report_for(candidate), candidate)

    assert admission.admitted, admission.problems


def _mutation(entry: dict[str, object]) -> None:
    """Apply the default graph-only mutation to a verdict record."""
    entry["stage"] = "graph-only"


def _refusal_for_verdict(
    tmp_path: Path,
    mutation: cabc.Callable[[dict[str, object]], None] = _mutation,
) -> Admission:
    """Alter the first case verdict with *mutation* and return the admission."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    cases = typ.cast("list[dict[str, object]]", report["cases"])
    verdict = typ.cast("dict[str, object]", cases[0]["verdict"])
    mutation(verdict)
    return _admit(report, candidate)


def test_refuses_graph_only_evidence(tmp_path: Path) -> None:
    """A graph-only rehearsal cannot certify a compiling release."""
    admission = _refusal_for_verdict(tmp_path)

    assert not admission.admitted, "graph-only evidence must refuse"
    assert any("graph-only" in p for p in admission.problems), admission.problems


def test_refuses_missing_required_case(tmp_path: Path) -> None:
    """A required case with no recorded result blocks admission."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    report["cases"] = [
        case
        for case in typ.cast("list[dict[str, object]]", report["cases"])
        if case["name"] != "gpui-adapter"
    ]

    admission = _admit(report, candidate)

    assert not admission.admitted, "a missing required case must refuse"
    assert any("gpui-adapter" in p for p in admission.problems), admission.problems


def _fail_verdict(entry: dict[str, object]) -> None:
    """Record a failed resolver-2 verdict at the graph stage."""
    entry["status"] = "fail"
    entry["stage"] = "graph"


def test_refuses_fallback_only_pass(tmp_path: Path) -> None:
    """A resolver-3 control pass does not substitute for the resolver-2 verdict."""
    admission = _refusal_for_verdict(tmp_path, _fail_verdict)

    assert not admission.admitted, "a failed resolver-2 verdict must refuse"


def _resolver3_verdict(entry: dict[str, object]) -> None:
    """Record resolver-3 fallback evidence in the verdict slot."""
    entry["mode"] = "3"
    entry["policy"] = "fallback"


def test_refuses_control_recorded_as_verdict(tmp_path: Path) -> None:
    """Evidence produced by resolver 3 is not the resolver-2 verdict."""
    admission = _refusal_for_verdict(tmp_path, _resolver3_verdict)

    assert not admission.admitted, "resolver-3 evidence must not be admitted"
    assert any("resolver 2" in p for p in admission.problems), admission.problems


def test_refuses_altered_archive(tmp_path: Path) -> None:
    """An archive whose bytes changed after qualification blocks admission."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    write_crate(
        candidate.package_dir,
        ManifestSpec("rstest-bdd"),
        options=CrateOptions(
            dependencies={"rstest-bdd-patterns": '{ version = "0.7.0" }'}
        ),
    )

    admission = _admit(report, candidate)

    assert not admission.admitted, "a changed digest must refuse"
    assert any("rstest-bdd" in p and "digest" in p for p in admission.problems), (
        admission.problems
    )


def test_refuses_stale_revision(tmp_path: Path) -> None:
    """A report produced from another revision is stale."""
    candidate = _candidate(tmp_path)

    admission = _admit(_report_for(candidate, revision="def456"), candidate)

    assert not admission.admitted, "a stale revision must refuse"
    assert any("source_revision" in p for p in admission.problems), admission.problems


def test_refuses_wrong_target(tmp_path: Path) -> None:
    """A report produced for another target is not evidence for this host."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    report["target"] = "aarch64-unknown-linux-gnu"

    admission = _admit(report, candidate)

    assert not admission.admitted, "the wrong target must refuse"


def test_refuses_wrong_compiler(tmp_path: Path) -> None:
    """A report produced by a different compiler is not evidence for the floor."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    typ.cast("dict[str, object]", report["toolchains"])["1.88"] = (
        "rustc 1.90.0 (000000000 2025-01-01)"
    )

    admission = _admit(report, candidate)

    assert not admission.admitted, "the wrong compiler must refuse"
    assert any("toolchain 1.88" in p for p in admission.problems), admission.problems


def test_refuses_wrong_feature_matrix(tmp_path: Path) -> None:
    """A case recorded with another feature selection is not the required case."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    cases = typ.cast("list[dict[str, object]]", report["cases"])
    cases[0]["features"] = ["rstest-bdd:test-support"]

    admission = _admit(report, candidate)

    assert not admission.admitted, "a different feature matrix must refuse"
    assert any("features" in p for p in admission.problems), admission.problems


def test_refuses_case_run_at_wrong_floor(tmp_path: Path) -> None:
    """A library case run at the CLI floor does not qualify the library floor."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    cases = typ.cast("list[dict[str, object]]", report["cases"])
    verdict = typ.cast("dict[str, object]", cases[0]["verdict"])
    verdict["floor"] = "1.89"

    admission = _admit(report, candidate)

    assert not admission.admitted, "a wrong toolchain floor must refuse"


def test_refused_candidate_reaches_no_upload_transport(tmp_path: Path) -> None:
    """A refused candidate is never sent to the upload transport."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    typ.cast("list[dict[str, object]]", report["cases"])[0]["verdict"] = _result(
        "library-scenario", "2", "allow", "1.88"
    ) | {"status": "fail"}
    report_path = tmp_path / "report.json"
    report_path.write_text(json.dumps(report), encoding="utf-8")
    attempts: list[str] = []

    def _transport(
        url: str, body: bytes, headers: cabc.Mapping[str, str]
    ) -> tuple[int, bytes]:
        """Record any upload attempt and answer as a registry would."""
        attempts.append(url)
        return 200, b"{}"

    def _lookup(name: str, version: str, base: str) -> dict[str, object] | None:
        """Report that the version is absent from the fake index."""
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
            ),
        )

    assert not attempts, f"no upload may be attempted: {attempts}"


def test_refuses_candidate_stamped_with_another_revision(tmp_path: Path) -> None:
    """Archives packaged from another commit are refused even with a matching report."""
    candidate = _candidate(tmp_path)
    (candidate.package_dir / ".source-revision").write_text(
        "oldrev\n", encoding="utf-8"
    )
    stamped = inspect_package_dir(tmp_path / "repo", candidate.package_dir)

    admission = _admit(_report_for(candidate), stamped)

    assert not admission.admitted, "a stale provenance stamp must refuse"
    assert any("packaged from" in p for p in admission.problems), admission.problems


def test_admission_accepts_dict_report_api(tmp_path: Path) -> None:
    """``check_admission`` accepts a report mapping directly."""
    candidate = _candidate(tmp_path)
    admission = check_admission(
        _report_for(candidate),
        candidate,
        AdmissionExpectations(
            expected_revision=REVISION,
            expected_target=TARGET,
            toolchains=TOOLCHAINS,
            cargo_versions=CARGO_VERSIONS,
        ),
    )
    assert not admission.problems, "a valid report has no problems"


def _execution(case_name: str, floor: str) -> CaseExecution:
    """Return a passing execution record for *case_name*."""
    verdict = RunResult(
        case=case_name,
        mode="2",
        policy="allow",
        floor=floor,
        status="pass",
    )
    return CaseExecution(verdict=verdict)


def test_feature_strings_are_stable_for_admission(tmp_path: Path) -> None:
    """The feature strings recorded in a report match case_features."""
    candidate = _candidate(tmp_path)
    report = _report_for(candidate)
    cases = typ.cast("list[dict[str, object]]", report["cases"])
    for case, record in zip(required_cases(), cases, strict=True):
        assert record["features"] == case_features(case), record["name"]
    verdict = _execution("library-scenario", "1.88").verdict
    assert verdict.status == "pass", verdict.status


def _cases_by_name(report: cabc.Mapping[str, object]) -> dict[str, dict[str, object]]:
    """Index report cases by name."""
    return {
        str(entry["name"]): entry
        for entry in typ.cast("list[dict[str, object]]", report["cases"])
    }
