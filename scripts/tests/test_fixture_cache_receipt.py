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
    INVOCATION_TAG_ENV_VAR,
    RECEIPT_SCHEMA_VERSION,
    cache_environment,
    manifest_digest,
    manifest_receipt_mismatch,
    receipt_mismatch,
    resolve_cargo_home,
)
from fixture_cache_receipt_io import ReceiptError, load_receipt, write_receipt
from fixture_cache_test_support import environment_for, receipt_for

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


@pytest.mark.parametrize(
    ("relative", "reason"),
    [("fixtures/alpha/Cargo.toml", "manifest"), ("Cargo.lock", "lockfile")],
)
def test_a_changed_input_invalidates_the_receipt(
    synthetic_repo: Path, cargo_home: str, relative: str, reason: str
) -> None:
    """A manifest or lockfile edit changes what `--locked` may resolve."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    edited = synthetic_repo / relative
    edited.write_text(edited.read_text() + "\n# edit\n", encoding="utf-8")

    mismatch = receipt_mismatch(recorded, receipt_for(synthetic_repo, cargo_home))

    assert mismatch is not None, f"a changed {reason} must invalidate the receipt"
    assert reason in mismatch, "the diagnostic must name the changed input"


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


def test_a_changed_workspace_manifest_invalidates_the_per_manifest_evidence(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A path-dependency manifest is part of every fixture's resolution."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(
        synthetic_repo, synthetic_repo / "fixtures/alpha/Cargo.toml"
    )
    root_manifest = synthetic_repo / "Cargo.toml"
    root_manifest.write_text(
        root_manifest.read_text() + "\n# dependency edit\n", encoding="utf-8"
    )

    reason = manifest_receipt_mismatch(
        recorded, environment_for(synthetic_repo, cargo_home), wanted
    )

    assert reason is not None, (
        "a changed workspace manifest must invalidate a fixture's evidence"
    )
    assert "workspace" in reason, "the reason must name the dependency input"


def test_a_changed_cargo_config_invalidates_the_evidence(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """Source replacement and registry settings are part of the resolution."""
    config = synthetic_repo / ".cargo" / "config.toml"
    config.parent.mkdir()
    config.write_text("[net]\noffline = true\n", encoding="utf-8")
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")
    config.write_text("[net]\noffline = false\n", encoding="utf-8")

    reason = manifest_receipt_mismatch(
        recorded, environment_for(synthetic_repo, cargo_home), wanted
    )

    assert reason == "Cargo configuration changed", (
        "a changed Cargo configuration must invalidate the receipt"
    )


def test_a_changed_invocation_token_invalidates_the_evidence(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A receipt from another invocation cannot be reused by name alone."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")
    other = cache_environment(
        synthetic_repo,
        {"CARGO_HOME": cargo_home, INVOCATION_TAG_ENV_VAR: "another-invocation"},
    )

    reason = manifest_receipt_mismatch(recorded, other, wanted)

    assert reason is not None, "a different invocation token must invalidate"
    assert "token" in reason, "the reason must name the changed token"


def test_per_manifest_evidence_accepts_a_covering_receipt(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A setup command reuses the entry for exactly its own manifest."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    wanted = manifest_digest(synthetic_repo, synthetic_repo / "Cargo.toml")

    reason = manifest_receipt_mismatch(
        recorded,
        environment_for(synthetic_repo, cargo_home),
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
        without_root, environment_for(synthetic_repo, cargo_home), wanted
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
        environment_for(synthetic_repo, cargo_home),
        manifest_digest(synthetic_repo, synthetic_repo / "fixtures/alpha/Cargo.toml"),
    )

    assert reason is not None, "a moved lockfile path must invalidate the entry"
    assert "lockfile path" in reason, "the reason must name the changed path"
    assert (
        manifest_receipt_mismatch(
            recorded, environment_for(synthetic_repo, cargo_home), wanted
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


def test_a_receipt_that_is_not_utf8_is_reported(tmp_path: Path) -> None:
    """Invalid bytes are a receipt error, not a raw decoding failure."""
    path = tmp_path / "receipt.json"
    path.write_bytes(b"\xff\xfe{}")

    with pytest.raises(ReceiptError, match="could not be read"):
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
        json.dumps({
            "schema_version": RECEIPT_SCHEMA_VERSION,
            "invocation_token": "token",
            "workspace_sha256": "0" * 64,
            "config_sha256": "0" * 64,
            "manifests": [],
        }),
        encoding="utf-8",
    )

    with pytest.raises(ReceiptError, match="cargo_home"):
        load_receipt(path)


@pytest.mark.parametrize(
    ("manifests", "match"),
    [(["Cargo.toml"], "not a table"), ("Cargo.toml", "no manifest list")],
)
def test_a_malformed_manifests_field_is_reported(
    tmp_path: Path, manifests: object, match: str
) -> None:
    """The manifests field must be a list of tables."""
    path = tmp_path / "receipt.json"
    path.write_text(
        json.dumps({
            "schema_version": RECEIPT_SCHEMA_VERSION,
            "invocation_token": "token",
            "cargo_home": str(tmp_path / "cargo-home"),
            "workspace_sha256": "0" * 64,
            "config_sha256": "0" * 64,
            "manifests": manifests,
        }),
        encoding="utf-8",
    )

    with pytest.raises(ReceiptError, match=match):
        load_receipt(path)


def test_the_cargo_home_defaults_under_home(tmp_path: Path) -> None:
    """Without CARGO_HOME, Cargo uses $HOME/.cargo."""
    home = tmp_path / "home"
    home.mkdir()

    resolved = resolve_cargo_home({"HOME": str(home)})

    assert resolved == (home / ".cargo").resolve(), (
        "the default Cargo home must resolve under HOME"
    )


def test_a_recorded_schema_version_change_invalidates_the_receipt(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A receipt from a different schema is not interpreted as current."""
    expected = receipt_for(synthetic_repo, cargo_home)
    older = dataclasses.replace(expected, schema_version=RECEIPT_SCHEMA_VERSION - 1)

    reason = receipt_mismatch(older, expected)

    assert reason is not None, "a schema mismatch must invalidate the receipt"
    assert "schema version" in reason, "the reason must name the schema"


def test_per_manifest_evidence_rejects_a_changed_manifest(
    synthetic_repo: Path, cargo_home: str
) -> None:
    """A manifest edit after validation invalidates its own entry."""
    recorded = receipt_for(synthetic_repo, cargo_home)
    manifest = synthetic_repo / "fixtures/alpha/Cargo.toml"
    manifest.write_text(manifest.read_text() + "# edit\n", encoding="utf-8")

    reason = manifest_receipt_mismatch(
        recorded,
        environment_for(synthetic_repo, cargo_home),
        manifest_digest(synthetic_repo, manifest),
    )

    assert reason is not None, "a changed manifest must invalidate its entry"
    assert "manifest" in reason, "the reason must name the changed input"


def test_a_receipt_that_cannot_be_read_is_reported(tmp_path: Path) -> None:
    """A directory is not a receipt, and the error names it."""
    with pytest.raises(ReceiptError, match="could not be read"):
        load_receipt(tmp_path)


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
