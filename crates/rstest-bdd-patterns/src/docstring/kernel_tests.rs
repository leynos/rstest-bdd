//! Direct unit tests for the arithmetic kernel.
//!
//! The Verus proof establishes the contracts over unbounded integers; these
//! tests pin the executable edge cases the property suite can miss, such as a
//! zero-width clamp, touching deletion ranges and a removal exactly as long
//! as the source.

use super::{
    kernel::{clamp_to, range_bounds, ranges_disjoint, spliced_len},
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
