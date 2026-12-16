"""Manifest error paths and command-line contract for the example checker.

The checker reports a missing or unreadable example manifest instead of
skipping it, and its exit status is the gate's verdict. These tests exercise
both halves through the public entry points.
"""

import os
import subprocess  # ruff: ignore[suspicious-subprocess-import] - tests invoke the trusted local checker.
import sys
from pathlib import Path

from check_example_imports import check_example_imports, manifest_violations
from example_import_cases import (
    CRATE_ROOT_SOURCE,
    FACADE_MANIFEST,
    PRELUDE_SOURCE,
    write_example,
)

CHECKER = "scripts/check_example_imports.py"
REPOSITORY = Path(__file__).resolve().parents[2]


def _manifest_error_tree(root: Path, manifest: str | None) -> None:
    """Write one example crate whose manifest is *manifest*, if any."""
    (root / "Cargo.toml").write_text("[workspace]\n", encoding="utf-8")
    crate = root / "examples" / "broken"
    (crate / "tests").mkdir(parents=True)
    (crate / "tests" / "steps.rs").write_text(PRELUDE_SOURCE, encoding="utf-8")
    if manifest is not None:
        (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")


def test_reports_an_example_without_a_manifest(tmp_path: Path) -> None:
    """A missing manifest is named rather than skipped."""
    _manifest_error_tree(tmp_path, None)

    violations = check_example_imports(tmp_path)

    assert any("example crate has no manifest" in v for v in violations), (
        "a missing Cargo.toml should be reported"
    )


def test_reports_an_unparsable_manifest(tmp_path: Path) -> None:
    """Malformed TOML is reported instead of raising."""
    _manifest_error_tree(tmp_path, "this is not = valid toml\n")

    violations = check_example_imports(tmp_path)

    assert any("could not be read" in v for v in violations), (
        "a malformed manifest should be reported"
    )


def test_reports_an_unreadable_manifest(tmp_path: Path) -> None:
    """A manifest that cannot be read as text is reported."""
    (tmp_path / "Cargo.toml").write_text("[workspace]\n", encoding="utf-8")
    crate = tmp_path / "examples" / "broken"
    (crate / "tests").mkdir(parents=True)
    (crate / "tests" / "steps.rs").write_text(PRELUDE_SOURCE, encoding="utf-8")
    (crate / "Cargo.toml").write_bytes(b"\xff\xfe")

    violations = check_example_imports(tmp_path)

    assert any("could not be read" in v for v in violations), (
        "an undecodable manifest should be reported"
    )


def test_manifest_violations_never_raise_for_a_missing_manifest(
    tmp_path: Path,
) -> None:
    """The manifest half returns a diagnosis rather than propagating."""
    _manifest_error_tree(tmp_path, None)

    assert manifest_violations(tmp_path), "the manifest half should report the gap"


def _run_checker(root: Path) -> subprocess.CompletedProcess[str]:
    """Run the checker from *root*, which must contain a copy of the script."""
    # The child needs the repository's helper modules on its import path; the
    # environment change is confined to the child process.
    env = dict(os.environ)
    env["PYTHONPATH"] = str(REPOSITORY / "scripts")
    return subprocess.run(  # ruff: ignore[subprocess-without-shell-equals-true] - argv is this test's own command.
        [sys.executable, CHECKER],
        cwd=root,
        env=env,
        capture_output=True,
        check=False,
        text=True,
    )


def _copy_checker(root: Path) -> None:
    """Copy the checker script so it resolves *root* as its repository."""
    target = root / CHECKER
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        (REPOSITORY / CHECKER).read_text(encoding="utf-8"), encoding="utf-8"
    )


def test_command_line_exits_zero_for_a_compliant_tree(tmp_path: Path) -> None:
    """A compliant tree exits 0 with empty stderr."""
    write_example(tmp_path, "ok", FACADE_MANIFEST, {"tests/steps.rs": PRELUDE_SOURCE})
    _copy_checker(tmp_path)

    result = _run_checker(tmp_path)

    assert result.returncode == 0, result.stderr
    assert not result.stderr, "a compliant tree should print nothing"


def test_command_line_reports_violations_and_exits_one(tmp_path: Path) -> None:
    """A violating tree exits 1 and names the violation on stderr."""
    write_example(
        tmp_path,
        "bad",
        FACADE_MANIFEST,
        {"tests/steps.rs": CRATE_ROOT_SOURCE},
    )
    _copy_checker(tmp_path)

    result = _run_checker(tmp_path)

    assert result.returncode == 1, "a violation should fail the gate"
    assert "crate root" in result.stderr, "the violation should be printed"


def test_command_line_exits_one_for_an_empty_tree(tmp_path: Path) -> None:
    """An empty tree exits 1 and reports the empty scan."""
    _copy_checker(tmp_path)

    result = _run_checker(tmp_path)

    assert result.returncode == 1, "an empty scan should fail the gate"
    assert "found no example crates" in result.stderr, (
        "the empty scan should be reported"
    )


def test_reports_an_unreadable_workspace_manifest(tmp_path: Path) -> None:
    """A malformed workspace manifest is named rather than silently ignored."""
    write_example(tmp_path, "ok", FACADE_MANIFEST, {"tests/steps.rs": PRELUDE_SOURCE})
    (tmp_path / "Cargo.toml").write_text("not = valid toml\n", encoding="utf-8")

    violations = check_example_imports(tmp_path)

    assert any("Cargo.toml: could not be read" in v for v in violations), (
        "the workspace manifest should be reported"
    )


def test_command_line_exits_one_for_an_unreadable_workspace_manifest(
    tmp_path: Path,
) -> None:
    """The CLI fails when the workspace manifest cannot be read."""
    write_example(tmp_path, "ok", FACADE_MANIFEST, {"tests/steps.rs": PRELUDE_SOURCE})
    (tmp_path / "Cargo.toml").write_text("not = valid toml\n", encoding="utf-8")
    _copy_checker(tmp_path)

    result = _run_checker(tmp_path)

    assert result.returncode == 1, "an unreadable workspace manifest should fail"
    assert "could not be read" in result.stderr, "the failure should be named"
