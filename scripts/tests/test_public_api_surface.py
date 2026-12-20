"""Unit tests for public-API surface comparison and diff parsing."""

import pytest
from public_api_surface import (
    PRELUDE_PATH,
    PublishedDiffError,
    compare_surfaces,
    empty_listing,
    listing_lines,
    parse_published_diff,
    render_surface_diff,
)

RECORDED = "pub fn rstest_bdd::Slot::new\npub struct rstest_bdd::Slot\n"
GENERATED = "pub fn rstest_bdd::Slot::new\npub struct rstest_bdd::Slot\npub fn extra\n"


def assert_contains(output: str, expected: tuple[str, ...]) -> None:
    """Assert that *output* carries every string in *expected*."""
    missing = [needle for needle in expected if needle not in output]
    assert not missing, f"output is missing {missing}:\n{output}"


PUBLISHED_DIFF = """\
Removed items from the public API
=================================
-pub fn rstest_bdd::old
Changed items in the public API
===============================
-pub fn rstest_bdd::StepContext::harness_context(&self) -> &T
+pub fn rstest_bdd::StepContext::harness_context(&self) -> Option<&T>
Added items to the public API
=============================
+pub struct rstest_bdd::prelude::Slot
+pub fn rstest_bdd::prelude::step
"""


def test_listing_lines_normalizes_line_endings_and_edges() -> None:
    """CRLF, blank edges, and trailing whitespace do not change the items."""
    lines = listing_lines("\r\npub fn a  \r\npub fn b\r\n\r\n")
    assert lines == ("pub fn a", "pub fn b"), "the listing must be normalized"


def test_compare_surfaces_reports_an_addition() -> None:
    """A generated item absent from the recording is reported as added."""
    change = compare_surfaces(RECORDED, GENERATED)
    assert change.added == ("pub fn extra",), "the new item must be added"
    assert not change.removed, "nothing was removed"
    assert not change.is_empty(), "the surfaces differ"


def test_compare_surfaces_reports_a_removal() -> None:
    """A recorded item absent from the working tree is reported as removed."""
    change = compare_surfaces(GENERATED, RECORDED)
    assert change.removed == ("pub fn extra",), "the missing item must be removed"
    assert not change.added, "nothing was added"


def test_compare_surfaces_ignores_line_ending_and_final_newline_differences() -> None:
    """Equivalent listings compare equal after normalization."""
    change = compare_surfaces("pub fn a\n", "pub fn a\r\n\r\n")
    assert change.is_empty(), "normalized listings must compare equal"


def test_prelude_additions_are_named() -> None:
    """An added prelude item is exposed for the glob-import warning."""
    generated = f"{RECORDED}pub struct {PRELUDE_PATH}Slot\n"
    change = compare_surfaces(RECORDED, generated)
    assert change.prelude_additions() == (f"pub struct {PRELUDE_PATH}Slot",), (
        "the prelude addition must be named"
    )


def test_parse_published_diff_splits_the_three_sections() -> None:
    """Added, removed, and changed items are parsed from their sections."""
    published = parse_published_diff(PUBLISHED_DIFF)
    assert published.removed == ("pub fn rstest_bdd::old",), (
        "the removed section must be read"
    )
    assert published.added == (
        "pub struct rstest_bdd::prelude::Slot",
        "pub fn rstest_bdd::prelude::step",
    ), "the added section must be read"
    assert published.changed == (
        (
            "pub fn rstest_bdd::StepContext::harness_context(&self) -> &T",
            "pub fn rstest_bdd::StepContext::harness_context(&self) -> Option<&T>",
        ),
    ), "the changed pair must be read"
    assert not published.is_empty(), "the diff is not empty"


def test_parse_published_diff_counts_prelude_changes() -> None:
    """A changed prelude item contributes its new rendering to the warning."""
    text = f"""\
Changed items in the public API
===============================
-pub fn {PRELUDE_PATH}step() -> A
+pub fn {PRELUDE_PATH}step() -> B
"""
    published = parse_published_diff(text)
    assert published.prelude_additions() == (f"pub fn {PRELUDE_PATH}step() -> B",), (
        "the changed prelude item must be named"
    )


def test_parse_published_diff_accepts_empty_sections() -> None:
    """A diff with three `(none)` sections is empty."""
    text = """\
Removed items from the public API
=================================
(none)

Changed items in the public API
===============================
(none)

Added items to the public API
=============================
(none)
"""
    published = parse_published_diff(text)
    assert published.is_empty(), "no section carries an item"


def test_empty_listing_rejects_whitespace_only_output() -> None:
    """Whitespace is not a public surface and must be refused."""
    assert empty_listing("\r\n\n  \n"), "whitespace-only output is empty"


def test_render_surface_diff_is_stable_and_names_both_sides() -> None:
    """The rendered diff is repeatable and shows the changed line."""
    first = render_surface_diff(
        RECORDED,
        GENERATED,
        recorded_label="recorded",
        generated_label="generated",
    )
    second = render_surface_diff(
        RECORDED,
        GENERATED,
        recorded_label="recorded",
        generated_label="generated",
    )
    assert first == second, "the diff rendering must be deterministic"
    assert_contains(
        first,
        ("--- recorded", "+++ generated", "+pub fn extra"),
    )


def test_unrecognized_heading_is_not_a_clean_diff() -> None:
    """A reworded heading must fail, not read as an empty delta."""
    text = "Items Removed by this Release\n=====\n-pub fn rstest_bdd::x\n"
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


def test_unmarked_section_line_is_rejected() -> None:
    """A section line without its marker is a parse failure, not a silent drop."""
    text = (
        "Added items to the public API\n"
        "=============================\n"
        "pub fn rstest_bdd::unmarked\n"
    )
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


def test_unpaired_changed_line_is_rejected() -> None:
    """A changed section with a lone line fails rather than dropping it."""
    text = (
        "Changed items in the public API\n"
        "===============================\n"
        "-pub fn rstest_bdd::only_removed\n"
    )
    with pytest.raises(PublishedDiffError):
        parse_published_diff(text)


def test_empty_published_output_is_rejected() -> None:
    """No tool output is a gate error, not an empty, matching diff."""
    with pytest.raises(PublishedDiffError):
        parse_published_diff("   \n\n")


def test_output_with_no_heading_is_rejected() -> None:
    """Non-blank output that defines no section is a parse failure, not empty."""
    with pytest.raises(PublishedDiffError):
        parse_published_diff("=====\n")
