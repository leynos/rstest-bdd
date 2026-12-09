//! Unit tests for handler utility helpers.

use line_index::LineIndex;
use proptest::prelude::*;
use rstest::{fixture, rstest};

use super::*;

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn two_line_source() -> &'static str { "Feature: demo\n  Scenario: s\n" }

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn three_line_source() -> &'static str { "Feature: demo\n  Scenario: s\n    Given a step\n" }

/// Convert a byte offset using a fresh index over `source`.
fn byte_offset_to_position_in(source: &str, byte_offset: usize) -> Position {
    byte_offset_to_position(&LineIndex::new(source), byte_offset)
}

#[rstest]
#[case(0, 0, 0)]
#[case(9, 0, 9)]
#[case(14, 1, 0)]
#[case(16, 1, 2)]
fn byte_offset_to_position_in_two_line_source(
    two_line_source: &str,
    #[case] byte_offset: usize,
    #[case] line: u32,
    #[case] character: u32,
) {
    assert_eq!(
        byte_offset_to_position_in(two_line_source, byte_offset),
        Position::new(line, character),
        "byte offset {byte_offset} should map to ({line}, {character})"
    );
}

#[test]
fn gherkin_span_to_lsp_range_single_line() {
    let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
    // "Given a step" is on line 2 (0-indexed), starting at column 4
    let span = Span { start: 32, end: 44 };
    let range = gherkin_span_to_lsp_range(source, span);
    assert_eq!(range.start.line, 2);
    assert_eq!(range.start.character, 4);
    assert_eq!(range.end.line, 2);
    assert_eq!(range.end.character, 16);
}

#[test]
fn handles_empty_source() {
    let source = "";
    let span = Span { start: 0, end: 0 };
    let range = gherkin_span_to_lsp_range(source, span);
    assert_eq!(range.start.line, 0);
    assert_eq!(range.start.character, 0);
    assert_eq!(range.end.line, 0);
    assert_eq!(range.end.character, 0);
}

#[test]
fn byte_offset_to_position_counts_utf16_code_units() {
    // Emoji U+1F600 (😀) is outside the BMP and requires 2 UTF-16 code units
    let source = "hello😀";
    let pos = byte_offset_to_position_in(source, source.len());
    // 5 ASCII chars (1 UTF-16 code unit each) + 1 emoji (2 UTF-16 code units) = 7
    assert_eq!(pos.character, 7);
}

#[test]
fn byte_offset_to_position_handles_mixed_characters() {
    // Mix of ASCII, BMP (é = U+00E9), and non-BMP (🎉 = U+1F389)
    let source = "café🎉";
    let pos = byte_offset_to_position_in(source, source.len());
    // 'c' (1) + 'a' (1) + 'f' (1) + 'é' (1, BMP) + '🎉' (2, non-BMP) = 6
    assert_eq!(pos.character, 6);
}

#[rstest]
#[case(0, 0, 0)]
#[case(0, 9, 9)]
#[case(1, 0, 14)]
#[case(1, 2, 16)]
fn lsp_position_to_byte_offset_in_two_line_source(
    two_line_source: &str,
    #[case] line: u32,
    #[case] character: u32,
    #[case] expected_offset: usize,
) {
    assert_eq!(
        lsp_position_to_byte_offset(two_line_source, Position::new(line, character)),
        expected_offset
    );
}

#[rstest]
#[case(32, 2, 4)]
fn byte_offset_to_position_in_three_line_source(
    three_line_source: &str,
    #[case] byte_offset: usize,
    #[case] line: u32,
    #[case] character: u32,
) {
    assert_eq!(
        byte_offset_to_position_in(three_line_source, byte_offset),
        Position::new(line, character),
        "byte offset {byte_offset} should map to ({line}, {character})"
    );
}

#[rstest]
#[case(2, 4, 32)]
fn lsp_position_to_byte_offset_in_three_line_source(
    three_line_source: &str,
    #[case] line: u32,
    #[case] character: u32,
    #[case] expected_offset: usize,
) {
    assert_eq!(
        lsp_position_to_byte_offset(three_line_source, Position::new(line, character)),
        expected_offset
    );
}

#[test]
fn lsp_position_to_byte_offset_handles_empty_source() {
    let source = "";
    let offset = lsp_position_to_byte_offset(source, Position::new(0, 0));
    assert_eq!(offset, 0);
}

#[test]
fn lsp_position_to_byte_offset_handles_non_bmp_characters() {
    // Emoji U+1F600 (😀) is outside the BMP and requires 2 UTF-16 code units
    let source = "hello😀world";
    // After "hello" (5 chars) + emoji (2 UTF-16 units) = column 7
    // "world" starts at byte 5 + 4 (emoji UTF-8) = 9
    let offset = lsp_position_to_byte_offset(source, Position::new(0, 7));
    assert_eq!(offset, 9);
    assert_eq!(lsp_position_to_byte_offset(source, Position::new(0, 6)), 9);
}

#[test]
fn lsp_position_to_byte_offset_roundtrip() {
    let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
    // Test roundtrip: byte -> position -> byte
    for byte_offset in [0, 9, 14, 16, 32, 44] {
        let pos = byte_offset_to_position_in(source, byte_offset);
        let recovered = lsp_position_to_byte_offset(source, pos);
        assert_eq!(
            recovered, byte_offset,
            "roundtrip failed for offset {byte_offset}"
        );
    }
}

proptest! {
    #[test]
    fn character_boundaries_roundtrip(source in "[a-zA-Z0-9😀é\\n]{0,40}") {
        for byte_offset in source.char_indices().map(|(offset, _)| offset).chain(std::iter::once(source.len())) {
            let position = byte_offset_to_position_in(&source, byte_offset);
            prop_assert_eq!(lsp_position_to_byte_offset(&source, position), byte_offset);
        }
    }
}

#[rstest]
#[case(0, 0, 0)]
#[case(0, 9, 9)]
#[case(1, 0, 14)]
#[case(1, 2, 16)]
fn position_to_byte_offset_uses_cached_index(
    two_line_source: &str,
    #[case] line: u32,
    #[case] character: u32,
    #[case] expected_offset: usize,
) {
    let index = LineIndex::new(two_line_source);
    assert_eq!(
        position_to_byte_offset(&index, Position::new(line, character)),
        expected_offset,
        "cached index conversion failed for ({line}, {character})"
    );
}

#[test]
fn fallback_conversions_match_cached_index_conversions() {
    let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
    let index = LineIndex::new(source);
    for (line, character) in [
        (0, 0),
        (0, 9),
        (1, 0),
        (1, 2),
        (2, 4),
        (2, 100),
        (0, u32::MAX),
        (3, 0),
        (3, 5),
        (9, 0),
        (u32::MAX, u32::MAX),
    ] {
        let position = Position::new(line, character);
        assert_eq!(
            fallback_position_to_byte_offset(source, position),
            position_to_byte_offset(&index, position),
            "position fallback mismatch for ({line}, {character})"
        );
    }
    for span in [Span { start: 0, end: 0 }, Span { start: 32, end: 44 }] {
        assert_eq!(
            fallback_span_to_lsp_range(source, span),
            span_to_lsp_range(&index, span),
            "span fallback mismatch"
        );
    }
}

#[test]
fn fallback_handles_non_bmp_and_clamping() {
    let source = "hello😀world\nabc\n";
    let index = LineIndex::new(source);
    for position in [
        Position::new(0, 6),
        Position::new(0, 7),
        Position::new(1, 100),
    ] {
        assert_eq!(
            fallback_position_to_byte_offset(source, position),
            position_to_byte_offset(&index, position),
            "fallback mismatch for {position:?}"
        );
    }
}

#[test]
fn fallback_byte_offset_clamps_unrepresentable_offsets() {
    let source = "abc\ndef";
    let index = LineIndex::new(source);
    assert_eq!(
        fallback_byte_offset_to_position(source, usize::MAX),
        byte_offset_to_position(&index, usize::MAX),
        "fallback should clamp an unrepresentable offset"
    );
}

#[test]
fn saturating_u32_clamps_wide_components() {
    assert_eq!(saturating_u32(0), 0, "zero should be representable");
    assert_eq!(
        saturating_u32(u64::from(u32::MAX) - 1),
        u32::MAX - 1,
        "the largest representable value should be preserved"
    );
    assert_eq!(
        saturating_u32(u64::from(u32::MAX)),
        u32::MAX,
        "u32::MAX should be preserved"
    );
    assert_eq!(
        saturating_u32(u64::from(u32::MAX) + 1),
        u32::MAX,
        "values above u32::MAX should clamp"
    );
    assert_eq!(
        saturating_u32(u64::MAX),
        u32::MAX,
        "the widest value should clamp"
    );
}

#[test]
fn source_length_guard_uses_the_line_index_limit() {
    assert!(
        !needs_linear_fallback(MAX_LINE_INDEX_SOURCE_LEN - 1),
        "the largest supported source should use the cached index"
    );
    assert!(
        needs_linear_fallback(MAX_LINE_INDEX_SOURCE_LEN),
        "the line index limit should select the fallback"
    );
    assert!(
        needs_linear_fallback(usize::MAX),
        "every larger length should select the fallback"
    );
}

#[test]
fn span_to_lsp_range_uses_cached_index() {
    let source = "Feature: demo\n  Scenario: s\n    Given a step\n";
    let index = LineIndex::new(source);
    let span = Span { start: 32, end: 44 };
    let range = span_to_lsp_range(&index, span);
    assert_eq!(
        range.start,
        Position::new(2, 4),
        "cached index should locate the span start on line 2"
    );
    assert_eq!(
        range.end,
        Position::new(2, 16),
        "cached index should locate the span end on line 2"
    );
}

#[test]
fn lsp_position_to_byte_offset_clamps_to_end_of_line() {
    let source = "abc\ndef\n";
    // Request column 100 on line 0 - should clamp to end of "abc" (byte 3)
    let offset = lsp_position_to_byte_offset(source, Position::new(0, 100));
    assert_eq!(offset, 3, "should clamp to end of line 0");

    // Request column 100 on line 1 - should clamp to end of "def" (byte 7)
    let offset = lsp_position_to_byte_offset(source, Position::new(1, 100));
    assert_eq!(offset, 7, "should clamp to end of line 1");
}

#[test]
fn lsp_position_to_byte_offset_clamps_to_eof_on_final_line() {
    let source = "abc\ndef"; // No trailing newline
    // Request column 100 on line 1 - should clamp to end of file (byte 7)
    let offset = lsp_position_to_byte_offset(source, Position::new(1, 100));
    assert_eq!(offset, 7, "should clamp to end of file");
}

#[test]
fn lsp_position_to_byte_offset_clamps_past_final_empty_line() {
    let source = "abc\n"; // The normalized index retains a final empty line
    // Request column 100 on the empty line after the trailing newline - should
    // clamp to end of file (byte 4) rather than the start of the text.
    let offset = lsp_position_to_byte_offset(source, Position::new(1, 100));
    assert_eq!(offset, 4, "should clamp to end of file");
}

#[test]
fn lsp_position_to_byte_offset_clamps_line_past_eof() {
    let source = "abc\n";
    // A line beyond even the final empty line clamps to the end of the text.
    let offset = lsp_position_to_byte_offset(source, Position::new(5, 0));
    assert_eq!(offset, 4, "should clamp to end of file");
}
