"""Unit tests for the fixture package-cache validation commands.

``make test`` validates the nine manifests its Nextest children would each
fetch, and hands the children a receipt. These tests pin the two command
modes: ``--validate-all`` must fetch every covered manifest once and write only
complete evidence, and ``--setup-command`` must reuse a matching receipt but
revalidate every other case. The evidence itself is covered by
``test_fixture_cache_receipt.py``; the process boundary and the configured
Nextest command by ``tests/workflow_contracts/fixture_cache_handoff_test.py``.

The tests drive the commands through injected runners and clocks, so no Cargo
runs here and the assertions are about orchestration and reporting rather than
a warm cache on the machine executing the suite.
"""

import json
from pathlib import Path

import pytest
from fixture_cache_receipt import (
    RECEIPT_ENV_VAR,
    RECEIPT_SCHEMA_VERSION,
    load_receipt,
    write_receipt,
)
from fixture_cache_reporting import METRICS_PREFIX
from fixture_cache_test_support import (
    RecordingRunner,
    context_for,
    receipt_for,
)
from fixture_lockfile_cargo import cargo_offline_fetch_command
from validate_fixture_cache import setup_command, validate_all


def test_a_valid_receipt_skips_the_setup_fetch(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A matching receipt is the only way the setup command skips Cargo."""
    receipt_path = tmp_path / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": cargo_home},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "a reusable receipt must satisfy the setup command"
    assert not runner.calls, "a reusable receipt must not launch Cargo"


def test_no_receipt_revalidates_every_setup_manifest(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A standalone Nextest run keeps its cold-cache guard."""
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 0, "the standalone check must pass on a warm cache"
    assert runner.calls == [manifest], (
        "without a receipt the setup command must run the locked offline fetch"
    )


def test_a_missing_receipt_revalidates_and_explains(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Missing evidence is reported, then the full offline check runs."""
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {
            RECEIPT_ENV_VAR: str(tmp_path / "absent.json"),
            "CARGO_HOME": cargo_home,
        },
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "missing evidence must not skip validation"
    assert "not reused" in capsys.readouterr().err, (
        "the fallback must say why the receipt was not reusable"
    )


def test_a_mismatched_receipt_revalidates(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A receipt recorded for another Cargo home must not be reused."""
    receipt_path = tmp_path / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    other_home = tmp_path / "other-home"
    other_home.mkdir()
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": str(other_home)},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "mismatched evidence must not skip validation"
    assert "Cargo home" in capsys.readouterr().err, (
        "the fallback must name the mismatched input"
    )


@pytest.mark.parametrize("changed", ["manifest", "lockfile"])
def test_a_changed_input_revalidates_through_the_setup_command(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    changed: str,
) -> None:
    """A real edit to the manifest or lockfile invalidates the entry."""
    receipt_path = synthetic_repo.parent / "receipt.json"
    write_receipt(receipt_for(synthetic_repo, cargo_home), receipt_path)
    edited = synthetic_repo / ("Cargo.toml" if changed == "manifest" else "Cargo.lock")
    edited.write_text(edited.read_text() + "\n# edit\n", encoding="utf-8")
    runner = RecordingRunner()
    manifest = synthetic_repo / "Cargo.toml"
    context = context_for(
        synthetic_repo,
        {RECEIPT_ENV_VAR: str(receipt_path), "CARGO_HOME": cargo_home},
        runner,
    )

    status = setup_command(context, manifest)

    assert status == 0, "the fallback must revalidate rather than fail the run"
    assert runner.calls == [manifest], "changed evidence must not skip validation"
    assert changed in capsys.readouterr().err, (
        "the fallback must name the changed input"
    )


def test_a_failing_setup_fetch_is_reported(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A cold cache fails the setup command before any test starts."""
    manifest = synthetic_repo / "Cargo.toml"
    runner = RecordingRunner(frozenset({manifest}))
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 1, "a failed offline fetch must fail the setup command"
    assert "failed to validate" in capsys.readouterr().err, (
        "the failure must name the manifest and keep Cargo's output"
    )


def test_an_unstartable_cargo_fails_the_setup_command(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Cargo that cannot start is a setup failure, not a silent pass."""
    manifest = synthetic_repo / "Cargo.toml"
    runner = RecordingRunner(unstartable=True)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = setup_command(context, manifest)

    assert status == 1, "an unstartable Cargo must fail the run"
    assert "cannot run cargo" in capsys.readouterr().err, (
        "the failure must explain that Cargo could not be launched"
    )


def test_validate_all_fetches_every_manifest_once_and_writes_the_receipt(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The owner validates each covered manifest once, then records evidence."""
    receipt_path = tmp_path / "receipt.json"
    runner = RecordingRunner()
    manifests = [
        synthetic_repo / "Cargo.toml",
        synthetic_repo / "fixtures/alpha/Cargo.toml",
    ]
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, receipt_path, manifests=manifests)

    assert status == 0, "a warm cache must validate cleanly"
    assert runner.calls == manifests, (
        "the owner must fetch every covered manifest exactly once, in order"
    )
    assert load_receipt(receipt_path) == receipt_for(synthetic_repo, cargo_home), (
        "the owner must write the evidence it validated"
    )
    captured = capsys.readouterr()
    assert "validated fixture package cache for 2 manifest(s)" in captured.out, (
        "a clean run must confirm the number of manifests it covered"
    )
    (record,) = _metrics_records(captured.out)
    assert record["schema_version"] == RECEIPT_SCHEMA_VERSION, (
        "the record must carry the current schema version"
    )
    assert record["total"] == 2, "the record must count every covered manifest"
    assert record["failed"] == 0, "a clean run must record no failures"
    assert record["elapsed_ms"] == 250, (
        "the record must measure the validation's own duration"
    )
    assert record["outcome"] == "success", (
        "the owner must record its validation duration on the success stream"
    )


def test_validate_all_writes_no_receipt_when_a_fetch_fails(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A partial validation must not leave reusable evidence behind."""
    receipt_path = tmp_path / "receipt.json"
    failing = synthetic_repo / "fixtures/alpha/Cargo.toml"
    manifests = [synthetic_repo / "Cargo.toml", failing]
    runner = RecordingRunner(frozenset({failing}))
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, receipt_path, manifests=manifests)

    assert status == 1, "a failed manifest must fail the owner"
    assert not receipt_path.exists(), (
        "a failed validation must not write a receipt the children could reuse"
    )
    assert runner.calls == manifests, (
        "one failure must not stop the remaining validations"
    )
    captured = capsys.readouterr()
    assert "1 of 2 fixture cache validation(s) failed" in captured.err, (
        "the failure summary must count every visited manifest"
    )
    assert _metrics_records(captured.err)[0]["outcome"] == "failure", (
        "the failure record must ride the failure stream"
    )


def test_validate_all_treats_an_unstartable_cargo_as_a_failed_manifest(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Cargo that cannot start fails the validation without aborting the loop."""
    receipt_path = tmp_path / "receipt.json"
    manifests = [
        synthetic_repo / "Cargo.toml",
        synthetic_repo / "fixtures/alpha/Cargo.toml",
    ]
    runner = RecordingRunner(unstartable=True)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, receipt_path, manifests=manifests)

    assert status == 1, "an unstartable Cargo must fail the owner"
    assert len(runner.calls) == 2, (
        "an unstartable Cargo must be reported per manifest, not abort the run"
    )
    assert "2 of 2 fixture cache validation(s) failed" in capsys.readouterr().err, (
        "the summary must count every manifest it could not validate"
    )


def test_validate_all_reports_an_unwritable_receipt(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """Evidence that cannot be written fails the owner, not the children."""
    blocker = tmp_path / "blocked"
    blocker.write_text("not a directory", encoding="utf-8")
    runner = RecordingRunner()
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, blocker / "receipt.json")

    assert status == 1, "an unwritable receipt must fail the owner"
    assert "could not be written" in capsys.readouterr().err, (
        "the failure must say that the receipt could not be written"
    )


def test_the_offline_fetch_argv_is_locked_and_offline() -> None:
    """The setup command's fetch is the contract's locked, offline fetch."""
    manifest = Path("fixtures/minimal/Cargo.toml")

    assert cargo_offline_fetch_command(manifest) == [
        "cargo",
        "fetch",
        "--locked",
        "--offline",
        "--manifest-path",
        str(manifest),
    ], "fixture cache validation must never fetch unlocked or online"


def test_the_metrics_record_carries_no_paths(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The record is counts and a duration, never a manifest or home path."""
    receipt_path = tmp_path / "receipt.json"
    manifests = [synthetic_repo / "Cargo.toml"]
    runner = RecordingRunner()
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, receipt_path, manifests=manifests)

    captured = capsys.readouterr().out
    assert status == 0, "the clean validation must pass"
    record = _metrics_records(captured)[0]
    numeric = {name: value for name, value in record.items() if name != "outcome"}
    assert all(isinstance(value, int) for value in numeric.values()), (
        "every metric except the outcome must be a count or whole milliseconds"
    )
    assert record["outcome"] in {"success", "failure"}, (
        "the outcome must be one of the two bounded values"
    )
    assert str(synthetic_repo) not in captured, (
        "the record must not leak the repository path"
    )
    assert cargo_home not in captured, "the record must not leak the Cargo home"


def _metrics_records(text: str) -> list[dict[str, object]]:
    """Return every validation metrics record in one stream's *text*."""
    return [
        json.loads(line.removeprefix(METRICS_PREFIX))
        for line in text.splitlines()
        if line.startswith(METRICS_PREFIX)
    ]
