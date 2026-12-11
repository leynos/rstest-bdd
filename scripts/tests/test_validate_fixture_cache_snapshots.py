"""Snapshot and racing-evidence tests for the fixture cache owner.

The owner publishes a receipt only when every manifest validated against the
evidence it read before any fetch. These tests cover the ways that promise can
break: a manifest that disappears between reads, a change to another manifest
during the loop, a change that is reverted before the final read, evidence that
omits a manifest, and a final evidence read that no longer matches what was
validated. The command-mode tests live in
``test_validate_fixture_cache.py`` and the owner's ordinary run in
``test_validate_fixture_cache_owner.py``.
"""

import dataclasses
import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - the racing runner builds a stand-in result.
import typing as typ
from pathlib import Path

import pytest
from fixture_cache_inputs import InputFingerprint, input_fingerprint
from fixture_cache_receipt import CacheReceipt, receipt_for_manifests
from fixture_cache_test_support import RecordingRunner, context_for, receipt_for
from fixture_lockfile_cargo import cargo_offline_fetch_command
from validate_fixture_cache import (
    ValidationContext,
    _current_evidence,
    _prepare_evidence,
    _validate_one,
    validate_all,
)

if typ.TYPE_CHECKING:
    import collections.abc as cabc

    from fixture_cache_reporting import ValidationFailure


def validate_root(
    synthetic_repo: Path, cargo_home: str, evidence: CacheReceipt
) -> ValidationFailure | None:
    """Validate the synthetic root with the standard recording runner."""
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())
    return _validate_one(
        context,
        synthetic_repo / "Cargo.toml",
        evidence,
        input_fingerprint(synthetic_repo, Path(cargo_home)),
    )


def test_validate_one_refuses_a_missing_before_snapshot(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A manifest that disappears before its fetch is a failed validation."""
    evidence = receipt_for(synthetic_repo, cargo_home)
    (synthetic_repo / "Cargo.lock").unlink()

    failure = validate_root(synthetic_repo, cargo_home, evidence)

    assert failure is not None, "the validation must return a failure"
    assert failure.result is None, "an evidence failure is not a process result"
    assert "Cargo.lock" in failure.message, (
        "the failure must name the input that could not be read"
    )


def test_validate_one_refuses_evidence_that_omits_the_manifest(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """Evidence recorded for other manifests cannot vouch for this one."""
    evidence = dataclasses.replace(
        receipt_for(synthetic_repo, cargo_home), manifests=()
    )

    failure = validate_root(synthetic_repo, cargo_home, evidence)

    assert failure is not None, "the validation must return a failure"
    assert failure.result is None, "an evidence failure is not a process result"
    assert "does not cover" in failure.message, (
        "the failure must say why the evidence cannot vouch for the manifest"
    )


@pytest.mark.parametrize(
    ("lockfile", "diagnostic"),
    [
        ("Cargo.lock", "Cargo.lock"),
        ("fixtures/alpha/Cargo.lock", "no standalone fixture manifests found"),
    ],
    ids=["root-lockfile", "only-fixture-lockfile"],
)
def test_validate_one_refuses_an_input_that_disappears_during_the_fetch(
    synthetic_repo: Path, cargo_home: str, lockfile: str, diagnostic: str
) -> None:
    """A lockfile removed by the fetch fails with the read or discovery error."""
    removed = synthetic_repo / lockfile

    def removing_runner(_manifest: Path) -> subprocess.CompletedProcess[str]:
        """Remove the selected lockfile and report a successful fetch."""
        removed.unlink()
        return subprocess.CompletedProcess(args=[], returncode=0, stdout="", stderr="")

    evidence = receipt_for(synthetic_repo, cargo_home)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, removing_runner)

    failure = _validate_one(
        context,
        synthetic_repo / "Cargo.toml",
        evidence,
        input_fingerprint(synthetic_repo, Path(cargo_home)),
    )

    assert failure is not None, "the validation must return a failure"
    assert failure.result is None, "an evidence failure is not a process result"
    assert diagnostic in failure.message, (
        "the failure must carry the read or discovery error rather than escape it"
    )


def test_validate_all_refuses_a_late_input_change(
    synthetic_repo: Path,
    cargo_home: str,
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
    receipt_path = synthetic_repo.parent / "receipt.json"

    status = validate_all(context, receipt_path, manifests=manifests)

    assert status == 1, "a late input change must fail the owner"
    assert not receipt_path.exists(), "a late input change must not produce a receipt"
    assert "changed before this manifest was validated" in capsys.readouterr().err, (
        "the failure must identify the input that changed after the initial read"
    )


def test_validate_all_refuses_inputs_changed_after_the_initial_read(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A → B after the initial read fails even if A returns before the end."""
    lockfile = synthetic_repo / "fixtures/alpha/Cargo.lock"
    real_prepare = _prepare_evidence

    def prepare_then_edit(
        context: ValidationContext,
        manifests: cabc.Sequence[Path] | None,
    ) -> tuple[list[Path], CacheReceipt, InputFingerprint] | None:
        """Read the initial evidence, then change a fixture lockfile to B."""
        prepared = real_prepare(context, manifests)
        if prepared is not None:
            lockfile.write_text("version = 4\n# B\n", encoding="utf-8")
        return prepared

    monkeypatch.setattr("validate_fixture_cache._prepare_evidence", prepare_then_edit)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())
    receipt_path = synthetic_repo.parent / "receipt.json"
    manifests = [
        synthetic_repo / "Cargo.toml",
        synthetic_repo / "fixtures/alpha/Cargo.toml",
    ]

    status = validate_all(context, receipt_path, manifests=manifests)

    # The old code compared only the two snapshots: B for both, then A at the
    # final read, so it published a receipt for A although the fetch saw B.
    assert status == 1, "inputs changed after the initial read must fail"
    assert not receipt_path.exists(), "no receipt may describe unvalidated inputs"
    assert "changed before this manifest was validated" in capsys.readouterr().err, (
        "the failure must name the changed input"
    )


def test_validate_all_refuses_inputs_touched_after_the_last_fetch(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A write after the last fetch moves the fingerprint, not the content."""
    manifest = synthetic_repo / "Cargo.toml"
    real = _current_evidence

    def touch_then_read(
        context: ValidationContext, manifests: cabc.Sequence[Path]
    ) -> tuple[CacheReceipt, InputFingerprint] | None:
        """Move the manifest's mtime after validation, then read the evidence."""
        before = manifest.stat()
        os.utime(manifest, ns=(before.st_atime_ns, before.st_mtime_ns + 1_000_000_000))
        return real(context, manifests)

    monkeypatch.setattr("validate_fixture_cache._current_evidence", touch_then_read)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())
    receipt_path = synthetic_repo.parent / "receipt.json"

    status = validate_all(context, receipt_path, manifests=[manifest])

    assert status == 1, "a post-fetch write must fail the owner"
    assert not receipt_path.exists(), "no receipt may describe a touched input"
    assert "changed during validation" in capsys.readouterr().err, (
        "the failure must name the final evidence change"
    )


def test_validate_all_refuses_an_edit_that_reverts_during_the_fetch(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A → B → A inside the fetch leaves the digest but not the write metadata."""
    manifest = synthetic_repo / "Cargo.toml"
    original = manifest.read_text(encoding="utf-8")
    before = manifest.stat()

    def reverting_runner(_manifest: Path) -> subprocess.CompletedProcess[str]:
        """Change the root manifest, restore its content, and move its mtime."""
        manifest.write_text(f"{original}# B\n", encoding="utf-8")
        manifest.write_text(original, encoding="utf-8")
        # A normal edit already moves mtime and ctime; pin a different mtime so
        # the test does not depend on the filesystem clock's tick.
        os.utime(manifest, ns=(before.st_atime_ns, before.st_mtime_ns + 1_000_000_000))
        return subprocess.CompletedProcess(args=[], returncode=0, stdout="", stderr="")

    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, reverting_runner)
    receipt_path = synthetic_repo.parent / "receipt.json"

    status = validate_all(context, receipt_path, manifests=[manifest])

    assert status == 1, "a reverted edit during the fetch must fail the owner"
    assert not receipt_path.exists(), "no receipt may describe a reverted edit"
    assert "changed while this manifest was validated" in capsys.readouterr().err, (
        "the failure must identify the fetch-time change"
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


def test_validate_all_refuses_evidence_changed_after_validation(
    synthetic_repo: Path,
    cargo_home: str,
    capsys: pytest.CaptureFixture[str],
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Published evidence must equal the evidence the owner validated."""
    real = receipt_for_manifests
    calls = {"count": 0}

    def changed(
        root: Path,
        env: cabc.Mapping[str, str],
        manifests: cabc.Sequence[Path],
    ) -> CacheReceipt:
        """Answer the initial read, then record a different workspace digest."""
        calls["count"] += 1
        current = real(root, env, manifests)
        if calls["count"] == 1:
            return current
        return dataclasses.replace(current, workspace_sha256="0" * 64)

    monkeypatch.setattr("validate_fixture_cache.receipt_for_manifests", changed)
    context = context_for(synthetic_repo, {"CARGO_HOME": cargo_home}, RecordingRunner())
    receipt_path = synthetic_repo.parent / "receipt.json"

    status = validate_all(context, receipt_path)

    assert status == 1, "evidence that moves during validation must fail the owner"
    assert not receipt_path.exists(), "no receipt may publish evidence that changed"
    assert "changed during validation" in capsys.readouterr().err, (
        "the failure must say the published evidence no longer matches"
    )
