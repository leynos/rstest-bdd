"""Source-side tests for the example import policy."""

import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_import_cases import (
    ABSOLUTE_ATTRIBUTE_SOURCE,
    BRACED_PRELUDE_SOURCE,
    CFG_ATTR_PREDICATE_SOURCE,
    CFG_ATTR_RAW_SOURCE,
    CFG_ATTR_ROOT_SOURCE,
    CFG_ATTR_SOURCE,
    COMMENTED_PRELUDE_SOURCE,
    CRATE_ROOT_SOURCE,
    DRIVER_SOURCE,
    FACADE_MANIFEST,
    GROUPED_INTERIOR_PRELUDE_SOURCE,
    GROUPED_PRELUDE_SOURCE,
    GROUPED_ROOT_MEMBER_SOURCE,
    INTERIOR_PATH_SOURCE,
    MACROS_ONLY_SOURCE,
    MACROS_SOURCE,
    NO_FACADE_SOURCE,
    PRELUDE_SOURCE,
    PRIVATE_ATTRIBUTE_SOURCE,
    QUALIFIED_ATTRIBUTE_SOURCE,
    QUALIFIED_PRELUDE_ATTRIBUTE_SOURCE,
    RAW_CRATE_PATH_SOURCE,
    RAW_MACROS_PATH_SOURCE,
    SCENARIO_MACRO_SOURCE,
    SPACED_PRELUDE_SOURCE,
    STATEMENT_FIXTURE_SOURCE,
    STRING_PRELUDE_SOURCE,
    WHITESPACE_ATTRIBUTE_SOURCE,
    write_example,
)
from example_sources import TEST_MACROS_CRATE, step_attribute_sources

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
        "raw-crate-path",
        {"tests/steps.rs": RAW_CRATE_PATH_SOURCE},
        "crate root",
        "a raw-qualified crate path should be reported",
    ),
    SourceReachCase(
        "cfg-attr",
        {"tests/steps.rs": CFG_ATTR_SOURCE},
        "crate root",
        "a step attribute inside cfg_attr should be reported",
    ),
    SourceReachCase(
        "cfg-attr-raw",
        {"tests/steps.rs": CFG_ATTR_RAW_SOURCE},
        "crate root",
        "a raw cfg_attr should still select the source",
    ),
    SourceReachCase(
        "cfg-attr-root",
        {"tests/steps.rs": CFG_ATTR_ROOT_SOURCE},
        "crate root",
        "a qualified step attribute inside cfg_attr should select the source",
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


def test_reports_a_grouped_interior_prelude(tmp_path: Path) -> None:
    """A group member named like the facade's path is not the facade."""
    write_example(
        tmp_path,
        "grouped-interior-prelude",
        FACADE_MANIFEST,
        {"tests/steps.rs": GROUPED_INTERIOR_PRELUDE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("without importing" in violation for violation in violations), (
        "`use {support::rstest_bdd::prelude::*};` is not the facade prelude"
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


def test_reports_a_source_scan_that_found_nothing(tmp_path: Path) -> None:
    """An empty tree must fail rather than pass vacuously."""
    violations = check_example_imports(tmp_path)

    assert any(
        "the source rule checked nothing" in violation for violation in violations
    ), "the source half should report an empty scan"


def test_reports_a_qualified_prelude_attribute_without_an_import(
    tmp_path: Path,
) -> None:
    """A qualified path is not the required prelude import."""
    write_example(
        tmp_path,
        "qualified-prelude-attribute",
        FACADE_MANIFEST,
        {"tests/steps.rs": QUALIFIED_PRELUDE_ATTRIBUTE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("without importing" in violation for violation in violations), (
        "only a `use` declaration imports the prelude"
    )


def test_reports_an_undecodable_source(tmp_path: Path) -> None:
    """An unreadable source is reported rather than raising."""
    crate = tmp_path / "examples" / "undecodable"
    (crate / "tests").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(FACADE_MANIFEST, encoding="utf-8")
    (crate / "tests" / "broken.rs").write_bytes(b"\xff\xfe")

    violations = check_example_imports(tmp_path)

    assert any("could not be read" in violation for violation in violations), (
        "the unreadable source should be named in the report"
    )


def test_ignores_a_cfg_attr_predicate(tmp_path: Path) -> None:
    """A cfg predicate is not a step attribute."""
    write_example(
        tmp_path,
        "cfg-attr-predicate",
        FACADE_MANIFEST,
        {
            "tests/config.rs": CFG_ATTR_PREDICATE_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
    )

    assert not check_example_imports(tmp_path), (
        "`cfg_attr(given, ...)` applies no step attribute"
    )


class AcceptingSourceCase(typ.NamedTuple):
    """One accepted source spelling and the reason it passes."""

    example: str
    source: str
    reason: str


ACCEPTING_SOURCE_CASES = [
    AcceptingSourceCase(
        "braced-prelude",
        BRACED_PRELUDE_SOURCE,
        "any import from the prelude satisfies the source rule",
    ),
    AcceptingSourceCase(
        "grouped-prelude",
        GROUPED_PRELUDE_SOURCE,
        "`use rstest_bdd::{prelude::given};` reaches the prelude",
    ),
    AcceptingSourceCase(
        "spaced-prelude",
        SPACED_PRELUDE_SOURCE,
        "`use rstest_bdd:: prelude::*;` is a prelude import",
    ),
    AcceptingSourceCase(
        "interior-module",
        INTERIOR_PATH_SOURCE,
        "`support::rstest_bdd::helper()` does not reach the facade",
    ),
    AcceptingSourceCase(
        "statement-fixture",
        STATEMENT_FIXTURE_SOURCE,
        "the example fixture shape should satisfy the gate",
    ),
]


@pytest.mark.parametrize("case", ACCEPTING_SOURCE_CASES, ids=lambda case: case.example)
def test_accepts_a_compliant_source(tmp_path: Path, case: AcceptingSourceCase) -> None:
    """A source spelling that stays inside the source rule passes."""
    write_example(
        tmp_path, case.example, FACADE_MANIFEST, {"tests/steps.rs": case.source}
    )

    assert not check_example_imports(tmp_path), case.reason


def test_reports_an_unreadable_source_when_listing_them(tmp_path: Path) -> None:
    """Listing step-bearing sources propagates a read failure."""
    crate = tmp_path / "examples" / "undecodable-listing"
    (crate / "tests").mkdir(parents=True)
    (crate / "Cargo.toml").write_text(FACADE_MANIFEST, encoding="utf-8")
    (crate / "tests" / "broken.rs").write_bytes(b"\xff\xfe")

    with pytest.raises(UnicodeDecodeError):
        step_attribute_sources(tmp_path)
