"""Stand-in coverage for the pinned-tool Verus proof runner."""

import json
import sys
from pathlib import Path

import pytest
from verus_proof_command import GateRequest, RunnerError, resolve_prover_tools
from verus_proof_fixtures import minimal_registry, write_registry
from verus_proof_registry import RegistryError, VerusRegistry, load_registry
from verus_proof_runner import run_negative, run_positive, run_trust_audit

REPO_ROOT = Path(__file__).resolve().parents[2]

FAKE_PROVER_TOOLS = """\
import json
import os
import sys
import time

args = sys.argv[1:]
log = os.environ.get("FAKE_LOG")
if log:
    with open(log, "a", encoding="utf-8") as handle:
        handle.write(json.dumps(args) + "\\n")
sleep = float(os.environ.get("FAKE_SLEEP", "0"))
if sleep:
    time.sleep(sleep)
if args[:2] == ["verus", "run"]:
    proof_file = args[args.index("--proof-file") + 1]
    if os.environ.get("FAKE_VERIFY_NEGATIVE") == "1":
        raise SystemExit(0)
    if os.environ.get("FAKE_FAIL_POSITIVE") == "1" and "/negative/" not in proof_file:
        print("error: failure", file=sys.stderr)
        raise SystemExit(1)
    print("verification results:: 1 verified, 0 errors")
    raise SystemExit(1 if "/negative/" in proof_file else 0)
if args[:2] == ["verus", "analyse-log"]:
    if os.environ.get("FAKE_STDERR") == "1":
        print("warning: wrapper noise", file=sys.stderr)
    wrong = os.environ.get("FAKE_WRONG_REGION") == "1"
    expect = "--expect-failure" in args
    if expect:
        region = args[args.index("--expect-failure") + 1]
        path = region.rpartition(":")[0]
        report = {
            "schema_version": 1,
            "outcome": "errors",
            "run_mode": "full",
            "passed": not wrong,
            "reason": "the log reports 1 failing function",
            "failures": [
                {
                    "message": "assertion failed",
                    "path": path,
                    "line": 1,
                    "column": 1,
                }
            ],
            "expectation": {
                "path": path,
                "first_line": 1,
                "last_line": 2,
                "matched": not wrong,
            },
        }
        print(json.dumps(report))
        raise SystemExit(2 if wrong else 0)
    report = {
        "schema_version": 1,
        "outcome": "verified",
        "run_mode": "full",
        "passed": True,
        "reason": "the log reports 1 verified and no errors",
        "failures": [],
        "expectation": None,
    }
    print(json.dumps(report))
    raise SystemExit(0)
if args[:2] == ["audit", "trust"]:
    if os.environ.get("FAKE_STDERR") == "1":
        print("warning: wrapper noise", file=sys.stderr)
    count = int(os.environ.get("FAKE_TRUSTED_ITEMS", "0"))
    items = [
        {"item": "assume", "path": args[-1], "line": 1, "column": 1}
        for _ in range(count)
    ]
    report = {
        "schema_version": 1,
        "provers": ["verus"],
        "files_audited": 1,
        "items": items,
    }
    print(json.dumps(report))
    raise SystemExit(0)
raise SystemExit(3)
"""


def _fake_tools(tmp_path: Path, *env: str) -> tuple[str, ...]:
    """Return a Python stand-in command with optional environment prefixes."""
    script = tmp_path / "fake_prover_tools.py"
    if not script.exists():
        script.write_text(FAKE_PROVER_TOOLS, encoding="utf-8")
    return (*env, sys.executable, str(script))


def _read_calls(path: Path) -> list[list[str]]:
    """Read recorded fake argument vectors."""
    return [
        json.loads(line)
        for line in path.read_text(encoding="utf-8").splitlines()
        if line
    ]


def _request(
    root: Path,
    tmp_path: Path,
    *env: str,
    timeout: float = 10.0,
) -> GateRequest:
    """Build a gate request using the recording stand-in."""
    return GateRequest(
        root=root,
        prover_tools=_fake_tools(tmp_path, *env),
        run_dir=tmp_path / "evidence",
        timeout=timeout,
    )


def test_positive_runs_both_roots_and_retains_evidence(tmp_path: Path) -> None:
    """Both registered roots execute and leave per-root transcripts and reports."""
    log = tmp_path / "calls.jsonl"
    registry = load_registry(REPO_ROOT)
    evidence = run_positive(_request(REPO_ROOT, tmp_path, f"FAKE_LOG={log}"))
    calls = _read_calls(log)
    runs = [call for call in calls if call[:2] == ["verus", "run"]]
    analyses = [call for call in calls if call[:2] == ["verus", "analyse-log"]]
    assert [call[call.index("--proof-file") + 1] for call in runs] == list(
        registry.proof_roots
    ), f"positive runs drifted: {runs}"
    assert all("--no-install-missing" in call for call in runs), runs
    assert len(analyses) == len(registry.roots), f"analyses: {analyses}"
    for root in registry.roots:
        assert (evidence.directory / root.id / "positive.log").is_file(), (
            f"missing transcript for {root.id}"
        )
        assert (evidence.directory / root.id / "positive-analysis.json").is_file(), (
            f"missing analysis for {root.id}"
        )
    assert all(call[:2] == ["verus", "analyse-log"] for call in analyses), analyses


def _proof_files(calls: list[list[str]]) -> list[str]:
    """Return the proof-file argument of each recorded run."""
    return [call[call.index("--proof-file") + 1] for call in calls]


def _failure_regions(analyses: list[list[str]]) -> list[str]:
    """Return the expected failure region of each recorded analysis."""
    return [
        call[call.index("--expect-failure") + 1]
        for call in analyses
        if "--expect-failure" in call
    ]


def _assert_negative_evidence(evidence_dir: Path, registry: VerusRegistry) -> None:
    """Require a run log and analysis file for every registered control."""
    for root, control in registry.controls:
        base = evidence_dir / root.id / "negative" / control.id
        assert (base / "run.log").is_file(), f"missing run log for {control.id}"
        assert (base / "analysis.json").is_file(), f"missing analysis for {control.id}"


def test_negative_runs_every_control_at_its_region(tmp_path: Path) -> None:
    """Every registered control runs and is checked at its named region."""
    log = tmp_path / "calls.jsonl"
    registry = load_registry(REPO_ROOT)
    evidence = run_negative(_request(REPO_ROOT, tmp_path, f"FAKE_LOG={log}"))
    calls = _read_calls(log)
    runs = [call for call in calls if call[:2] == ["verus", "run"]]
    analyses = [call for call in calls if call[:2] == ["verus", "analyse-log"]]
    expected = [control.entry for _, control in registry.controls]
    assert _proof_files(runs) == expected, f"control runs drifted: {runs}"
    assert all("--no-install-missing" in call for call in runs), runs
    regions = [control.region for _, control in registry.controls]
    assert _failure_regions(analyses) == regions, f"regions drifted: {regions}"
    _assert_negative_evidence(evidence.directory, registry)


def test_wrong_region_control_failure_is_attributed(tmp_path: Path) -> None:
    """An analyser rejection outside the region does not pass the bad control."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(
        tmp_path,
        tmp_path,
        "FAKE_LOG=" + str(tmp_path / "calls.jsonl"),
        "FAKE_WRONG_REGION=1",
    )
    with pytest.raises(RunnerError, match=r"control N0.*n0_probe.rs:1-2"):
        run_negative(request)


def test_unexpectedly_verifying_control_is_refused(tmp_path: Path) -> None:
    """A control that exits zero is reported as unexpectedly verified."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(tmp_path, tmp_path, "FAKE_VERIFY_NEGATIVE=1")
    with pytest.raises(RunnerError, match="unexpectedly verified"):
        run_negative(request)


def test_negative_timeout_is_a_failure(tmp_path: Path) -> None:
    """A timed-out negative control cannot count as a successful failure."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(tmp_path, tmp_path, "FAKE_SLEEP=5", timeout=0.2)
    with pytest.raises(RunnerError, match="timed out"):
        run_negative(request)


def test_missing_prover_tools_is_a_failure(tmp_path: Path) -> None:
    """A missing prover-tools executable fails instead of verifying a control."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = GateRequest(
        root=tmp_path,
        prover_tools=(str(tmp_path / "missing-prover-tools"),),
        run_dir=tmp_path / "evidence",
        timeout=5.0,
    )
    with pytest.raises(RunnerError, match="could not start prover-tools"):
        run_negative(request)


def test_missing_control_file_fails_before_any_tool_runs(tmp_path: Path) -> None:
    """A registered control whose file is missing is refused by registry load."""
    document = minimal_registry(tmp_path)
    (tmp_path / "verus/demo/negative/main_n0.rs").unlink()
    write_registry(tmp_path, document)
    log = tmp_path / "calls.jsonl"
    request = _request(tmp_path, tmp_path, f"FAKE_LOG={log}")
    with pytest.raises(RegistryError, match="control N0 entry does not exist"):
        run_negative(request)
    assert not log.exists(), "registry failure must happen before invoking the tool"


def test_positive_failure_names_the_root(tmp_path: Path) -> None:
    """A failing positive run is attributed to its registered root."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(tmp_path, tmp_path, "FAKE_FAIL_POSITIVE=1")
    with pytest.raises(RunnerError, match=r"root demo \(verus/demo/main.rs\)"):
        run_positive(request)


def test_trust_audit_covers_every_registered_root_and_control(tmp_path: Path) -> None:
    """The audit invokes one report for every registered root and control."""
    log = tmp_path / "calls.jsonl"
    registry = load_registry(REPO_ROOT)
    evidence = run_trust_audit(_request(REPO_ROOT, tmp_path, f"FAKE_LOG={log}"))
    calls = _read_calls(log)
    audited = [call[-1] for call in calls if call[:2] == ["audit", "trust"]]
    expected = list(registry.proof_roots) + [
        control.entry for _, control in registry.controls
    ]
    assert audited == expected, f"audited targets drifted: {audited}"
    assert (evidence.directory / "summary.json").is_file(), "missing audit summary"


def test_trust_audit_fails_on_trusted_items(tmp_path: Path) -> None:
    """A trusted item in any registered file fails the audit by count."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(tmp_path, tmp_path, "FAKE_TRUSTED_ITEMS=2")
    with pytest.raises(RunnerError, match="2 trusted items"):
        run_trust_audit(request)


def test_resolve_prover_tools_rejects_empty_command() -> None:
    """An empty prover-tools token list is refused."""
    with pytest.raises(RunnerError, match="empty"):
        resolve_prover_tools([])


def test_structured_reports_ignore_tool_stderr(tmp_path: Path) -> None:
    """Wrapper stderr stays in transcripts without corrupting JSON parsing."""
    document = minimal_registry(tmp_path)
    write_registry(tmp_path, document)
    request = _request(tmp_path, tmp_path, "FAKE_STDERR=1")

    positive = run_positive(request)
    analysis = positive.directory / "demo/positive-analysis.json"
    assert "warning: wrapper noise" in analysis.read_text(encoding="utf-8"), analysis

    negative = run_negative(request)
    control_analysis = negative.directory / "demo/negative/N0/analysis.json"
    assert "warning: wrapper noise" in control_analysis.read_text(encoding="utf-8"), (
        control_analysis
    )

    audit = run_trust_audit(request)
    report = audit.directory / "verus__demo__main.rs.json"
    assert "warning: wrapper noise" in report.read_text(encoding="utf-8"), report
    assert (audit.directory / "summary.json").is_file(), "missing audit summary"
