"""Scope tests for the example source policy."""

import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_import_cases import (
    CFG_ATTR_CANONICAL_SOURCE,
    CFG_ATTR_MULTI_SOURCE,
    FACADE_MANIFEST,
    FIXTURE_ONLY_SOURCE,
    LOCAL_GIVEN_MACRO_SOURCE,
    LOCAL_SCENARIO_MACRO_SOURCE,
    NESTED_CFG_ATTR_PREDICATE_SOURCE,
    PRELUDE_SOURCE,
    QUALIFIED_SCENARIO_MACRO_SOURCE,
    SELECTIVE_PRELUDE_SCENARIO_SOURCE,
    write_example,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


class RejectingScopeCase(typ.NamedTuple):
    """One source the scope filter must select, and the report it expects."""

    example: str
    sources: dict[str, str]
    expected: str
    reason: str


class AcceptingScopeCase(typ.NamedTuple):
    """One source the scope filter must skip, and the reason it is skipped."""

    example: str
    sources: dict[str, str]
    reason: str


REJECTING_SCOPE_CASES = [
    RejectingScopeCase(
        "cfg-attr-canonical",
        {"tests/steps.rs": CFG_ATTR_CANONICAL_SOURCE},
        "without importing",
        "a step applied by cfg_attr should require the prelude import",
    ),
    RejectingScopeCase(
        "cfg-attr-multi",
        {"tests/steps.rs": CFG_ATTR_MULTI_SOURCE},
        "without importing",
        "a step after another applied attribute should require the prelude import",
    ),
    RejectingScopeCase(
        "qualified-scenario-macro",
        {
            "tests/steps.rs": QUALIFIED_SCENARIO_MACRO_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
        "crate root",
        "`rstest_bdd::scenarios!` should select the source",
    ),
]

ACCEPTING_SCOPE_CASES = [
    AcceptingScopeCase(
        "fixture-only",
        {"tests/fixture.rs": FIXTURE_ONLY_SOURCE, "tests/steps.rs": PRELUDE_SOURCE},
        "`#[support::scenario::fixture]` applies no step attribute",
    ),
    AcceptingScopeCase(
        "local-scenario-macro",
        {
            "tests/local.rs": LOCAL_SCENARIO_MACRO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
        "a local `scenarios!` macro should not select the source",
    ),
    AcceptingScopeCase(
        "selective-prelude-scenario",
        {
            "tests/local.rs": SELECTIVE_PRELUDE_SCENARIO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
        "only a prelude glob should seed the canonical step names",
    ),
    AcceptingScopeCase(
        "local-given-macro",
        {
            "tests/local.rs": LOCAL_GIVEN_MACRO_SOURCE,
            "tests/steps.rs": PRELUDE_SOURCE,
        },
        "only aliases of `scenarios` should select a macro invocation",
    ),
]


@pytest.mark.parametrize("case", REJECTING_SCOPE_CASES, ids=lambda case: case.example)
def test_reports_an_in_scope_source(tmp_path: Path, case: RejectingScopeCase) -> None:
    """A source the scope filter selects is checked and reported."""
    write_example(tmp_path, case.example, FACADE_MANIFEST, case.sources)

    violations = check_example_imports(tmp_path)

    assert any(case.expected in violation for violation in violations), case.reason


@pytest.mark.parametrize("case", ACCEPTING_SCOPE_CASES, ids=lambda case: case.example)
def test_ignores_an_out_of_scope_source(
    tmp_path: Path, case: AcceptingScopeCase
) -> None:
    """A source outside the scope rule is skipped without a report."""
    write_example(tmp_path, case.example, FACADE_MANIFEST, case.sources)

    assert not check_example_imports(tmp_path), case.reason


def test_reports_a_nested_cfg_attr_predicate_as_no_scan(
    tmp_path: Path,
) -> None:
    """A nested cfg_attr predicate supplies no step attribute."""
    write_example(
        tmp_path,
        "nested-cfg-attr-predicate",
        FACADE_MANIFEST,
        {"tests/steps.rs": NESTED_CFG_ATTR_PREDICATE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(
        "the source rule checked nothing" in violation for violation in violations
    ), "`given` as a nested predicate is not an applied step attribute"
