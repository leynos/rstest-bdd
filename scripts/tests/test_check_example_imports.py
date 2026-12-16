"""Manifest-side tests for the example import checker."""

from pathlib import Path

import pytest
from check_example_imports import check_example_imports
from example_import_cases import (
    FACADE_MANIFEST,
    INHERITED_TEST_MACROS_MANIFEST,
    MACROS_MANIFEST,
    PRELUDE_SOURCE,
    RENAMED_FACADE_MANIFEST,
    RENAMED_MACROS_MANIFEST,
    RENAMED_TEST_MACROS_MANIFEST,
    TARGET_MACROS_MANIFEST,
    TARGET_TEST_MACROS_MANIFEST,
    TEST_MACROS_MANIFEST,
    WORKSPACE_MANIFEST,
    write_example,
)
from example_sources import MACROS_CRATE, TEST_MACROS_CRATE, step_attribute_sources

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]


def test_passes_for_facade_only_example(tmp_path: Path) -> None:
    """A manifest and source that reach only the facade should pass."""
    write_example(
        tmp_path, "compliant", FACADE_MANIFEST, {"tests/steps.rs": PRELUDE_SOURCE}
    )

    assert not check_example_imports(tmp_path), "a compliant example should pass"


def test_reports_macros_dependency(tmp_path: Path) -> None:
    """A manifest declaring the macro crate should be named in the report."""
    write_example(
        tmp_path, "violating", MACROS_MANIFEST, {"tests/steps.rs": PRELUDE_SOURCE}
    )

    violations = check_example_imports(tmp_path)

    assert len(violations) == 1, "only the manifest should be at fault"
    assert "Cargo.toml" in violations[0], "the manifest should be identified"
    assert MACROS_CRATE in violations[0], "the offending dependency should be named"


@pytest.mark.parametrize(
    ("example", "manifest", "reason"),
    [
        (
            "renamed",
            RENAMED_MACROS_MANIFEST,
            "the resolved package name should be reported, not the local alias",
        ),
        (
            "target-table",
            TARGET_MACROS_MANIFEST,
            "a target-specific dependency table is not an escape hatch",
        ),
    ],
)
def test_reports_macros_dependency_in_any_spelling(
    tmp_path: Path, example: str, manifest: str, reason: str
) -> None:
    """A renamed or target-specific dependency still declares the macro crate."""
    write_example(tmp_path, example, manifest, {"tests/steps.rs": PRELUDE_SOURCE})

    violations = check_example_imports(tmp_path)

    assert any(MACROS_CRATE in violation for violation in violations), reason


@pytest.mark.parametrize(
    ("example", "manifest", "reason"),
    [
        ("direct", TEST_MACROS_MANIFEST, "a direct dependency should be reported"),
        (
            "renamed",
            RENAMED_TEST_MACROS_MANIFEST,
            "the resolved package name should be reported, not the local alias",
        ),
        (
            "target-table",
            TARGET_TEST_MACROS_MANIFEST,
            "a target-specific dependency table is not an escape hatch",
        ),
        (
            "inherited",
            INHERITED_TEST_MACROS_MANIFEST,
            "an entry inherited from the workspace should be resolved",
        ),
    ],
)
def test_reports_test_macros_dependency_in_any_spelling(
    tmp_path: Path, example: str, manifest: str, reason: str
) -> None:
    """An unpublished test-scaffolding dependency is rejected in any spelling."""
    (tmp_path / "Cargo.toml").write_text(WORKSPACE_MANIFEST, encoding="utf-8")
    write_example(tmp_path, example, manifest, {"tests/steps.rs": PRELUDE_SOURCE})

    violations = check_example_imports(tmp_path)

    assert any(TEST_MACROS_CRATE in violation for violation in violations), reason


def test_reports_a_manifest_scan_that_found_nothing(tmp_path: Path) -> None:
    """An empty tree must fail rather than pass vacuously."""
    violations = check_example_imports(tmp_path)

    assert any("found no example crates" in violation for violation in violations), (
        "the manifest half should report an empty scan"
    )


def test_repository_examples_use_the_prelude() -> None:
    """The live tree must pass, and the source rule must see its subjects.

    Naming the four step-bearing example test files keeps the check honest: a
    rename or a fifth example is a deliberate change to the set of files users
    copy, and the gate should say so rather than quietly scanning a different
    set.
    """
    inspected = [
        path.relative_to(REPOSITORY_ROOT).as_posix()
        for path in step_attribute_sources(REPOSITORY_ROOT)
    ]

    assert inspected == [
        "examples/gpui-counter/tests/counter.rs",
        "examples/japanese-ledger/tests/ledger.rs",
        "examples/todo-cli/tests/todo.rs",
        "examples/tokio-reminders/tests/reminders.rs",
    ], "the step-bearing example sources should be exactly these four"
    assert not check_example_imports(REPOSITORY_ROOT), (
        "the live example tree should satisfy the gate"
    )


def test_reports_a_renamed_facade_dependency(tmp_path: Path) -> None:
    """A renamed facade dependency hides the import from the source rule."""
    write_example(
        tmp_path,
        "renamed-facade",
        RENAMED_FACADE_MANIFEST,
        {"tests/steps.rs": PRELUDE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("declares the rstest-bdd facade as `bdd`" in v for v in violations), (
        "a renamed facade dependency should be reported"
    )
