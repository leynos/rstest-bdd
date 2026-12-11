"""Owner-mode tests for the fixture package-cache validation.

`--validate-all` is the one owner that fetches every covered manifest, writes
the receipt, and refuses to publish partial or racing evidence. These tests
keep that mode separate from the setup-command tests so each module stays
inside the repository's 400-line budget.
"""

import json
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the racing runner builds a stand-in result.
import typing as typ

from fixture_cache_receipt import (
    RECEIPT_SCHEMA_VERSION,
    CacheReceipt,
    receipt_for_manifests,
)
from fixture_cache_receipt_io import load_receipt
from fixture_cache_reporting import METRICS_PREFIX
from fixture_cache_test_support import RecordingRunner, context_for, receipt_for
from fixture_lockfile_cargo import cargo_offline_fetch_command
from validate_fixture_cache import (
    ValidationContext,
    _validate_one,
    validate_all,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc
    from pathlib import Path

    import pytest


def test_validate_all_refuses_an_invocation_without_a_token(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """The owner requires the Makefile's per-invocation token."""
    receipt_path = tmp_path / "receipt.json"
    runner = RecordingRunner()
    context = ValidationContext(
        synthetic_repo,
        {"CARGO_HOME": cargo_home},
        runner,
        context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner).clock,
    )

    status = validate_all(context, receipt_path)

    assert status == 1, "a missing invocation token must fail the owner"
    assert not receipt_path.exists(), "no receipt may be written without a token"
    assert "TOKEN" in capsys.readouterr().err, (
        "the failure must name the missing token variable"
    )


def test_validate_all_refuses_inputs_changed_during_validation(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A manifest edited while its fetch runs must not produce a receipt."""
    receipt_path = tmp_path / "receipt.json"
    root_manifest = synthetic_repo / "Cargo.toml"

    def racing_runner(manifest: Path) -> subprocess.CompletedProcess[str]:
        """Fetch *manifest* while editing the root manifest underneath it."""
        root_manifest.write_text(
            root_manifest.read_text() + "# race\n", encoding="utf-8"
        )
        return subprocess.CompletedProcess(
            args=cargo_offline_fetch_command(manifest),
            returncode=0,
            stdout="",
            stderr="",
        )

    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, racing_runner)
    manifests = [synthetic_repo / "Cargo.toml"]

    status = validate_all(context, receipt_path, manifests=manifests)

    assert status == 1, "a racing input must fail the owner"
    assert not receipt_path.exists(), "racing inputs must not produce a receipt"
    assert "changed while this manifest was validated" in capsys.readouterr().err, (
        "the failure must identify the changed input"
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


def test_validate_all_refuses_missing_evidence(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A manifest that cannot be read fails before any fetch."""
    (synthetic_repo / "Cargo.lock").unlink()
    runner = RecordingRunner()
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, runner)

    status = validate_all(context, tmp_path / "receipt.json")

    assert status == 1, "missing evidence must fail the owner"
    assert not (tmp_path / "receipt.json").exists(), (
        "missing evidence must not produce a receipt"
    )
    assert "could not be read" in capsys.readouterr().err, (
        "the failure must name the unreadable evidence"
    )


def test_validate_one_refuses_a_missing_before_snapshot(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A manifest that disappears before its fetch is a failed validation."""
    (synthetic_repo / "Cargo.lock").unlink()
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())

    result = _validate_one(context, synthetic_repo / "Cargo.toml")

    assert result is not None, "the validation must return a result"
    assert result.returncode == 1, "a missing pre-fetch snapshot must fail"
    assert "No such file" in result.stderr or "does not exist" in result.stderr, (
        "the failure must carry the read error"
    )


def test_validate_one_refuses_a_disappearing_after_snapshot(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """An input removed by the fetch itself fails the manifest."""
    lockfile = synthetic_repo / "Cargo.lock"

    def removing_runner(_manifest: Path) -> subprocess.CompletedProcess[str]:
        """Remove the lockfile and report a successful fetch."""
        lockfile.unlink()
        return subprocess.CompletedProcess(args=[], returncode=0, stdout="", stderr="")

    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, removing_runner)

    result = _validate_one(context, synthetic_repo / "Cargo.toml")

    assert result is not None, "the validation must return a result"
    assert result.returncode == 1, "a vanishing post-fetch snapshot must fail"


def test_validate_all_refuses_a_late_input_change(
    synthetic_repo: Path,
    cargo_home: str,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A change outside the current manifest's window fails the owner."""
    fixture_lockfile = synthetic_repo / "fixtures/alpha/Cargo.lock"

    def mutating_runner(manifest: Path) -> subprocess.CompletedProcess[str]:
        """Change another manifest's lockfile during the root fetch."""
        if manifest == synthetic_repo / "Cargo.toml":
            fixture_lockfile.write_text("version = 4\n# late\n", encoding="utf-8")
        return subprocess.CompletedProcess(
            args=cargo_offline_fetch_command(manifest),
            returncode=0,
            stdout="",
            stderr="",
        )

    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, mutating_runner)
    manifests = [
        synthetic_repo / "Cargo.toml",
        synthetic_repo / "fixtures/alpha/Cargo.toml",
    ]

    status = validate_all(context, tmp_path / "receipt.json", manifests=manifests)

    assert status == 1, "a late input change must fail the owner"
    assert not (tmp_path / "receipt.json").exists(), (
        "a late input change must not produce a receipt"
    )
    assert "changed during validation" in capsys.readouterr().err, (
        "the failure must identify the late change"
    )


def test_validate_all_refuses_unreadable_post_validation_evidence(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The final evidence read is a failure, not a skipped check."""
    real = receipt_for_manifests
    calls = {"count": 0}

    def flaky(
        root: Path,
        env: cabc.Mapping[str, str],
        manifests: cabc.Sequence[Path],
    ) -> CacheReceipt:
        """Answer the first evidence read and fail the second."""
        calls["count"] += 1
        if calls["count"] > 1:
            raise OSError
        return real(root, env, manifests)

    monkeypatch.setattr("validate_fixture_cache.receipt_for_manifests", flaky)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())

    status = validate_all(context, synthetic_repo.parent / "receipt.json")

    assert status == 1, "unreadable final evidence must fail the owner"
    assert "changed or could not be read" in capsys.readouterr().err, (
        "the failure must distinguish the final read"
    )
