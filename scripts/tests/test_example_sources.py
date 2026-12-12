"""Source-side tests for the example import policy."""

import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_import_cases import (
    ABSOLUTE_ATTRIBUTE_SOURCE,
    BRACED_PRELUDE_SOURCE,
    COMMENTED_PRELUDE_SOURCE,
    CRATE_ROOT_SOURCE,
    DRIVER_SOURCE,
    FACADE_ALIAS_SOURCE,
    FACADE_MANIFEST,
    GROUPED_ALIAS_SOURCE,
    GROUPED_PRELUDE_SOURCE,
    GROUPED_RENAMED_ATTRIBUTE_SOURCE,
    GROUPED_ROOT_MEMBER_SOURCE,
    MACROS_ONLY_SOURCE,
    MACROS_SOURCE,
    NO_FACADE_SOURCE,
    PRELUDE_SOURCE,
    PRIVATE_ATTRIBUTE_SOURCE,
    QUALIFIED_ATTRIBUTE_SOURCE,
    RAW_MACROS_PATH_SOURCE,
    RENAMED_ATTRIBUTE_SOURCE,
    RENAMED_SCENARIO_MACRO_SOURCE,
    SCENARIO_MACRO_SOURCE,
    SPACED_PRELUDE_SOURCE,
    STATEMENT_FIXTURE_SOURCE,
    STRING_PRELUDE_SOURCE,
    WHITESPACE_ATTRIBUTE_SOURCE,
    write_example,
)
from example_sources import TEST_MACROS_CRATE

if typ.TYPE_CHECKING:
    from pathlib import Path


class SourceReachCase(typ.NamedTuple):
    """One source that reaches past the prelude and the report it expects."""

    example: str
    sources: dict[str, str]
    expected: str
    reason: str


# Every case that reaches past the prelude in a plain source, with the
# diagnostic fragment that proves the right rule reported it.
SOURCE_REACH_CASES = [
    SourceReachCase(
        "macro-crate-import",
        {"tests/steps.rs": MACROS_SOURCE},
        "macro crate directly",
        "the direct macro-crate import should be reported",
    ),
    SourceReachCase(
        "no-facade-import",
        {"tests/steps.rs": NO_FACADE_SOURCE},
        "without importing",
        "a missing facade import should be reported",
    ),
    SourceReachCase(
        "crate-root-import",
        {"tests/steps.rs": CRATE_ROOT_SOURCE},
        "crate root",
        "the root import should fail",
    ),
    SourceReachCase(
        "grouped-root-member",
        {"tests/steps.rs": GROUPED_ROOT_MEMBER_SOURCE},
        "crate root",
        "a root-level group member should be reported",
    ),
    SourceReachCase(
        "absolute-attribute",
        {"tests/steps.rs": ABSOLUTE_ATTRIBUTE_SOURCE},
        "crate root",
        "an absolute crate-root attribute should be reported",
    ),
]


@pytest.mark.parametrize("case", SOURCE_REACH_CASES, ids=lambda case: case.example)
def test_reports_a_source_reach(tmp_path: Path, case: SourceReachCase) -> None:
    """A source that reaches past the prelude is reported."""
    write_example(tmp_path, case.example, FACADE_MANIFEST, case.sources)

    violations = check_example_imports(tmp_path)

    assert any(case.expected in violation for violation in violations), case.reason


def test_ignores_source_without_step_attributes(tmp_path: Path) -> None:
    """A driver source adds no violation beside a compliant step source."""
    write_example(
        tmp_path,
        "driver",
        FACADE_MANIFEST,
        {"tests/cli.rs": DRIVER_SOURCE, "tests/steps.rs": PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "a source with no step attributes should not be checked"
    )


def test_accepts_a_braced_prelude_import(tmp_path: Path) -> None:
    """A braced import from the prelude is the same claim as the glob."""
    write_example(
        tmp_path,
        "braced-prelude",
        FACADE_MANIFEST,
        {"tests/steps.rs": BRACED_PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "any import from the prelude satisfies the source rule"
    )


def test_accepts_a_grouped_prelude_import(tmp_path: Path) -> None:
    """A grouped use tree that names the prelude is the same import."""
    write_example(
        tmp_path,
        "grouped-prelude",
        FACADE_MANIFEST,
        {"tests/steps.rs": GROUPED_PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "`use rstest_bdd::{prelude::given};` reaches the prelude"
    )


def test_reports_a_crate_root_import_behind_a_whitespaced_attribute(
    tmp_path: Path,
) -> None:
    """Rust ignores whitespace, so the scope guard must see `#[ given(...)]`."""
    write_example(
        tmp_path,
        "whitespace-attribute",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": WHITESPACE_ATTRIBUTE_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the whitespaced attribute must not hide the crate-root import"
    )


@pytest.mark.parametrize(
    ("example", "source"),
    [
        ("commented-prelude", COMMENTED_PRELUDE_SOURCE),
        ("string-prelude", STRING_PRELUDE_SOURCE),
    ],
)
def test_ignores_prelude_imports_outside_code(
    tmp_path: Path, example: str, source: str
) -> None:
    """A prelude mention in a comment or string is not an import."""
    write_example(tmp_path, example, FACADE_MANIFEST, {"tests/steps.rs": source})

    violations = check_example_imports(tmp_path)

    assert any("without importing" in violation for violation in violations), (
        "a non-code prelude mention must not satisfy the import rule"
    )


def test_accepts_whitespace_after_the_root_prefix(tmp_path: Path) -> None:
    """Rust ignores whitespace between tokens, including after `::`."""
    write_example(
        tmp_path,
        "spaced-prelude",
        FACADE_MANIFEST,
        {"tests/steps.rs": SPACED_PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "`use rstest_bdd:: prelude::*;` is a prelude import"
    )


def test_reports_a_grouped_facade_alias(tmp_path: Path) -> None:
    """An alias declared inside a grouped use tree still reaches past."""
    write_example(
        tmp_path,
        "grouped-alias",
        FACADE_MANIFEST,
        {"tests/steps.rs": GROUPED_ALIAS_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `bdd`" in violation for violation in violations), (
        "the grouped alias declaration should be reported"
    )


def test_reports_a_crate_root_import_beside_a_scenarios_macro(
    tmp_path: Path,
) -> None:
    """A file invoking `scenarios!` is subject to the source rule."""
    write_example(
        tmp_path,
        "scenarios-macro",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": SCENARIO_MACRO_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the crate-root import beside the macro invocation should be reported"
    )


def test_reports_a_renamed_step_attribute(tmp_path: Path) -> None:
    """An imported step attribute is in scope under its local name."""
    write_example(
        tmp_path,
        "renamed-attribute",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": RENAMED_ATTRIBUTE_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "`use rstest_bdd::given as setup;` should be reported"
    )


def test_reports_a_grouped_renamed_step_attribute(tmp_path: Path) -> None:
    """An alias declared inside a grouped import is resolved before scope."""
    write_example(
        tmp_path,
        "grouped-renamed-attribute",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": GROUPED_RENAMED_ATTRIBUTE_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "`use rstest_bdd::{given as setup};` should be reported"
    )


def test_reports_an_aliased_scenario_macro(tmp_path: Path) -> None:
    """A renamed `scenarios!` invocation still selects the source."""
    write_example(
        tmp_path,
        "aliased-scenario-macro",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": RENAMED_SCENARIO_MACRO_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "`use rstest_bdd::scenarios as cases;` should be reported"
    )


def test_reports_macro_crate_named_without_attributes(tmp_path: Path) -> None:
    """A file naming the macro crate is in scope even with no attributes."""
    write_example(
        tmp_path,
        "bare-macros-import",
        FACADE_MANIFEST,
        {"tests/support.rs": MACROS_ONLY_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("macro crate directly" in violation for violation in violations), (
        "naming the macro crate alone should bring the file into scope"
    )


@pytest.mark.parametrize(
    ("example", "source", "expected"),
    [
        ("qualified-attribute", QUALIFIED_ATTRIBUTE_SOURCE, "crate root"),
        ("raw-macros-path", RAW_MACROS_PATH_SOURCE, "macro crate directly"),
    ],
)
def test_reports_reach_written_as_a_path_rather_than_a_use(
    tmp_path: Path, example: str, source: str, expected: str
) -> None:
    """A qualified attribute or raw macro path breaks the rule too.

    Both forms reach the same items as the `use` statements the rule was
    written for, and both would otherwise pass while the prelude import that
    satisfies the other half of the check is present.
    """
    write_example(tmp_path, example, FACADE_MANIFEST, {"tests/steps.rs": source})

    violations = check_example_imports(tmp_path)

    assert any(expected in violation for violation in violations), (
        f"a reach written as a path should be reported as {expected!r}"
    )


@pytest.mark.parametrize(
    "expected",
    ["facade as `bdd`", "through the alias `bdd`"],
    ids=["alias-import", "alias-use"],
)
def test_reports_a_facade_alias(tmp_path: Path, expected: str) -> None:
    """An alias import, and an attribute written through it, both reach past.

    The second row is the form the path rule cannot see: `#[bdd::when(...)]`
    reaches the crate root without spelling `rstest_bdd::`.
    """
    write_example(
        tmp_path,
        "facade-alias",
        FACADE_MANIFEST,
        {"tests/steps.rs": FACADE_ALIAS_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(expected in violation for violation in violations), (
        f"a facade alias should be reported as {expected!r}"
    )


def test_reports_private_attribute_without_step_attributes(tmp_path: Path) -> None:
    """A source naming the unpublished crate is in scope without step attributes."""
    write_example(
        tmp_path,
        "private-attribute",
        FACADE_MANIFEST,
        {"tests/support.rs": PRIVATE_ATTRIBUTE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(
        f"unpublished {TEST_MACROS_CRATE}" in violation for violation in violations
    ), "a private attribute in a non-scenario source should be reported"


def test_accepts_a_statement_shaped_fixture(tmp_path: Path) -> None:
    """A statement-shaped fixture needs no unpublished lint attribute."""
    write_example(
        tmp_path,
        "statement-fixture",
        FACADE_MANIFEST,
        {"tests/steps.rs": STATEMENT_FIXTURE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "the example fixture shape should satisfy the gate"
    )


def test_reports_a_source_scan_that_found_nothing(tmp_path: Path) -> None:
    """An empty tree must fail rather than pass vacuously."""
    violations = check_example_imports(tmp_path)

    assert any(
        "the source rule checked nothing" in violation for violation in violations
    ), "the source half should report an empty scan"
