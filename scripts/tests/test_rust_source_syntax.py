"""Unit tests for the Rust source slice the example checker reads."""

import pytest
from rust_source_syntax import crate_root_reach, reaches_prelude

ROOT = "rstest_bdd"


@pytest.mark.parametrize(
    ("code", "expected"),
    [
        ("use rstest_bdd::prelude::*;", True),
        ("use rstest_bdd::{prelude::given};", True),
        ("use {support::{Thing, rstest_bdd::prelude::*}};", False),
        ("use {Thing, rstest_bdd::prelude::*};", True),
        ("use support::{rstest_bdd::prelude::*};", False),
        ("use rstest_bdd::given;", False),
        ("use {support::rstest_bdd::prelude::*};", False),
        ("use {my_rstest_bdd::prelude::*};", False),
        ("use {rstest_bdd::prelude::*};", True),
        ("use {rstest_bdd as bdd, rstest_bdd::prelude::*};", True),
    ],
)
def test_reaches_prelude(code: str, *, expected: bool) -> None:
    """A direct or grouped prelude import reaches the prelude."""
    assert reaches_prelude(code, ROOT) is expected, (
        "the prelude check should classify the path"
    )


@pytest.mark.parametrize(
    ("code", "reported"),
    [
        ("use rstest_bdd::prelude::*;", False),
        ("use rstest_bdd:: prelude::*;", False),
        ("use rstest_bdd::{prelude::when};", False),
        ("use rstest_bdd::given;", True),
        ("use support::{rstest_bdd::helper};", False),
        ("use {Thing, rstest_bdd::helper};", True),
        ("use ::rstest_bdd::given;", True),
        ("support:: rstest_bdd::helper()", False),
        (":: rstest_bdd::helper()", True),
        ('#[rstest_bdd::given("a step")]', True),
        ("use rstest_bdd::{prelude::when, given};", True),
        ("use rstest_bdd::{prelude::*, given};", True),
    ],
)
def test_crate_root_reach(code: str, *, reported: bool) -> None:
    """Only paths that leave the prelude are reported."""
    outcome = crate_root_reach(code, ROOT)

    assert (outcome is not None) is reported, (
        "the crate-root check should classify the path"
    )
    if reported:
        assert ROOT in outcome, "the reported path should name the crate root"


def test_unbalanced_group_is_reported_without_raising() -> None:
    """A truncated use tree is reported rather than raising."""
    outcome = crate_root_reach("use rstest_bdd::{given;", ROOT)

    assert outcome is not None, "an unbalanced group still reaches the root"


def test_reports_a_raw_path_in_full() -> None:
    """A raw identifier is reported with its prefix intact."""
    outcome = crate_root_reach("use rstest_bdd::r#given as setup;", ROOT)

    assert outcome == "rstest_bdd::r#given", "the raw prefix belongs to the path"
