"""Alias-focused tests for the example import policy."""

import itertools
import operator
import typing as typ

import pytest
from check_example_imports import check_example_imports
from example_alias_cases import (
    ABSOLUTE_ALIAS_SOURCE,
    ABSOLUTE_GROUP_ALIAS_SOURCE,
    ALIASED_GLOB_SOURCE,
    BRACED_USE_ALIAS_SOURCE,
    CFG_ATTR_ALIAS_SOURCE,
    COMBINING_ALIAS_SOURCE,
    COMBINING_ONLY_ALIAS_SOURCE,
    FACADE_ALIAS_SOURCE,
    FACADE_CHAIN_ALIAS_SOURCE,
    GLOB_REBIND_SOURCE,
    GROUPED_ALIAS_SOURCE,
    GROUPED_PRELUDE_MODULE_ALIAS_SOURCE,
    GROUPED_RENAMED_ATTRIBUTE_SOURCE,
    GROUPED_SELF_ALIAS_SOURCE,
    GROUPED_SELF_STEP_ALIAS_SOURCE,
    IMPLICIT_PRELUDE_ROOT_SOURCE,
    IMPLICIT_PRELUDE_SOURCE,
    LOCAL_FACADE_MODULE_SOURCE,
    MODULE_QUALIFIED_ALIAS_SOURCE,
    MODULE_SCOPED_ALIAS_SOURCE,
    MULTI_PRELUDE_ALIAS_SOURCE,
    NAMED_MODULE_ALIAS_SOURCE,
    NESTED_GROUP_ALIAS_SOURCE,
    NESTED_PRELUDE_ALIAS_SOURCE,
    OUTER_GROUP_ALIAS_SOURCE,
    PRELUDE_DIRECT_RENAMED_SOURCE,
    PRELUDE_GROUPED_RENAMED_SOURCE,
    PRELUDE_GROUPED_SELF_ALIAS_SOURCE,
    PRELUDE_MODULE_ALIAS_SOURCE,
    PRELUDE_RAW_MEMBER_SOURCE,
    PRELUDE_SELF_SOURCE,
    QUALIFIED_REBIND_SOURCE,
    RAW_ATTRIBUTE_SOURCE,
    RAW_CRATE_PRELUDE_SOURCE,
    RAW_DESTINATION_SOURCE,
    RAW_FACADE_DESTINATION_SOURCE,
    RAW_MEMBER_SOURCE,
    RAW_PRELUDE_SOURCE,
    REBOUND_ALIAS_SOURCE,
    REBOUND_ORDINARY_SOURCE,
    RENAMED_ATTRIBUTE_SOURCE,
    RENAMED_SCENARIO_MACRO_SOURCE,
    SUPER_ALIAS_SOURCE,
    SUPER_CHAIN_ALIAS_SOURCE,
    TRANSITIVE_ALIAS_SOURCE,
    UNICODE_ALIAS_SOURCE,
    UNICODE_CFG_ATTR_SOURCE,
    UNICODE_FACADE_ALIAS_SOURCE,
)
from example_alias_scope_cases import (
    GROUPED_TAB_SEPARATED_ALIAS_SOURCE,
    MIXED_NESTED_ROOT_ALIAS_SOURCE,
    TAB_SEPARATED_ALIAS_SOURCE,
)
from example_aliases import imported_step_aliases
from example_import_cases import FACADE_MANIFEST, PRELUDE_SOURCE, write_example
from hypothesis import given
from hypothesis import strategies as st

if typ.TYPE_CHECKING:
    from pathlib import Path


class RejectingAliasCase(typ.NamedTuple):
    """One alias spelling that reaches past the facade, and its report."""

    example: str
    source: str
    expected: str
    reason: str


# Each case is compiled beside a compliant sibling so the empty-scan guard
# cannot mask a source the scope filter wrongly skips.
REJECTING_ALIAS_CASES = [
    RejectingAliasCase(
        "grouped-alias",
        GROUPED_ALIAS_SOURCE,
        "facade as `bdd`",
        "the grouped alias declaration should be reported",
    ),
    RejectingAliasCase(
        "facade-chain",
        FACADE_CHAIN_ALIAS_SOURCE,
        "facade as `bdd`",
        "the facade alias should be reported once the file is in scope",
    ),
    RejectingAliasCase(
        "grouped-self-alias",
        GROUPED_SELF_ALIAS_SOURCE,
        "facade as `bdd`",
        "`use rstest_bdd::{self as bdd};` should be reported",
    ),
    RejectingAliasCase(
        "transitive-alias",
        TRANSITIVE_ALIAS_SOURCE,
        "facade as `a`",
        "the transitive facade aliases should be reported",
    ),
    RejectingAliasCase(
        "module-qualified-alias",
        MODULE_QUALIFIED_ALIAS_SOURCE,
        "crate root",
        "the module-qualified alias use must not hide the import",
    ),
    RejectingAliasCase(
        "rebound-alias",
        REBOUND_ALIAS_SOURCE,
        "crate root",
        "`use setup as arrange;` must not hide the root import",
    ),
    RejectingAliasCase(
        "rebound-ordinary",
        REBOUND_ORDINARY_SOURCE,
        "crate root",
        "the rebound ordinary import must not hide the root import",
    ),
    RejectingAliasCase(
        "absolute-alias",
        ABSOLUTE_ALIAS_SOURCE,
        "facade as `bdd`",
        "`use ::rstest_bdd as bdd;` should be reported",
    ),
    RejectingAliasCase(
        "prelude-module-alias",
        PRELUDE_MODULE_ALIAS_SOURCE,
        "facade as `bdd`",
        "the facade alias should be reported through the prelude alias",
    ),
    RejectingAliasCase(
        "super-qualified-alias",
        SUPER_ALIAS_SOURCE,
        "crate root",
        "the super-qualified alias use must not hide the import",
    ),
    RejectingAliasCase(
        "module-scoped-alias",
        MODULE_SCOPED_ALIAS_SOURCE,
        "crate root",
        "the module-scoped alias use must not hide the import",
    ),
    RejectingAliasCase(
        "renamed-attribute",
        RENAMED_ATTRIBUTE_SOURCE,
        "crate root",
        "`use rstest_bdd::given as setup;` should be reported",
    ),
    RejectingAliasCase(
        "grouped-renamed-attribute",
        GROUPED_RENAMED_ATTRIBUTE_SOURCE,
        "crate root",
        "`use rstest_bdd::{given as setup};` should be reported",
    ),
    RejectingAliasCase(
        "aliased-scenario-macro",
        RENAMED_SCENARIO_MACRO_SOURCE,
        "crate root",
        "`use rstest_bdd::scenarios as cases;` should be reported",
    ),
    RejectingAliasCase(
        "raw-attribute",
        RAW_ATTRIBUTE_SOURCE,
        "crate root",
        "`#[r#given(...)]` should be reported",
    ),
    RejectingAliasCase(
        "qualified-rebind",
        QUALIFIED_REBIND_SOURCE,
        "crate root",
        "`use self::setup as arrange;` must not hide the root import",
    ),
    RejectingAliasCase(
        "raw-member",
        RAW_MEMBER_SOURCE,
        "crate root",
        "`use rstest_bdd::r#given as setup;` should be reported",
    ),
    RejectingAliasCase(
        "glob-rebind",
        GLOB_REBIND_SOURCE,
        "crate root",
        "a glob-imported name rebound as an alias must not hide the root import",
    ),
    RejectingAliasCase(
        "cfg-attr-alias",
        CFG_ATTR_ALIAS_SOURCE,
        "crate root",
        "an alias inside cfg_attr should select the source",
    ),
    RejectingAliasCase(
        "raw-destination",
        RAW_DESTINATION_SOURCE,
        "crate root",
        "`use rstest_bdd::given as r#setup;` should be reported",
    ),
    RejectingAliasCase(
        "raw-facade-destination",
        RAW_FACADE_DESTINATION_SOURCE,
        "facade as `bdd`",
        "`use rstest_bdd as r#bdd;` should be reported",
    ),
    RejectingAliasCase(
        "aliased-glob",
        ALIASED_GLOB_SOURCE,
        "facade as `bdd`",
        "an aliased prelude glob must seed the step names",
    ),
    RejectingAliasCase(
        "facade-alias-import",
        FACADE_ALIAS_SOURCE,
        "facade as `bdd`",
        "the facade alias declaration should be reported",
    ),
    RejectingAliasCase(
        "mixed-nested-root",
        MIXED_NESTED_ROOT_ALIAS_SOURCE,
        "facade as `bdd`",
        "a root member of a group must not be masked by a nested sibling",
    ),
    RejectingAliasCase(
        "implicit-prelude-root",
        IMPLICIT_PRELUDE_ROOT_SOURCE,
        "crate root",
        "an unrenamed prelude import must let a later rebinding select the source",
    ),
    RejectingAliasCase(
        "super-chain-alias",
        SUPER_CHAIN_ALIAS_SOURCE,
        "crate root",
        "a repeated super qualifier must still seed the rebinding",
    ),
    RejectingAliasCase(
        "unicode-alias",
        UNICODE_ALIAS_SOURCE,
        "crate root",
        "a non-ASCII alias must select the source",
    ),
    RejectingAliasCase(
        "prelude-self-binding",
        PRELUDE_SELF_SOURCE,
        "crate root",
        "a grouped `self` binding of the prelude must seed its aliases",
    ),
    RejectingAliasCase(
        "unicode-cfg-attr",
        UNICODE_CFG_ATTR_SOURCE,
        "crate root",
        "a Unicode alias inside cfg_attr must select the source",
    ),
    RejectingAliasCase(
        "named-module-alias",
        NAMED_MODULE_ALIAS_SOURCE,
        "crate root",
        "an alias re-exported through a named module must seed the rebinding",
    ),
    RejectingAliasCase(
        "combining-alias",
        COMBINING_ALIAS_SOURCE,
        "crate root",
        "a decomposed combining mark must survive alias chaining",
    ),
    RejectingAliasCase(
        "combining-only-alias",
        COMBINING_ONLY_ALIAS_SOURCE,
        "crate root",
        "a mark without a precomposed form must survive alias chaining",
    ),
    RejectingAliasCase(
        "unicode-facade-alias",
        UNICODE_FACADE_ALIAS_SOURCE,
        "facade as `bddé`",
        "a Unicode facade alias must seed its prelude import",
    ),
    RejectingAliasCase(
        "absolute-group-alias",
        ABSOLUTE_GROUP_ALIAS_SOURCE,
        "facade as `bdd`",
        "`use ::{rstest_bdd as bdd};` should bind the facade alias",
    ),
    RejectingAliasCase(
        "braced-use-alias",
        BRACED_USE_ALIAS_SOURCE,
        "facade as `bdd`",
        "`use{rstest_bdd as bdd};` should bind the facade alias",
    ),
    RejectingAliasCase(
        "tab-separated-alias",
        TAB_SEPARATED_ALIAS_SOURCE,
        "facade as `bdd`",
        "a tab after `as` must still bind the facade alias",
    ),
    RejectingAliasCase(
        "grouped-tab-separated-alias",
        GROUPED_TAB_SEPARATED_ALIAS_SOURCE,
        "facade as `bdd`",
        "a grouped alias with a tab after `as` must bind",
    ),
    RejectingAliasCase(
        "facade-alias-use",
        FACADE_ALIAS_SOURCE,
        "through the alias `bdd`",
        "`#[bdd::when(...)]` should be reported through the alias",
    ),
]

# One alias spelling that stays inside the prelude.
ACCEPTING_ALIAS_CASES = [
    ("prelude-renamed-direct", PRELUDE_DIRECT_RENAMED_SOURCE),
    ("prelude-renamed-grouped", PRELUDE_GROUPED_RENAMED_SOURCE),
    ("prelude-grouped-self-alias", PRELUDE_GROUPED_SELF_ALIAS_SOURCE),
    ("grouped-prelude-module-alias", GROUPED_PRELUDE_MODULE_ALIAS_SOURCE),
    ("multi-prelude-alias", MULTI_PRELUDE_ALIAS_SOURCE),
    ("raw-prelude", RAW_PRELUDE_SOURCE),
    ("raw-crate-prelude", RAW_CRATE_PRELUDE_SOURCE),
    ("prelude-raw-member", PRELUDE_RAW_MEMBER_SOURCE),
    ("nested-prelude-alias", NESTED_PRELUDE_ALIAS_SOURCE),
    ("implicit-prelude", IMPLICIT_PRELUDE_SOURCE),
    ("nested-group-alias", NESTED_GROUP_ALIAS_SOURCE),
    ("outer-group-alias", OUTER_GROUP_ALIAS_SOURCE),
    ("local-facade-module", LOCAL_FACADE_MODULE_SOURCE),
    ("grouped-self-step", GROUPED_SELF_STEP_ALIAS_SOURCE),
]


@pytest.mark.parametrize("case", REJECTING_ALIAS_CASES, ids=lambda case: case.example)
def test_reports_a_rejecting_alias(tmp_path: Path, case: RejectingAliasCase) -> None:
    """A rejecting alias spelling is reported in a scanned source."""
    write_example(
        tmp_path,
        case.example,
        FACADE_MANIFEST,
        {"tests/steps.rs": case.source, "tests/other.rs": PRELUDE_SOURCE},
    )

    violations = check_example_imports(tmp_path)

    assert any(case.expected in violation for violation in violations), case.reason


@pytest.mark.parametrize("case", ACCEPTING_ALIAS_CASES, ids=operator.itemgetter(0))
def test_accepts_a_compliant_alias(tmp_path: Path, case: tuple[str, str]) -> None:
    """An alias spelling that stays inside the prelude passes."""
    example, source = case
    write_example(
        tmp_path,
        example,
        FACADE_MANIFEST,
        {"tests/steps.rs": source},
    )

    assert not check_example_imports(tmp_path), "a compliant alias import should pass"


ALIAS_IDENTIFIER = st.from_regex(r"[a-z][a-z0-9_]{0,8}", fullmatch=True)


@given(names=st.lists(ALIAS_IDENTIFIER, min_size=1, max_size=5, unique=True))
def test_alias_resolution_is_order_independent(names: list[str]) -> None:
    """Independent direct imports resolve the same set in any order."""
    forward = "\n".join(f"use rstest_bdd::given as {name};" for name in names)
    backward = "\n".join(
        f"use rstest_bdd::given as {name};" for name in reversed(names)
    )

    resolved = imported_step_aliases(forward, "rstest_bdd")

    assert set(names) <= resolved, "every alias should resolve"
    assert imported_step_aliases(backward, "rstest_bdd") == resolved, (
        "independent bindings should not depend on their order"
    )
    assert imported_step_aliases(forward, "rstest_bdd") == resolved, (
        "resolving the same bindings again should add no names"
    )


@given(names=st.lists(ALIAS_IDENTIFIER, min_size=1, max_size=5, unique=True))
def test_alias_resolution_follows_a_chain(names: list[str]) -> None:
    """A chain of rebindings resolves every alias in the chain."""
    bindings = [f"use rstest_bdd::given as {names[0]};"]
    bindings.extend(
        f"use {previous} as {current};"
        for previous, current in itertools.pairwise(names)
    )

    resolved = imported_step_aliases("\n".join(bindings), "rstest_bdd")

    assert set(names) <= resolved, "every alias in the chain should resolve"
