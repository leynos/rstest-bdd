"""Record guards the variant-admission driver runs against the isolated root.

Step 8 makes the published record stale, corrupt and missing and requires the
assertion-only route to refuse each time with zero fixture commands; step 9
makes the key probe fail and requires the failed preparation to leave no
current record. Both are record-level controls kept apart from the driver's
step sequence.
"""

import json
import typing as typ

from variant_admission_workflow_judgements import StepFailureError, expect_refusal
from variant_admission_workflow_step import nextest_run_argv, preparation_argv

if typ.TYPE_CHECKING:
    from pathlib import Path

    import check_variant_admission_workflow as driver


def _assert_no_new_reports(runner: driver.Runner, before: int, message: str) -> None:
    """Fail with *message* when the boundary recorded commands after *before*."""
    if len(runner.reports()) != before:
        raise StepFailureError(message)


def find_record(target_dir: Path) -> Path:
    """Locate the published variant-admission record under *target_dir*.

    Parameters
    ----------
    target_dir : Path
        The isolated target root to search.

    Returns
    -------
    Path
        The first published record found.

    Raises
    ------
    StepFailureError
        If the preparation published no record.
    """
    candidates = list(target_dir.rglob(".variant-admission-record.json"))
    if not candidates:
        msg = (
            "the preparation did not publish a variant-admission record under "
            f"{target_dir}"
        )
        raise StepFailureError(msg)
    return candidates[0]


def _require_refusal_without_commands(runner: driver.Runner, message: str) -> None:
    """Require an assertion route to refuse and record zero commands."""
    before = len(runner.reports())
    expect_refusal(runner.step(nextest_run_argv()))
    _assert_no_new_reports(runner, before, message)


def _require_record_guards_refuse(runner: driver.Runner) -> None:
    """Require stale, corrupt and missing records to refuse without commands."""
    runner.note("step 8/9: stale, corrupt and missing records must refuse")
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    try:
        stale = json.loads(original.decode("utf-8"))
        stale["key"] = "0000000000000000"
        record.write_text(json.dumps(stale), encoding="utf-8")
        _require_refusal_without_commands(
            runner,
            "a stale-record refusal must record zero fixture commands",
        )
        record.write_bytes(b'{"format":1,')
        _require_refusal_without_commands(
            runner,
            "a corrupt-record refusal must record zero fixture commands",
        )
        record.unlink()
        _require_refusal_without_commands(
            runner,
            "a missing-record refusal must record zero fixture commands",
        )
    finally:
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(original)


def _require_failed_preparation_leaves_no_record(runner: driver.Runner) -> None:
    """Require a failed preparation to leave no current record.

    An unparsable Cargo configuration at the fixture scratch root makes the
    key probe fail after the previous record has been discarded. The record must
    then be absent and the failed step must record zero fixture commands, so a
    failure cannot leave an old record looking current.

    Raises
    ------
    StepFailureError
        If the failed preparation leaves a record or records a command.
    """
    runner.note("step 9/9: a failed preparation must leave no current record")
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    config_dir = record.parent / ".cargo"
    config = config_dir / "config.toml"
    try:
        config_dir.mkdir(parents=True, exist_ok=True)
        config.write_text("this is not = valid toml [", encoding="utf-8")
        before = len(runner.reports())
        result = runner.step(preparation_argv())
        combined = f"{result.stdout}\n{result.stderr}"
        if result.returncode == 0:
            msg = (
                "the preparation passed with an unparsable Cargo configuration, "
                f"so the key probe was not load-bearing. Output:\n{combined}"
            )
            raise StepFailureError(msg)
        if record.exists():
            msg = (
                "a failed preparation left a current record behind; an "
                "interrupted or failed preparation must leave none"
            )
            raise StepFailureError(msg)
        _assert_no_new_reports(
            runner,
            before,
            "a failed key probe must record zero fixture commands",
        )
    finally:
        if config.exists():
            config.unlink()
        if config_dir.exists() and not any(config_dir.iterdir()):
            config_dir.rmdir()
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(original)
