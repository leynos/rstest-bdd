//! Equivalence tests between the cached line index and the linear fallback.
//!
//! The fallback serves sources that `line-index` cannot index, so every
//! conversion rule must agree between the two paths. Fixed cases pin the
//! documented edges; property tests cover generated sources containing ASCII,
//! BMP, and non-BMP characters, LF, and CRLF line endings.

use line_index::LineIndex;

use super::*;

proptest! {
    #[test]
    fn cached_and_fallback_position_conversions_agree(
        source in "[a-zA-Z0-9é😀\\r\\n]{0,40}",
        line in 0u32..12,
        character in prop_oneof![0u32..40, Just(u32::MAX)],
    ) {
        let index = LineIndex::new(&source);
        let position = Position::new(line, character);
        prop_assert_eq!(
            position_to_byte_offset_in(&index, &source, position),
            fallback_position_to_byte_offset(&source, position),
            "cached and fallback positions differ for line {} character {}",
            line,
            character
        );
    }

    #[test]
    fn cached_and_fallback_span_conversions_agree(
        source in "[a-zA-Z0-9é😀\\r\\n]{0,40}",
        start in 0usize..200,
        end in 0usize..200,
    ) {
        let index = LineIndex::new(&source);
        let span = Span { start, end };
        prop_assert_eq!(
            span_to_lsp_range(&index, span),
            fallback_span_to_lsp_range(&source, span),
            "cached and fallback spans differ for start {} end {}",
            start,
            end
        );
    }

    #[test]
    fn cached_and_fallback_offset_conversions_agree(
        source in "[a-zA-Z0-9é😀\\r\\n]{0,40}",
        offset in 0usize..200,
    ) {
        let index = LineIndex::new(&source);
        prop_assert_eq!(
            byte_offset_to_position(&index, offset),
            fallback_byte_offset_to_position(&source, offset),
            "cached and fallback offsets differ for {}",
            offset
        );
    }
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
            position_to_byte_offset_in(&index, source, position),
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
            position_to_byte_offset_in(&index, source, position),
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
fn fallback_excludes_crlf_terminator() {
    let source = "abc\r\ndef\r\n";
    let index = LineIndex::new(source);
    for position in [
        Position::new(0, 100),
        Position::new(0, 3),
        Position::new(1, 100),
        Position::new(2, 0),
        Position::new(2, 5),
    ] {
        assert_eq!(
            fallback_position_to_byte_offset(source, position),
            position_to_byte_offset_in(&index, source, position),
            "CRLF fallback mismatch for {position:?}"
        );
    }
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
