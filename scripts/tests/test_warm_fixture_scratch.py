"""Scratch-fixture staging tests for rebuild invalidation and feature addition."""

from pathlib import Path

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_staging import (
    extract_documented_build_script,
    stage_addition_fixture,
    stage_rebuild_fixture,
)

REPO_ROOT = Path(__file__).resolve().parents[2]

_MANIFEST = "\n".join([
    "[package]",
    'name = "scratch-fixture"',
    'version = "0.1.0"',
    'edition = "2024"',
    "[dependencies]",
    'local = { path = "../../../shared" }',
    "",
])


def _fixture_dir(root: Path, name: str) -> Path:
    """Return the fixture directory for *name* under a synthetic workspace."""
    return root / "crates" / "rstest-bdd" / "tests" / "fixtures" / name


def _write_rebuild_source(root: Path) -> Path:
    """Write a synthetic rebuild-invalidation fixture with generated artefacts."""
    source = _fixture_dir(root, "rebuild_invalidation")
    features = source / "tests" / "features"
    features.mkdir(parents=True)
    (source / "Cargo.toml").write_text(_MANIFEST, encoding="utf-8")
    (features / "invalidation.feature").write_text("Feature: invalidation\n", "utf-8")
    stale = source / "target" / "debug"
    stale.mkdir(parents=True)
    (stale / "artefact.txt").write_text("not a build input", encoding="utf-8")
    return source


def _write_docs(root: Path) -> None:
    """Write a minimal users' guide with the documented build-script example."""
    guide = root / "docs" / "users-guide.md"
    guide.parent.mkdir(parents=True)
    guide.write_text(
        "# Guide\n\n<!-- tested-example: scenarios-build-script -->\n\n"
        '```rust\nfn main() {\n    println!("guide");\n}\n```\n',
        encoding="utf-8",
    )


def test_rebuild_staging_rewrites_manifest_and_skips_generated_target(
    tmp_path: Path,
) -> None:
    """The scratch fixture gets absolute path deps and no copied target dir."""
    root = tmp_path / "repo"
    source = _write_rebuild_source(root)
    shared = tmp_path / "shared-target"
    scratch_dir = shared / "tests" / "rebuild-invalidation" / "fixture"
    scratch_dir.mkdir(parents=True)
    (scratch_dir / "stale.txt").write_text("old", encoding="utf-8")

    staged = stage_rebuild_fixture(root, shared)

    assert staged == scratch_dir, "the scratch fixture uses the lexical layout"
    assert not (staged / "stale.txt").exists(), "a prior scratch tree is replaced"
    assert not (staged / "target").exists(), "source target dirs must not be copied"
    manifest = (staged / "Cargo.toml").read_text(encoding="utf-8")
    expected = str((source / "../../../shared").resolve())
    assert f'path = "{expected}"' in manifest, (
        "relative path dependencies must be rewritten to absolute paths"
    )
    assert '"..' not in manifest, "no relative path may survive in the scratch manifest"
    assert (staged / "tests" / "features" / "invalidation.feature").read_text(
        encoding="utf-8"
    ) == "Feature: invalidation\n", "the invalidation feature is restored"
    assert not list(shared.rglob(".stamp")), "staging must not write a stamp"
    assert (source / "Cargo.toml").read_text(encoding="utf-8") == _MANIFEST, (
        "the source fixture must remain untouched"
    )


def test_addition_staging_removes_added_feature_and_writes_build_script(
    tmp_path: Path,
) -> None:
    """The addition fixture resets the feature and restores the build script."""
    root = tmp_path / "repo"
    _write_docs(root)
    source = _fixture_dir(root, "feature_addition")
    features = source / "tests" / "features"
    features.mkdir(parents=True)
    (source / "Cargo.toml").write_text(_MANIFEST, encoding="utf-8")
    (features / "baseline.feature").write_text("Feature: baseline\n", "utf-8")
    (features / "zzz_added.feature").write_text("Feature: added\n", "utf-8")
    (source / "build.rs").write_text("fn main() { /* stale */ }\n", "utf-8")
    (source / "target").mkdir()
    (source / "target" / "artefact").write_text("skip", encoding="utf-8")

    staged = stage_addition_fixture(root, tmp_path / "shared-target")

    assert not (staged / "tests" / "features" / "zzz_added.feature").exists(), (
        "the added feature must be removed before warming"
    )
    assert (staged / "tests" / "features" / "baseline.feature").is_file(), (
        "the baseline feature remains part of the fixture"
    )
    expected_script = extract_documented_build_script(root / "docs" / "users-guide.md")
    assert (staged / "build.rs").read_text(encoding="utf-8") == expected_script, (
        "the documented build script must overwrite any fixture copy"
    )
    assert ".." not in (staged / "Cargo.toml").read_text(encoding="utf-8"), (
        "the addition manifest must be rewritten to absolute paths"
    )
    assert not (staged / "target").exists(), "generated target dirs are skipped"
    assert not list((tmp_path / "shared-target").rglob(".stamp")), (
        "addition staging must never write a stamp"
    )


def test_scratch_staging_rejects_manifest_without_relative_paths(
    tmp_path: Path,
) -> None:
    """A fixture manifest without relative path dependencies is rejected."""
    root = tmp_path / "repo"
    source = _fixture_dir(root, "rebuild_invalidation")
    features = source / "tests" / "features"
    features.mkdir(parents=True)
    (source / "Cargo.toml").write_text(
        '[package]\nname = "fixed"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    (features / "invalidation.feature").write_text("Feature: x\n", encoding="utf-8")
    with pytest.raises(WarmupError, match="no relative path dependencies"):
        stage_rebuild_fixture(root, tmp_path / "target")


def test_real_scratch_fixtures_stage_without_stamps_or_relative_paths(
    tmp_path: Path,
) -> None:
    """The repository's real fixtures stage cleanly into a disposable target."""
    shared = tmp_path / "target"
    rebuild = stage_rebuild_fixture(REPO_ROOT, shared)
    addition = stage_addition_fixture(REPO_ROOT, shared)

    for scratch in (rebuild, addition):
        manifest = (scratch / "Cargo.toml").read_text(encoding="utf-8")
        assert '"..' not in manifest, (
            "real scratch manifests must have no relative paths"
        )
        assert (scratch / "Cargo.lock").is_file(), "the fixture lockfile is copied"
    assert not (addition / "tests" / "features" / "zzz_added.feature").exists(), (
        "the real added feature must be removed"
    )
    assert (addition / "build.rs").read_text(encoding="utf-8") == (
        extract_documented_build_script(REPO_ROOT / "docs" / "users-guide.md")
    ), "the real build script must match the guide example"
    assert not list(shared.rglob(".stamp")), "real staging writes no stamp"
