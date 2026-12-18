"""Staging contract tests for trybuild projects, support files and Tokio source."""

from pathlib import Path

import pytest
from warm_fixture_errors import WarmupError
from warm_fixture_manifest import MAIN_RS_BYTES, render_trybuild_manifest
from warm_fixture_recipes_trybuild import TRYBUILD_PACKAGES, trybuild_inputs
from warm_fixture_staging import (
    TrybuildPaths,
    extract_documented_build_script,
    remove_file,
    stage_tokio_positive_source,
    stage_trybuild_project,
)

REPO_ROOT = Path(__file__).resolve().parents[2]

SUPPORT_EXPECTATIONS = {
    "rstest-bdd": (
        "unclosed_docstring.feature",
        "invalid_utf8.feature",
    ),
    "gpui": ("basic.feature", "fallible_outline.feature"),
    "tokio": (
        "basic.feature",
        "scenarios_harness_tokio_default.feature",
        "scenarios_multi_fallback.feature",
        "empty_policy_e002.feature",
    ),
    "server": (),
}


@pytest.mark.parametrize("family", list(TRYBUILD_PACKAGES))
def test_trybuild_staging_writes_only_safe_build_inputs(
    family: str, tmp_path: Path
) -> None:
    """Each real family stages a clean generated project with its support files."""
    inputs = trybuild_inputs(REPO_ROOT, family)
    _, crate_name, support = TRYBUILD_PACKAGES[family]
    paths = TrybuildPaths(target_root=tmp_path / "target", crate_name=crate_name)
    stale = paths.crate_dir / "stale.txt"
    stale.parent.mkdir(parents=True)
    stale.write_text("old", encoding="utf-8")

    crate_dir = stage_trybuild_project(inputs, paths, support)

    assert crate_dir == paths.crate_dir, "staging must use the generated crate dir"
    assert not stale.exists(), "an existing generated crate directory is replaced"
    assert (crate_dir / "Cargo.toml").read_text(encoding="utf-8") == (
        render_trybuild_manifest(inputs)
    ), "the staged manifest must be the validated generated manifest"
    assert (crate_dir / "main.rs").read_bytes() == MAIN_RS_BYTES, (
        "the inert binary source must match trybuild's exact bytes"
    )
    assert (crate_dir / "Cargo.lock").read_bytes() == (
        REPO_ROOT / "Cargo.lock"
    ).read_bytes(), "the workspace lockfile must be copied verbatim"
    for name in SUPPORT_EXPECTATIONS[family]:
        assert (crate_dir / name).is_file(), f"support feature {name} must be staged"
    if family == "rstest-bdd":
        workspace_features = paths.child_target / "features"
        assert (workspace_features / "async_scenario.feature").is_file(), (
            "the core trybuild workspace must receive the full feature tree"
        )
        assert (crate_dir / "invalid_utf8.feature").read_bytes() == (
            inputs.source_dir / "tests" / "fixtures_macros" / "invalid_utf8.feature.bin"
        ).read_bytes(), "the non-UTF-8 feature must be copied byte-for-byte"
        auto = sorted(
            path.relative_to(crate_dir / "tests" / "features" / "auto")
            for path in (crate_dir / "tests" / "features" / "auto").rglob("*.feature")
        )
        assert auto, (
            "auto-discovered features must be stripped under tests/features/auto"
        )
    if family == "gpui":
        assert (
            crate_dir / "tests" / "features" / "auto" / "basic.feature"
        ).is_file(), "GPUI auto features must be staged under tests/features/auto"
    assert not list(paths.target_root.rglob(".stamp")), (
        "warm-up staging must never write a preparation stamp"
    )
    assert [path.name for path in crate_dir.iterdir() if path.suffix == ".rs"] == [
        "main.rs"
    ], "no fixture or test source may be copied into the generated crate"


def test_trybuild_staging_rejects_unknown_support_and_missing_lock(
    tmp_path: Path,
) -> None:
    """Staging failures are named instead of silently writing partial support."""
    inputs = trybuild_inputs(REPO_ROOT, "rstest-bdd")
    paths = TrybuildPaths(target_root=tmp_path / "target", crate_name="bad")
    with pytest.raises(WarmupError, match="unknown trybuild support family"):
        stage_trybuild_project(inputs, paths, "unknown")
    broken_dir = tmp_path / "broken"
    broken_dir.mkdir()
    manifest = broken_dir / "Cargo.toml"
    manifest.write_text(
        '[package]\nname = "broken"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    broken = type(inputs)(
        workspace_manifest=broken_dir / "Cargo.toml",
        source_manifest=manifest,
        source_dir=broken_dir,
        project_name="broken-tests",
        has_lib=False,
    )
    with pytest.raises(WarmupError, match="cannot copy workspace lockfile"):
        stage_trybuild_project(
            broken,
            TrybuildPaths(target_root=tmp_path / "target2", crate_name="broken"),
            "server",
        )


def _write_guide(path: Path, *, marker: bool = True, closed: bool = True) -> Path:
    """Write a users' guide containing a documented Rust example."""
    text = "# Guide\n"
    if marker:
        text += "<!-- tested-example: scenarios-build-script -->\n\n"
    text += "```rust\nfn main() {}\n"
    if closed:
        text += "```\n"
    path.write_text(text, encoding="utf-8")
    return path


def test_documented_build_script_extracts_exact_rust_body(tmp_path: Path) -> None:
    """The documented Rust fence is extracted exactly or reported as an error."""
    guide = _write_guide(tmp_path / "guide.md")
    assert extract_documented_build_script(guide) == "fn main() {}\n", (
        "the fenced body must be returned with a trailing newline"
    )
    with pytest.raises(WarmupError, match="marker missing"):
        extract_documented_build_script(_write_guide(tmp_path / "a.md", marker=False))
    with pytest.raises(WarmupError, match="unterminated rust example"):
        extract_documented_build_script(_write_guide(tmp_path / "b.md", closed=False))
    with pytest.raises(WarmupError, match="cannot read users guide"):
        extract_documented_build_script(tmp_path / "missing.md")


def test_real_documented_build_script_matches_guide(tmp_path: Path) -> None:
    """The repository's documented example extracts to the expected build script."""
    script = extract_documented_build_script(REPO_ROOT / "docs" / "users-guide.md")
    assert script.startswith("fn main() {"), "the build script starts with main"
    assert "cargo::rerun-if-changed=tests/features" in script, (
        "the extracted build script keeps its rerun directive"
    )
    assert script.endswith("\n"), "the script ends with a newline"


def _write_tokio_source(root: Path, content: str) -> Path:
    """Write a synthetic Tokio macro_compile source."""
    path = root / "crates" / "rstest-bdd-harness-tokio" / "tests" / "macro_compile.rs"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    return path


def test_tokio_positive_source_extracts_and_removes_only_positive_test(
    tmp_path: Path,
) -> None:
    """Only the exact positive raw string is staged, and cleanup removes it."""
    root = tmp_path / "repo"
    _write_tokio_source(
        root,
        'const TEST_MODE_POSITIVE: &str = r#"fn positive() {}"#;\n'
        'const TEST_MODE_NEGATIVE: &str = r#"fn negative() {}"#;\n',
    )
    generated = tmp_path / "generated"
    path = stage_tokio_positive_source(root, generated)
    assert path == generated / "tests" / "generated_harness_blocks.rs", (
        "the positive source must be written at the test source path"
    )
    assert path.read_text(encoding="utf-8") == "fn positive() {}", (
        "the positive raw string body must be written unchanged"
    )
    assert not (path.parent / "generated_harness_blocks_negative.rs").exists(), (
        "the negative diagnostic source must not be staged"
    )
    remove_file(path)
    assert not path.exists(), "cleanup must remove the generated source"
    remove_file(path)


def test_tokio_positive_source_reports_missing_boundaries(tmp_path: Path) -> None:
    """Missing markers and unclosed raw strings are named warm-up errors."""
    root = tmp_path / "repo"
    _write_tokio_source(root, 'const OTHER: &str = "x";\n')
    with pytest.raises(WarmupError, match="TEST_MODE_POSITIVE missing"):
        stage_tokio_positive_source(root, tmp_path / "out")
    _write_tokio_source(root, 'const TEST_MODE_POSITIVE: &str = r#"unclosed;\n')
    with pytest.raises(WarmupError, match="no closing raw string"):
        stage_tokio_positive_source(root, tmp_path / "out2")
    missing = tmp_path / "missing-root"
    with pytest.raises(WarmupError, match="cannot read Tokio macro compile source"):
        stage_tokio_positive_source(missing, tmp_path / "out3")


def test_real_tokio_positive_source_is_generated_without_negative_file(
    tmp_path: Path,
) -> None:
    """The real positive generated file is staged alone and removes cleanly."""
    generated = tmp_path / "generated"
    path = stage_tokio_positive_source(REPO_ROOT, generated)
    text = path.read_text(encoding="utf-8")
    assert text.startswith("//! Generated scenarios that must type-check"), (
        "the real positive generated source must be staged unchanged"
    )
    assert sorted(item.name for item in generated.rglob("*")) == [
        "generated_harness_blocks.rs",
        "tests",
    ], "no negative source or test harness file may be written"
    remove_file(path)
    assert not path.exists(), "cleanup must remove the real generated source"
