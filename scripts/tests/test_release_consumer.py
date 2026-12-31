"""Consumer workspace generation for the release floor matrix.

The consumers are the resolution boundary under test, so their generated
manifests, resolver configuration and candidate substitutions are asserted
directly: a wrong default-features flag or a missing patch would make a case
test a different crate than the one the release ships.
"""

import typing as typ

from release_archives import inspect_archive
from release_candidate_support import ManifestSpec, write_crate
from release_consumer import (
    AS_CONSUMER,
    Case,
    CliArchive,
    Substitution,
    write_cli_workspace,
    write_consumer,
)

if typ.TYPE_CHECKING:
    from pathlib import Path

    import pytest


def _case(*, source: str = "candidate") -> Case:
    """Return a small case with one default and one no-default root."""
    return Case(
        name="demo-case",
        floor="1.88",
        roots=(
            ("rstest-bdd", "=0.7.0", ("diagnostics",), True),
            ("rstest-bdd-patterns", "=0.7.0", (), False),
        ),
        source=source,
        canary="fn main() {}\n",
        fixtures=(("features/demo.feature", "Feature: Demo\n"),),
    )


def test_write_consumer_renders_manifest_and_substitution(tmp_path: Path) -> None:
    """The consumer declares both roots, resolver 2, allow policy and patches."""
    archive_dir = tmp_path / "archives"
    archives = {
        name: inspect_archive(write_crate(archive_dir, ManifestSpec(name)))
        for name in ("rstest-bdd", "rstest-bdd-patterns")
    }
    directory = tmp_path / "consumer"

    write_consumer(
        directory,
        _case(),
        AS_CONSUMER,
        Substitution(archives, "file:///candidates"),
    )

    manifest = (directory / "Cargo.toml").read_text(encoding="utf-8")
    expected_parts = (
        'resolver = "2"',
        (
            'rstest-bdd = { version = "=0.7.0", default-features = true, '
            'features = ["diagnostics"] }'
        ),
        'rstest-bdd-patterns = { version = "=0.7.0", default-features = false }',
        "[patch.crates-io]",
        'rstest-bdd = { git = "file:///candidates" }',
        'unused_crate_dependencies = "deny"',
    )
    for part in expected_parts:
        assert part in manifest, (part, manifest)
    assert "[lints.cargo]" not in manifest, (
        "Cargo 1.88 stable has no [lints.cargo] table"
    )
    config = (directory / ".cargo" / "config.toml").read_text(encoding="utf-8")
    assert 'incompatible-rust-versions = "allow"' in config, config
    assert (directory / "features" / "demo.feature").is_file(), "fixtures are written"


def test_write_cli_workspace_copies_member_and_patches_siblings(tmp_path: Path) -> None:
    """The CLI workspace has the unpacked member and a sibling patch table."""
    archive_dir = tmp_path / "archives"
    path = write_crate(archive_dir, ManifestSpec("rstest-bdd"))
    archive = inspect_archive(path)
    archive_root = tmp_path / "unpacked"
    member = archive_root / "cargo-bdd-0.7.0"
    (member / "src").mkdir(parents=True)
    (member / "Cargo.toml").write_text(
        '[package]\nname = "cargo-bdd"\nversion = "0.7.0"\n', encoding="utf-8"
    )
    directory = tmp_path / "cli-workspace"

    write_cli_workspace(
        directory,
        archive=CliArchive(archive_root, "cargo-bdd-0.7.0"),
        substitution=Substitution({"rstest-bdd": archive}, "file:///candidates"),
        mode=AS_CONSUMER,
    )

    manifest = (directory / "Cargo.toml").read_text(encoding="utf-8")
    assert 'members = ["cargo-bdd-0.7.0"]' in manifest, manifest
    assert 'rstest-bdd = { git = "file:///candidates" }' in manifest, manifest
    assert (directory / "cargo-bdd-0.7.0" / "Cargo.toml").is_file(), (
        "the member is copied beside the workspace manifest"
    )


def test_gpui_prerequisites_report_missing_x11_headers(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A host with the pkg-config modules but no X11 headers is refused."""
    import shutil as shutil_module

    import release_runner

    class _OkOutcome:
        """A successful command outcome for prerequisite probes."""

        is_success = True

    monkeypatch.setattr(release_runner, "_gpui_x11_headers_present", lambda: False)
    monkeypatch.setattr(
        release_runner, "run_command", lambda args, timeout: _OkOutcome()
    )
    monkeypatch.setattr(shutil_module, "which", lambda name: "/bin/pkg-config")

    missing = release_runner.gpui_native_prerequisites()

    assert any("X11 headers" in item for item in missing), missing


def test_gpui_prerequisites_accept_probed_modules_with_headers(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The probed modules plus X11 headers satisfy the prerequisite check."""
    import shutil as shutil_module

    import release_runner

    class _OkOutcome:
        """A successful command outcome for prerequisite probes."""

        is_success = True

    monkeypatch.setattr(release_runner, "_gpui_x11_headers_present", lambda: True)
    monkeypatch.setattr(
        release_runner, "run_command", lambda args, timeout: _OkOutcome()
    )
    monkeypatch.setattr(shutil_module, "which", lambda name: "/bin/pkg-config")

    missing = release_runner.gpui_native_prerequisites()
    assert missing == [], f"a complete host reports no missing prerequisites: {missing}"
