"""Record guards the variant-admission driver runs against the isolated root.

Step 12 makes the published record stale through a real scratch Cargo
configuration change (``[build] jobs = 1``) with the recorded JSON bytes left
untouched, confirms every reader route accepts it again once the configuration
is removed, then corrupts and finally deletes it; each damaged state must refuse
with zero fixture commands. Step 13 fails the key probe with an unparsable Cargo
configuration and requires the failed preparation to leave no current record.
The interruption controls (steps 14 and 15) that seed a record and stop the
preparation live in ``variant_admission_workflow_interrupt``; a failed probe
and an interruption are different failures, so the controls sit beside one
another and neither stands in for the other.
"""

import typing as typ

from variant_admission_workflow_judgements import (
    StepFailureError,
    expect_assertion_pass_without_commands,
    expect_refusal,
)
from variant_admission_workflow_step import (
    ASSERTION_CASES,
    default_nextest_argv,
    nextest_run_argv,
    pinned_build_env,
    plain_cargo_argv,
    preparation_argv,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

    import check_variant_admission_workflow as driver

#: The file capturing an interrupted preparation's output under the target root.
INTERRUPTED_LOG_NAME = "variant-admission-interrupted-preparation.log"


def _assert_no_new_reports(runner: driver.Runner, before: int, message: str) -> None:
    """Fail with *message* when the boundary recorded commands after *before*."""
    if len(runner.reports()) != before:
        raise StepFailureError(message)


def record_files(target_dir: Path) -> list[Path]:
    """Return every variant-admission record under *target_dir*.

    Parameters
    ----------
    target_dir : Path
        The isolated target root to search.

    Returns
    -------
    list[Path]
        The records found, ordered by path for stable diagnostics.
    """
    return sorted(target_dir.rglob(".variant-admission-record.json"))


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
    candidates = record_files(target_dir)
    if not candidates:
        msg = (
            "the preparation did not publish a variant-admission record under "
            f"{target_dir}"
        )
        raise StepFailureError(msg)
    return candidates[0]


def _direct_reader_routes() -> tuple[tuple[list[str], dict[str, str]], ...]:
    """Return both direct runner routes and their pinned flags."""
    pinned = pinned_build_env()
    return (
        (default_nextest_argv(), pinned),
        (plain_cargo_argv(), pinned),
    )


def _reader_routes() -> tuple[tuple[list[str], dict[str, str] | None], ...]:
    """Return the Make consumer and both direct runner routes."""
    return ((nextest_run_argv(), None), *_direct_reader_routes())


def _require_refusal_without_commands(runner: driver.Runner, message: str) -> None:
    """Require every reader route to refuse and record zero commands."""
    for argv, env_overrides in _reader_routes():
        before = len(runner.reports())
        expect_refusal(runner.step(argv, env_overrides=env_overrides))
        _assert_no_new_reports(runner, before, f"{argv[0]} {argv[1]}: {message}")


def _write_scratch_config(config: Path, contents: str) -> None:
    """Write the scratch Cargo configuration, creating its directory."""
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text(contents, encoding="utf-8")


def _remove_scratch_config(config: Path) -> None:
    """Remove the scratch Cargo configuration and its empty directory."""
    config.unlink(missing_ok=True)
    if config.parent.exists() and not any(config.parent.iterdir()):
        config.parent.rmdir()


def _require_stale_record_refuses(runner: driver.Runner, record: Path) -> None:
    """Make *record* stale through a real scratch-config change, then accept it.

    A valid ``[build] jobs = 1`` configuration beneath the scratch root
    changes the record key while the recorded JSON bytes stay unchanged. Every
    reader route must refuse; after the configuration is removed the same
    record must be accepted again.

    Raises
    ------
    StepFailureError
        If the control modifies the record bytes, or the readers do not
        refuse while stale or do not accept the restored record.
    """
    config = record.parent / ".cargo" / "config.toml"
    original = record.read_bytes()
    try:
        _write_scratch_config(config, "[build]\njobs = 1\n")
        if record.read_bytes() != original:
            msg = "the stale control must not modify the recorded JSON bytes"
            raise StepFailureError(msg)
        _require_refusal_without_commands(
            runner,
            "a stale scratch configuration must record zero fixture commands",
        )
        _remove_scratch_config(config)
        for argv, env_overrides in _reader_routes():
            before = len(runner.reports())
            expect_assertion_pass_without_commands(
                runner.step(argv, env_overrides=env_overrides),
                target_dir=runner.target_dir,
                reports_before=before,
                expected_passes=ASSERTION_CASES,
            )
            if record.read_bytes() != original:
                msg = "accepting the unchanged record must not rewrite its bytes"
                raise StepFailureError(msg)
    finally:
        _remove_scratch_config(config)


def _require_record_guards_refuse(runner: driver.Runner) -> None:
    """Require stale, corrupt and missing records to refuse without commands."""
    runner.note("step 12/15: stale, corrupt and missing records must refuse")
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    _require_stale_record_refuses(runner, record)
    try:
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
    runner.note("step 13/15: a failed preparation must leave no current record")
    record = find_record(runner.target_dir)
    original = record.read_bytes()
    config = record.parent / ".cargo" / "config.toml"
    try:
        _write_scratch_config(config, "this is not = valid toml [")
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
        _remove_scratch_config(config)
        record.parent.mkdir(parents=True, exist_ok=True)
        record.write_bytes(original)
