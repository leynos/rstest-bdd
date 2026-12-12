"""Unit tests for the Rust source slice the example checker reads."""

import pytest
from rust_source_syntax import crate_root_reach

ROOT = "rstest_bdd"


@pytest.mark.parametrize(
    ("code", "reported"),
    [
        ("use rstest_bdd::prelude::*;", False),
        ("use rstest_bdd:: prelude::*;", False),
        ("use rstest_bdd::{prelude::when};", False),
        ("use rstest_bdd::given;", True),
        ("use support::{rstest_bdd::helper};", False),
        ("use {Thing, rstest_bdd::helper};", True),
        ("use support::{{rstest_bdd::Thing}};", False),
        ("return ::rstest_bdd::Slot::default();", True),
        ("support\u0301::rstest_bdd::helper()", False),
        ("x\u0301rstest_bdd::helper()", False),
        ("type Borrow<'a> = &'a ::rstest_bdd::Slot<u32>;", True),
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
        assert outcome is not None, "a reported path should be produced"
        assert ROOT in outcome, "the reported path should name the crate root"


def test_unbalanced_group_is_reported_without_raising() -> None:
    """A truncated use tree is reported rather than raising."""
    outcome = crate_root_reach("use rstest_bdd::{given;", ROOT)

    assert outcome is not None, "an unbalanced group still reaches the root"


def test_reports_a_raw_path_in_full() -> None:
    """A raw identifier is reported with its prefix intact."""
    outcome = crate_root_reach("use rstest_bdd::r#given as setup;", ROOT)

    assert outcome == "rstest_bdd::r#given", "the raw prefix belongs to the path"


def test_reports_a_group_path_in_full() -> None:
    """A grouped path is reported through its matching closing brace."""
    outcome = crate_root_reach("use rstest_bdd::{prelude::{given}, Slot};", ROOT)

    assert outcome == "rstest_bdd::{prelude::{given}, Slot}", (
        "the reported path should include every group member"
    )
