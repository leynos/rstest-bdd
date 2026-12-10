"""Unit tests for the fixture package-cache receipt's evidence.

The receipt is the hand-off between ``make test``'s one offline validation and
the four Nextest children that reuse it. These tests pin the evidence that
makes reuse safe: a changed Cargo home, manifest, lockfile, or manifest set
must all invalidate the receipt, and the JSON document must round-trip without
losing an input. The command modes that consume the evidence are covered by
``test_validate_fixture_cache.py``.
"""

import dataclasses
import json
import typing as typ
from pathlib import Path

import pytest
from fixture_cache_receipt import (
    RECEIPT_SCHEMA_VERSION,
    ReceiptError,
    load_receipt,
    manifest_digest,
    manifest_receipt_mismatch,
    receipt_mismatch,
    resolve_cargo_home,
    write_receipt,
)
from fixture_cache_test_support import receipt_for

if typ.TYPE_CHECKING:
    import collections.abc as cabc


def test_expected_receipt_records_the_root_and_every_spawned_fixture(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """The owner validates the workspace root plus each discovered fixture."""
    receipt = receipt_for(synthetic_repo, cargo_home)

    assert receipt.schema_version == RECEIPT_SCHEMA_VERSION, (
        "a written receipt must carry the current schema version"
    )
    assert receipt.cargo_home == str(Path(cargo_home).resolve()), (
        "the receipt must record the resolved Cargo home"
    )
    assert [entry.manifest for entry in receipt.manifests] == [
        "Cargo.toml",
        "fixtures/alpha/Cargo.toml",
    ], "the receipt must cover the root manifest then each spawned fixture"


def test_a_changed_manifest_invalidates_the_receipt(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """Editing a manifest changes the resolution, so the receipt must fail."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    manifest = synthetic_repo / "fixtures/alpha/Cargo.toml"
    manifest.write_text(manifest.read_text() + "\n# edit\n", encoding="utf-8")

    reason = receipt_mismatch(recorded, receipt_for(synthetic_repo, cargo_home))

    assert reason is not None, "a changed manifest must invalidate the receipt"
    assert "manifest" in reason, "the diagnostic must name the changed input"


def test_a_changed_lockfile_invalidates_the_receipt(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A lockfile edit changes what `--locked` may resolve."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    lockfile = synthetic_repo / "Cargo.lock"
    lockfile.write_text("version = 4\n# edit\n", encoding="utf-8")

    reason = receipt_mismatch(recorded, receipt_for(synthetic_repo, cargo_home))

    assert reason is not None, "a changed lockfile must invalidate the receipt"
    assert "lockfile" in reason, "the diagnostic must name the changed input"


def test_a_changed_cargo_home_invalidates_the_receipt(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A different package cache cannot answer the validated resolution."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    other_home = tmp_path / "other-cargo-home"
    other_home.mkdir()

    reason = receipt_mismatch(recorded, receipt_for(synthetic_repo, str(other_home)))

    assert reason is not None, "a different Cargo home must invalidate the receipt"
    assert "Cargo home" in reason, "the diagnostic must name the changed input"


def test_an_added_fixture_invalidates_the_receipt(
    synthetic_repo: Path,
    cargo_home: str,
    write_manifest: cabc.Callable[[Path, str], Path],
) -> None:
    """A fixture the receipt never validated must not be skipped."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    manifest = write_manifest(synthetic_repo, "beta")
    (manifest.parent / "Cargo.lock").write_text("version = 4\n", encoding="utf-8")

    reason = receipt_mismatch(recorded, receipt_for(synthetic_repo, cargo_home))

    assert reason is not None, "an unvalidated fixture must invalidate the receipt"
    assert "manifest set" in reason, "the diagnostic must name the changed set"


def test_a_matching_receipt_is_reusable(synthetic_repo: Path, cargo_home: str) -> None:
    """Unchanged evidence accepts the receipt without touching Cargo."""
    recorded = receipt_for(synthetic_repo, cargo_home)

    reason = receipt_mismatch(recorded, receipt_for(synthetic_repo, cargo_home))

    assert reason is None, "unchanged inputs must leave the receipt reusable"


def test_per_manifest_evidence_accepts_a_covering_receipt(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A setup command reuses the entry for exactly its own manifest."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")

    reason = manifest_receipt_mismatch(
        recorded,
        resolve_cargo_home({"CARGO_HOME": cargo_home}),
        wanted,
    )

    assert reason is None, "a covering entry must be reusable"


def test_per_manifest_evidence_rejects_an_uncovered_manifest(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A receipt without this manifest's entry must not satisfy its command."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")
    without_root = dataclasses.replace(recorded, manifests=recorded.manifests[1:])

    reason = manifest_receipt_mismatch(
        without_root, resolve_cargo_home({"CARGO_HOME": cargo_home}), wanted
    )

    assert reason is not None, "an uncovered manifest must revalidate"
    assert "not covered" in reason, "the reason must name the missing coverage"


def test_per_manifest_evidence_rejects_a_recorded_lockfile_path_change(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """The recorded lockfile path is part of the evidence, not just its hash."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")
    root_entry, fixture_entry = recorded.manifests
    moved = dataclasses.replace(fixture_entry, lockfile="elsewhere/Cargo.lock")
    tampered = dataclasses.replace(recorded, manifests=(root_entry, moved))

    reason = manifest_receipt_mismatch(
        tampered,
        resolve_cargo_home({"CARGO_HOME": cargo_home}),
        manifest_digest(synthetic_repo, synthetic_repo / "fixtures/alpha/Cargo.toml"),
    )

    assert reason is not None, "a moved lockfile path must invalidate the entry"
    assert "lockfile path" in reason, "the reason must name the changed path"
    assert (
        manifest_receipt_mismatch(
            recorded, resolve_cargo_home({"CARGO_HOME": cargo_home}), wanted
        )
        is None
    ), "the untouched root entry must stay reusable"


def test_receipt_round_trips_through_atomic_write(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """The written document reloads to the same evidence."""
    receipt = receipt_for(synthetic_repo, cargo_home)
    path = tmp_path / "state" / "receipt.json"

    write_receipt(receipt, path)

    assert load_receipt(path) == receipt, (
        "the receipt must round-trip without losing an input"
    )
    assert not list(path.parent.glob("*.tmp")), (
        "the atomic write must leave no temporary file behind"
    )


def test_a_missing_receipt_is_reported(tmp_path: Path) -> None:
    """An absent receipt is a named error, never empty evidence."""
    with pytest.raises(ReceiptError, match="does not exist"):
        load_receipt(tmp_path / "absent.json")


def test_a_malformed_receipt_is_reported(tmp_path: Path) -> None:
    """A tampered or truncated document is refused rather than guessed at."""
    path = tmp_path / "receipt.json"
    path.write_text("{not json", encoding="utf-8")

    with pytest.raises(ReceiptError, match="not valid JSON"):
        load_receipt(path)


def test_a_wrong_schema_version_is_reported(
    synthetic_repo: Path, cargo_home: str, tmp_path: Path
) -> None:
    """A receipt from an incompatible helper is not interpreted."""
    document = json.loads(
        json.dumps(dataclasses.asdict(receipt_for(synthetic_repo, cargo_home)))
    )
    document["schema_version"] = RECEIPT_SCHEMA_VERSION + 1
    path = tmp_path / "receipt.json"
    path.write_text(json.dumps(document), encoding="utf-8")

    with pytest.raises(ReceiptError, match="schema version"):
        load_receipt(path)


def test_a_receipt_that_is_not_an_object_is_reported(tmp_path: Path) -> None:
    """A JSON array is not a receipt, however well-formed."""
    path = tmp_path / "receipt.json"
    path.write_text("[]", encoding="utf-8")

    with pytest.raises(ReceiptError, match="not a JSON object"):
        load_receipt(path)


def test_a_receipt_without_a_cargo_home_is_reported(tmp_path: Path) -> None:
    """A document missing a required string field is refused by name."""
    path = tmp_path / "receipt.json"
    path.write_text(
        json.dumps({"schema_version": RECEIPT_SCHEMA_VERSION, "manifests": []}),
        encoding="utf-8",
    )

    with pytest.raises(ReceiptError, match="cargo_home"):
        load_receipt(path)


def test_a_receipt_with_a_non_table_manifest_entry_is_reported(
    tmp_path: Path,
) -> None:
    """A manifest entry must be a table, not a string."""
    path = tmp_path / "receipt.json"
    path.write_text(
        json.dumps({
            "schema_version": RECEIPT_SCHEMA_VERSION,
            "cargo_home": str(tmp_path / "cargo-home"),
            "manifests": ["Cargo.toml"],
        }),
        encoding="utf-8",
    )

    with pytest.raises(ReceiptError, match="not a table"):
        load_receipt(path)


def test_a_receipt_without_a_manifest_list_is_reported(tmp_path: Path) -> None:
    """A document whose manifests field is not a list is refused."""
    path = tmp_path / "receipt.json"
    path.write_text(
        json.dumps({
            "schema_version": RECEIPT_SCHEMA_VERSION,
            "cargo_home": str(tmp_path / "cargo-home"),
            "manifests": "Cargo.toml",
        }),
        encoding="utf-8",
    )

    with pytest.raises(ReceiptError, match="no manifest list"):
        load_receipt(path)


def test_the_receipt_uses_repository_relative_posix_paths(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """No absolute path in the receipt ties it to one machine."""
    receipt = receipt_for(synthetic_repo, cargo_home)

    for entry in receipt.manifests:
        assert not Path(entry.manifest).is_absolute(), (
            "a manifest path must be repository-relative"
        )
        assert not Path(entry.lockfile).is_absolute(), (
            "a lockfile path must be repository-relative"
        )
        assert "\\" not in entry.manifest, (
            "the recorded manifest path must render with forward slashes"
        )
