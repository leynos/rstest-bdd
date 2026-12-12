"""Alias-focused tests for the example import policy."""

import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_import_cases import (
    ABSOLUTE_ALIAS_SOURCE,
    FACADE_ALIAS_SOURCE,
    FACADE_CHAIN_ALIAS_SOURCE,
    FACADE_MANIFEST,
    GROUPED_ALIAS_SOURCE,
    GROUPED_RENAMED_ATTRIBUTE_SOURCE,
    GROUPED_SELF_ALIAS_SOURCE,
    MODULE_QUALIFIED_ALIAS_SOURCE,
    MODULE_SCOPED_ALIAS_SOURCE,
    MULTI_PRELUDE_ALIAS_SOURCE,
    PRELUDE_DIRECT_RENAMED_SOURCE,
    PRELUDE_GROUPED_RENAMED_SOURCE,
    PRELUDE_MODULE_ALIAS_SOURCE,
    PRELUDE_SOURCE,
    RAW_PRELUDE_SOURCE,
    REBOUND_ALIAS_SOURCE,
    REBOUND_ORDINARY_SOURCE,
    RENAMED_ATTRIBUTE_SOURCE,
    RENAMED_SCENARIO_MACRO_SOURCE,
    SUPER_ALIAS_SOURCE,
    TRANSITIVE_ALIAS_SOURCE,
    write_example,
)

if typ.TYPE_CHECKING:
    from pathlib import Path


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


@pytest.mark.parametrize(
    ("example", "source"),
    [
        ("prelude-renamed-direct", PRELUDE_DIRECT_RENAMED_SOURCE),
        ("prelude-renamed-grouped", PRELUDE_GROUPED_RENAMED_SOURCE),
    ],
)
def test_accepts_a_step_aliased_through_the_prelude(
    tmp_path: Path, example: str, source: str
) -> None:
    """A prelude-imported alias selects the source without a violation."""
    write_example(tmp_path, example, FACADE_MANIFEST, {"tests/steps.rs": source})

    assert not check_example_imports(tmp_path), (
        "an alias imported through the prelude is a compliant import"
    )


def test_reports_a_step_alias_resolved_through_a_facade_alias(
    tmp_path: Path,
) -> None:
    """A step imported through a facade alias still selects the source."""
    write_example(
        tmp_path,
        "facade-chain",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": FACADE_CHAIN_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `bdd`" in violation for violation in violations), (
        "the facade alias should be reported once the file is in scope"
    )


def test_accepts_multiple_prelude_aliases(tmp_path: Path) -> None:
    """Every alias in a grouped prelude import selects the source."""
    write_example(
        tmp_path,
        "multi-prelude-alias",
        FACADE_MANIFEST,
        {"tests/steps.rs": MULTI_PRELUDE_ALIAS_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "both aliases are compliant prelude imports"
    )


def test_reports_a_step_alias_resolved_through_a_grouped_self_alias(
    tmp_path: Path,
) -> None:
    """A grouped `self as` alias still selects the source."""
    write_example(
        tmp_path,
        "grouped-self-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": GROUPED_SELF_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `bdd`" in violation for violation in violations), (
        "`use rstest_bdd::{self as bdd};` should be reported"
    )


def test_reports_a_step_alias_resolved_through_a_transitive_alias(
    tmp_path: Path,
) -> None:
    """Aliases of aliases still resolve to the facade before scope."""
    write_example(
        tmp_path,
        "transitive-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": TRANSITIVE_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `a`" in violation for violation in violations), (
        "the transitive facade aliases should be reported"
    )


def test_reports_a_module_qualified_alias_use(tmp_path: Path) -> None:
    """`#[self::setup(...)]` still selects the source through its alias."""
    write_example(
        tmp_path,
        "module-qualified-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": MODULE_QUALIFIED_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the module-qualified alias use must not hide the import"
    )


def test_reports_a_rebound_step_alias(tmp_path: Path) -> None:
    """Successive rebinding of a step alias still selects the source."""
    write_example(
        tmp_path,
        "rebound-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": REBOUND_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "`use setup as arrange;` must not hide the root import"
    )


def test_accepts_a_raw_identifier_prelude_import(tmp_path: Path) -> None:
    """`r#prelude` names the same module as `prelude`."""
    write_example(
        tmp_path,
        "raw-prelude",
        FACADE_MANIFEST,
        {"tests/steps.rs": RAW_PRELUDE_SOURCE},
    )

    assert not check_example_imports(tmp_path), (
        "the raw identifier spelling is a prelude import"
    )


def test_reports_an_absolute_facade_alias(tmp_path: Path) -> None:
    """A leading `::` does not exempt a facade alias."""
    write_example(
        tmp_path,
        "absolute-alias",
        FACADE_MANIFEST,
        {"tests/steps.rs": ABSOLUTE_ALIAS_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `bdd`" in violation for violation in violations), (
        "`use ::rstest_bdd as bdd;` should be reported"
    )


def test_reports_a_step_alias_through_a_prelude_module_alias(
    tmp_path: Path,
) -> None:
    """A chained prelude module alias still selects the source."""
    write_example(
        tmp_path,
        "prelude-module-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": PRELUDE_MODULE_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("facade as `bdd`" in violation for violation in violations), (
        "the facade alias should be reported through the prelude alias"
    )


def test_reports_a_super_qualified_alias_use(tmp_path: Path) -> None:
    """`#[super::setup(...)]` still selects the source through its alias."""
    write_example(
        tmp_path,
        "super-qualified-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": SUPER_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the super-qualified alias use must not hide the import"
    )


def test_reports_a_module_scoped_alias_use(tmp_path: Path) -> None:
    """`#[steps::setup(...)]` still selects the source through its alias."""
    write_example(
        tmp_path,
        "module-scoped-alias",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": MODULE_SCOPED_ALIAS_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the module-scoped alias use must not hide the import"
    )


def test_reports_an_ordinary_step_import_rebound(tmp_path: Path) -> None:
    """`use given as setup;` rebinds an ordinary step import."""
    write_example(
        tmp_path,
        "rebound-ordinary",
        FACADE_MANIFEST,
        {
            "tests/steps.rs": REBOUND_ORDINARY_SOURCE,
            "tests/other.rs": PRELUDE_SOURCE,
        },
    )

    violations = check_example_imports(tmp_path)

    assert any("crate root" in violation for violation in violations), (
        "the rebound ordinary import must not hide the root import"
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
