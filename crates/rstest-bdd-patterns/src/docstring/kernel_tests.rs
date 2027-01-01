//! Direct unit tests for the arithmetic kernel and the newline matcher.
//!
//! The Verus proof establishes the kernel contracts over unbounded integers;
//! these tests pin the executable edge cases the property suite can miss, such
//! as a zero-width clamp, touching deletion ranges, a removal exactly as long
//! as the source, each invalid range clause, and every CR/LF shape `match_nl`
//! accepts or truncates.

use rstest::rstest;

use super::{
    kernel::{clamp_to, pair_does_not_overlap, range_bounds, ranges_disjoint, spliced_len},
    scan::{NewlineMatch, match_nl},
    splice_removals,
};

#[test]
fn clamp_to_keeps_value_at_the_limit() {
    assert_eq!(clamp_to(5, 5), 5, "a value equal to the limit is unchanged");
    assert_eq!(clamp_to(7, 5), 5, "a value past the limit is clamped");
    assert_eq!(clamp_to(3, 5), 3, "a value below the limit is unchanged");
}

#[test]
fn range_bounds_raises_an_end_behind_the_start() {
    let (start, end) = range_bounds(100, (80, 10, 10, 10));
    assert_eq!(start, 80, "the start is step_end clamped to the source");
    assert_eq!(end, 80, "an end behind the start is raised to the start");
}

#[test]
fn range_bounds_uses_the_smallest_limit() {
    let (_, end) = range_bounds(100, (10, 40, 30, 50));
    assert_eq!(end, 30, "the smallest of the supplied limits wins");
    let (_, clamped) = range_bounds(25, (10, 40, 30, 50));
    assert_eq!(clamped, 25, "every limit clamps to the source length");
}

#[test]
fn ranges_disjoint_accepts_touching_ranges() {
    assert!(
        ranges_disjoint(&[(0, 5), (5, 9)]),
        "touching ranges are disjoint: the first ends where the second starts"
    );
    assert!(
        !ranges_disjoint(&[(0, 6), (5, 9)]),
        "overlapping ranges are rejected"
    );
    assert!(!ranges_disjoint(&[(7, 3)]), "an inverted range is rejected");
    assert!(ranges_disjoint(&[]), "an empty list is disjoint");
}

#[test]
fn spliced_len_matches_the_removal_total() {
    assert_eq!(
        spliced_len(10, &[(2, 4), (6, 9)]),
        Some(5),
        "removing two and three bytes leaves five"
    );
    assert_eq!(
        spliced_len(10, &[(0, 10)]),
        Some(0),
        "removing the whole source leaves zero"
    );
    assert_eq!(
        spliced_len(10, &[(0, 11)]),
        None,
        "a removal longer than the source reports None"
    );
    assert_eq!(
        spliced_len(3, &[(0, 2), (2, 5)]),
        None,
        "a total removal larger than the source reports None"
    );
    assert_eq!(
        spliced_len(10, &[(5, 3)]),
        Some(10),
        "an inverted range removes nothing"
    );
}

#[test]
fn splice_removals_rejects_overlaps_and_orders_ranges() {
    let source = "abcdef";
    assert_eq!(
        splice_removals(source, vec![1..3, 2..5]),
        None,
        "overlapping removals are rejected"
    );
    assert_eq!(
        splice_removals(source, vec![4..5, 1..2]),
        Some("acdf".to_owned()),
        "unsorted disjoint removals are sorted before splicing"
    );
    assert_eq!(
        splice_removals(source, vec![1..3, 3..4]),
        Some("aef".to_owned()),
        "touching removals are accepted"
    );
    let beyond = 9..10;
    assert_eq!(
        splice_removals(source, vec![beyond]),
        None,
        "an out-of-bounds removal is rejected"
    );
}

#[test]
fn splice_removals_is_order_independent_for_equal_starts() {
    let source = "abc";
    let forward = splice_removals(source, vec![0..0, 0..3]);
    let reverse = splice_removals(source, vec![0..3, 0..0]);
    assert_eq!(
        forward,
        Some(String::new()),
        "removing the whole source accepts a zero-width range at the same start"
    );
    assert_eq!(
        forward, reverse,
        "the same removals in either order must produce the same result"
    );
    let nested = splice_removals(source, vec![0..3, 1..1]);
    assert_eq!(
        nested, None,
        "a zero-width range strictly inside another range is still rejected"
    );
}

#[test]
fn splice_removals_rejects_offsets_inside_a_character() {
    // "é" is two bytes (1..3), so offsets 2..3 split it.
    let source = "a\u{e9}b";
    let mid = 2..3;
    assert_eq!(
        splice_removals(source, vec![mid]),
        None,
        "a removal that starts inside a character is rejected"
    );
    let whole = 1..3;
    assert_eq!(
        splice_removals(source, vec![whole]),
        Some("ab".to_owned()),
        "the same range on character boundaries is accepted"
    );
}

/// One invalid-range case: the removals, the expected splice, and the reason.
type InvalidRangeCase<'a> = (&'a [(usize, usize)], Option<&'a str>, &'a str);

#[test]
fn splice_removals_rejects_each_invalid_range_independently() {
    // "aé😀fgh" is ten bytes: a=1, é=2, 😀=4, fgh=3. Each case invalidates a
    // different clause of the range check, so no single clause can be dropped
    // while the others still reject the input.
    let source = "aé😀fgh";
    assert_eq!(source.len(), 10, "the fixture is ten bytes");
    let cases: [InvalidRangeCase<'_>; 10] = [
        (
            &[(10, 12)],
            None,
            "an end past the source length is rejected",
        ),
        (&[(9, 11)], None, "an end one past the source is rejected"),
        (&[(5, 2)], None, "an inverted range is rejected"),
        (
            &[(2, 3)],
            None,
            "a start inside a character is rejected even when the end is a boundary",
        ),
        (
            &[(1, 2)],
            None,
            "an end inside a character is rejected even when the start is a boundary",
        ),
        (
            &[(0, 3)],
            Some("😀fgh"),
            "the same removal on character boundaries is accepted",
        ),
        (
            &[(0, 10), (0, 1)],
            None,
            "unsorted disjoint ranges are rejected",
        ),
        (&[(7, 9), (8, 10)], None, "overlapping ranges are rejected"),
        (
            &[(0, 1), (7, 9), (8, 10)],
            None,
            "an overlap in a later pair is rejected",
        ),
        (
            &[(3, 7), (3, 7)],
            None,
            "a duplicate range overlaps and is rejected",
        ),
    ];
    for (removals, expected, message) in cases {
        let ranges: Vec<std::ops::Range<usize>> =
            removals.iter().map(|&(start, end)| start..end).collect();
        assert_eq!(
            splice_removals(source, ranges).as_deref(),
            expected,
            "{message}: removals {removals:?}"
        );
    }
}

#[test]
fn pair_does_not_overlap_compares_the_previous_end() {
    assert!(
        pair_does_not_overlap(&[(1, 3), (3, 4)], 1),
        "a pair starting at the previous end does not overlap"
    );
    assert!(
        !pair_does_not_overlap(&[(1, 4), (3, 5)], 1),
        "a pair starting before the previous end overlaps"
    );
    assert!(
        !pair_does_not_overlap(&[(3, 5), (1, 2)], 1),
        "an unsorted pair starting after the previous end still fails the ordering"
    );
}

#[rstest]
#[case::inverted(&[(3, 1)], false)]
#[case::inverted_middle(&[(0, 1), (4, 2), (5, 6)], false)]
#[case::second_overlap(&[(0, 1), (2, 4), (3, 6)], false)]
#[case::unsorted(&[(3, 4), (0, 1)], false)]
#[case::second_before_first(&[(5, 6), (0, 1)], false)]
fn ranges_disjoint_checks_every_pair_and_ordering(
    #[case] pairs: &[(usize, usize)],
    #[case] expected: bool,
) {
    assert_eq!(
        ranges_disjoint(pairs),
        expected,
        "ranges_disjoint({pairs:?}) must be {expected}"
    );
}

#[test]
fn spliced_len_returns_none_when_the_removals_exceed_the_source() {
    assert_eq!(
        spliced_len(4, &[(0, 5)]),
        None,
        "a removal wider than the source has no output length"
    );
    assert_eq!(
        spliced_len(4, &[(0, 2), (2, 3)]),
        Some(1),
        "two adjacent removals within the source leave one byte"
    );
}

#[rstest]
#[case::crlf("a\r\n", 1, 3, NewlineMatch::Matched(3))]
#[case::comment_crlf("# note\r\n", 0, 8, NewlineMatch::Matched(8))]
#[case::comment_crlf_with_tail("#\r\nx", 0, 4, NewlineMatch::Matched(3))]
#[case::comment_bare_cr("# a\rx\n", 0, 6, NewlineMatch::Matched(6))]
#[case::cr_at_source_end("a\r", 1, 2, NewlineMatch::Matched(2))]
#[case::cr_truncated_at_range_end("a\rb", 1, 2, NewlineMatch::Truncated)]
#[case::cr_followed_by_text("a\rb", 1, 3, NewlineMatch::NoMatch(1))]
#[case::comment_split_before_lf("# note\r\n", 0, 7, NewlineMatch::Truncated)]
#[case::comment_split_after_cr("# a\rx\n", 0, 5, NewlineMatch::Truncated)]
#[case::lf_only("\nrest", 0, 1, NewlineMatch::Matched(1))]
#[case::crlf_split_by_limit("a\r\n", 0, 2, NewlineMatch::NoMatch(0))]
#[case::space_run_ends_at_limit("   x", 0, 2, NewlineMatch::NoMatch(2))]
#[case::tab_run_ends_at_limit(" \t x", 0, 2, NewlineMatch::NoMatch(2))]
fn match_nl_matches_complete_line_endings_only(
    #[case] source: &str,
    #[case] start: usize,
    #[case] limit: usize,
    #[case] expected: NewlineMatch,
) {
    assert_eq!(
        match_nl(source, start, limit),
        expected,
        "match_nl({source:?}, {start}, {limit}) must classify the line ending"
    );
}
