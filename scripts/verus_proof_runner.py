"""Run one Verus proof gate through the pinned prover-tools command.

The Make targets are thin dispatchers into this module. Each invocation gets a
fresh evidence directory inside the run directory and captures per-root
transcripts, analyser JSON and audit JSON there, so a failure names the root,
control or trust entry it belongs to. All children run through the shared
bounded process helper: a timeout terminates the process tree, a missing tool
is reported as a tool failure, and none of these is mistaken for a successful
negative control.
"""

import json
import typing as typ

from verus_proof_command import Evidence as Evidence
from verus_proof_command import (
    GateContext,
    GateRequest,
    announce,
    combined,
    fresh_directory,
    parse_json_object,
    require_completed,
    run_child,
    safe_report,
    write_evidence,
)
from verus_proof_command import RunnerError as RunnerError
from verus_proof_command import resolve_prover_tools as resolve_prover_tools
from verus_proof_registry import (
    ControlEntry,
    ProofRoot,
    VerusRegistry,
    load_registry,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

ANALYSIS_SCHEMA_VERSION: int = 1
AUDIT_SCHEMA_VERSION: int = 1

__all__ = [
    "ANALYSIS_SCHEMA_VERSION",
    "AUDIT_SCHEMA_VERSION",
    "Evidence",
    "RunnerError",
    "resolve_prover_tools",
    "run_negative",
    "run_positive",
    "run_trust_audit",
]


def _is_full_verified(report: dict[str, object]) -> bool:
    """Return whether an analyser report confirms a full verified run."""
    if report.get("schema_version") != ANALYSIS_SCHEMA_VERSION:
        return False
    if report.get("passed") is not True:
        return False
    if report.get("outcome") != "verified":
        return False
    return report.get("run_mode") == "full"


def _is_full_region_failure(report: dict[str, object]) -> bool:
    """Return whether a report confirms failure inside the expected region."""
    if report.get("schema_version") != ANALYSIS_SCHEMA_VERSION:
        return False
    if report.get("passed") is not True:
        return False
    if report.get("outcome") != "errors":
        return False
    if report.get("run_mode") != "full":
        return False
    expectation = report.get("expectation")
    if not isinstance(expectation, dict):
        return False
    return expectation.get("matched") is True


def _run_arguments(proof_file: str, flags: tuple[str, ...]) -> list[str]:
    """Build the pinned Verus run arguments for one proof file."""
    return [
        "verus",
        "run",
        "--repo-root",
        ".",
        "--z3",
        "pinned",
        "--no-install-missing",
        "--proof-file",
        proof_file,
        *flags,
    ]


def _analysis_arguments(transcript: Path, region: str | None) -> list[str]:
    """Build pinned analyser arguments for a transcript and optional region."""
    arguments = [
        "verus",
        "analyse-log",
        "--log",
        str(transcript),
        "--repo-root",
        ".",
        "--require-full",
    ]
    if region is not None:
        arguments.extend(("--expect-failure", region))
    arguments.extend(("--format", "json"))
    return arguments


def _run_positive_root(
    context: GateContext,
    entry: ProofRoot,
    evidence_dir: Path,
) -> list[Path]:
    """Verify one root and require a structured full-run pass."""
    label = f"root {entry.id} ({entry.proof_root})"
    completed = run_child(
        context,
        _run_arguments(entry.proof_root, context.verus_flags),
        label,
    )
    transcript = write_evidence(
        evidence_dir / entry.id / "positive.log", combined(completed)
    )
    require_completed(completed, label)
    analysis = run_child(
        context,
        _analysis_arguments(transcript, None),
        f"{label} analysis",
    )
    analysis_path = write_evidence(
        evidence_dir / entry.id / "positive-analysis.json", combined(analysis)
    )
    require_completed(analysis, f"{label} analysis")
    report = parse_json_object(analysis.stdout, f"{label} analysis")
    if not _is_full_verified(report):
        msg = f"{label}: analyser did not report a full verified pass: {report}"
        raise RunnerError(msg)
    announce(f"{label}: {report.get('reason', 'verified')}")
    return [transcript, analysis_path]


def _run_control(
    context: GateContext,
    entry: ProofRoot,
    control: ControlEntry,
    evidence_dir: Path,
) -> list[Path]:
    """Run one negative control and require its failure in the registered region."""
    label = f"root {entry.id} control {control.id} ({control.entry})"
    completed = run_child(
        context,
        _run_arguments(control.entry, context.verus_flags),
        label,
    )
    base = evidence_dir / entry.id / "negative" / control.id
    transcript = write_evidence(base / "run.log", combined(completed))
    if completed.returncode == 0:
        msg = f"{label}: unexpectedly verified; the seeded fault was not rejected"
        raise RunnerError(msg)
    analysis = run_child(
        context,
        _analysis_arguments(transcript, control.region),
        f"{label} analysis",
    )
    analysis_path = write_evidence(base / "analysis.json", combined(analysis))
    if analysis.returncode != 0:
        msg = (
            f"{label}: analyser rejected the control for region {control.region}: "
            f"exit {analysis.returncode}: {safe_report(combined(analysis))}"
        )
        raise RunnerError(msg)
    report = parse_json_object(analysis.stdout, f"{label} analysis")
    if not _is_full_region_failure(report):
        msg = f"{label}: analyser did not confirm the registered region: {report}"
        raise RunnerError(msg)
    announce(f"{label}: rejected at {control.region}")
    return [transcript, analysis_path]


def _prepare(request: GateRequest, gate: str) -> tuple[VerusRegistry, GateContext]:
    """Load the registry and create the fresh evidence directory for a gate."""
    registry = load_registry(request.root)
    evidence_dir = fresh_directory(
        request.run_dir or request.root / "target" / "verus-run", gate
    )
    context = GateContext(
        request.root,
        request.prover_tools,
        request.verus_flags,
        evidence_dir,
        request.timeout,
    )
    return registry, context


def _run_positive_roots(registry: VerusRegistry, context: GateContext) -> list[Path]:
    """Run every registered positive root and collect its evidence files."""
    files: list[Path] = []
    for entry in registry.roots:
        files.extend(_run_positive_root(context, entry, context.evidence_dir))
    return files


def _run_negative_controls(registry: VerusRegistry, context: GateContext) -> list[Path]:
    """Run every registered control and collect its evidence files."""
    files: list[Path] = []
    for entry, control in registry.controls:
        files.extend(_run_control(context, entry, control, context.evidence_dir))
    return files


def _run_gate(
    request: GateRequest,
    gate: str,
    collect: cabc.Callable[[VerusRegistry, GateContext], list[Path]],
) -> Evidence:
    """Prepare one gate and return its fresh evidence bundle."""
    registry, context = _prepare(request, gate)
    return Evidence(context.evidence_dir, tuple(collect(registry, context)))


def run_positive(request: GateRequest) -> Evidence:
    """Run positive verification for every registered proof root.

    Parameters
    ----------
    request : GateRequest
        Repository, command, flags, evidence parent, and timeout.

    Returns
    -------
    Evidence
        Fresh evidence directory and per-root transcript and analysis files.

    Notes
    -----
    Registry failures surface as ``RegistryError``; a root that fails
    verification, times out, cannot start, or produces an unusable report
    surfaces as ``RunnerError``.
    """
    return _run_gate(request, "positive", _run_positive_roots)


def run_negative(request: GateRequest) -> Evidence:
    """Run every registered negative control and require attributable failure.

    Parameters
    ----------
    request : GateRequest
        Repository, command, flags, evidence parent, and timeout.

    Returns
    -------
    Evidence
        Fresh evidence directory and per-control transcript and analysis files.

    Notes
    -----
    Registry failures surface as ``RegistryError``; a control that
    unexpectedly verifies, fails outside its registered region, times out,
    cannot start, or produces an unusable report surfaces as ``RunnerError``.
    """
    registry, context = _prepare(request, "negative")
    files = _run_negative_controls(registry, context)
    return Evidence(context.evidence_dir, tuple(files))


def _audit_targets(registry: VerusRegistry) -> tuple[str, ...]:
    """Return every registered proof and negative control entry in order."""
    paths = list(registry.proof_roots)
    for _, control in registry.controls:
        if control.entry not in paths:
            paths.append(control.entry)
    return tuple(paths)


def _usable_audit(
    report: dict[str, object],
) -> tuple[list[object], int] | None:
    """Return a trust report's items and audited count when its shape is usable."""
    if report.get("schema_version") != AUDIT_SCHEMA_VERSION:
        return None
    if report.get("provers") != ["verus"]:
        return None
    audited = report.get("files_audited")
    items = report.get("items")
    if not isinstance(audited, int) or audited <= 0:
        return None
    if not isinstance(items, list):
        return None
    return items, audited


def _audit_result(report: dict[str, object], label: str) -> int:
    """Require a usable audit with zero trusted items and return its file count."""
    usable = _usable_audit(report)
    if usable is None:
        msg = f"{label}: audit produced no usable report: {report}"
        raise RunnerError(msg)
    items, audited = usable
    if items:
        msg = f"{label}: found {len(items)} trusted items"
        raise RunnerError(msg)
    return audited


def _audit_target(
    context: GateContext,
    path: str,
    evidence_dir: Path,
) -> tuple[Path, int]:
    """Audit one registered target and return its report path and file count."""
    label = f"trust audit {path}"
    completed = run_child(
        context,
        [
            "audit",
            "trust",
            "--repo-root",
            ".",
            "--prover",
            "verus",
            "--format",
            "json",
            path,
        ],
        label,
    )
    slug = path.replace("/", "__")
    report_path = write_evidence(evidence_dir / f"{slug}.json", combined(completed))
    require_completed(completed, label)
    report = parse_json_object(completed.stdout, label)
    audited = _audit_result(report, label)
    announce(f"{label}: audited {audited} files, 0 trusted items")
    return report_path, audited


def run_trust_audit(request: GateRequest) -> Evidence:
    """Audit every registered proof and control and require zero trusted items.

    Parameters
    ----------
    request : GateRequest
        Repository, command, flags, evidence parent, and timeout.

    Returns
    -------
    Evidence
        Fresh evidence directory, per-target reports, and ``summary.json``.

    Notes
    -----
    Registry failures surface as ``RegistryError``; a target reporting trusted
    items, timing out, failing to start, or producing an unusable report
    surfaces as ``RunnerError``.
    """
    registry, context = _prepare(request, "trust-audit")
    targets = _audit_targets(registry)
    files: list[Path] = []
    total_files = 0
    for path in targets:
        report_path, audited = _audit_target(context, path, context.evidence_dir)
        files.append(report_path)
        total_files += audited
    summary = {
        "schema_version": AUDIT_SCHEMA_VERSION,
        "targets": list(targets),
        "reports": [path.name for path in files],
        "total_files_audited": total_files,
        "total_trusted_items": 0,
    }
    summary_path = write_evidence(
        context.evidence_dir / "summary.json", json.dumps(summary, indent=2) + "\n"
    )
    files.append(summary_path)
    return Evidence(context.evidence_dir, tuple(files))
