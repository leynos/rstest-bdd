"""Read and write the supervisor's JSON report.

The report is the channel between the supervisor process and the test-side
wrapper. Keeping its schema and validation here lets the supervision module
focus on deadlines and process groups while both sides share one representation.
"""

import dataclasses
import json
import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path


@dataclasses.dataclass(frozen=True, slots=True)
class SupervisorOutcome:
    """What the supervisor recorded about one supervised run.

    ``outcome`` is ``"completed"`` or ``"deadline-exceeded"``; the remaining
    fields describe the runner and elapsed cleanup time.
    """

    outcome: str
    runner_outcome: str | None
    runner_returncode: int | None
    elapsed: float


def write_report(path: Path, report: SupervisorOutcome) -> None:
    """Write *report* as JSON to *path*."""
    payload: dict[str, object] = dataclasses.asdict(report)
    path.write_text(json.dumps(payload), encoding="utf-8")


def _report_object(path: Path) -> dict[str, typ.Any]:
    """Read *path* and return its JSON object, rejecting other shapes."""
    try:
        raw = path.read_text(encoding="utf-8")
    except OSError as error:
        message = "the supervisor wrote no report"
        raise RuntimeError(message) from error
    try:
        data = json.loads(raw)
    except json.JSONDecodeError as error:
        message = "the supervisor report is unreadable"
        raise RuntimeError(message) from error
    if not isinstance(data, dict):
        message = "the supervisor report is not an object"
        raise TypeError(message)
    return data


def read_report(path: Path) -> SupervisorOutcome:
    """Read and validate the supervisor report at *path*."""
    data = _report_object(path)
    outcome = data.get("outcome")
    elapsed = data.get("elapsed")
    runner_outcome = data.get("runner_outcome")
    runner_returncode = data.get("runner_returncode")
    malformed = (
        not isinstance(outcome, str)
        or not isinstance(elapsed, int | float)
        or (runner_outcome is not None and not isinstance(runner_outcome, str))
        or (runner_returncode is not None and not isinstance(runner_returncode, int))
    )
    if malformed:
        message = "the supervisor report is malformed"
        raise TypeError(message)
    return SupervisorOutcome(
        outcome=outcome,
        runner_outcome=runner_outcome,
        runner_returncode=runner_returncode,
        elapsed=float(elapsed),
    )


def read_runner_outcome(path: Path) -> str | None:
    """Return what the runner reported, or ``None`` when it wrote nothing."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except OSError, json.JSONDecodeError:
        return None
    outcome = data.get("outcome") if isinstance(data, dict) else None
    return outcome if isinstance(outcome, str) else None
