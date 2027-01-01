//! Range validation, non-ASCII offsets and error display tests.

use rstest::rstest;

use super::{
    super::{DocStringScanError, Fence, locate},
    FEATURE,
    locate_one_step,
    slice,
};

#[test]
fn rejects_invalid_and_inverted_ranges() {
    let source = FEATURE;
    let inverted_start = 20;
    let inverted_end = 10;
    let inverted = locate(source, inverted_start..inverted_end);
    assert!(
        matches!(inverted, Err(DocStringScanError::InvalidRange { .. })),
        "an inverted range is rejected: {inverted:?}"
    );
    let outside = locate(source, 0..source.len() + 1);
    assert!(
        matches!(outside, Err(DocStringScanError::InvalidRange { .. })),
        "a range past the source is rejected: {outside:?}"
    );
    let start_past = locate(source, source.len() + 1..source.len() + 2);
    assert!(
        matches!(start_past, Err(DocStringScanError::InvalidRange { .. })),
        "a start past the source is rejected: {start_past:?}"
    );
    // An end past the source is rejected without a separate upper bound in
    // the guard: the window lookup fails whether the resume step stays in the
    // source or returns the past-the-end offset.
    let unterminated = concat!("Feature: f\n", "  Scenario: s\n", "    Given a step");
    let directive_end = unterminated
        .find("Given a step")
        .expect("the directive is present");
    let inside_directive = directive_end + "Given a ".len();
    let search_end = unterminated.len() + 1;
    let end_past = locate(unterminated, inside_directive..search_end);
    assert_eq!(
        end_past,
        Err(DocStringScanError::InvalidRange {
            start: inside_directive,
            end: search_end,
        }),
        "an end past the source with an in-bounds start is an invalid range"
    );
}

#[test]
fn an_empty_range_is_valid_and_holds_no_docstring() {
    let source = FEATURE;
    let inside = locate(source, 20..20);
    assert_eq!(
        inside,
        Ok(None),
        "an empty range inside the source is valid and holds no DocString"
    );
    let end = source.len();
    let at_source_end = locate(source, end..end);
    assert_eq!(
        at_source_end,
        Ok(None),
        "an empty range at the source end is valid and holds no DocString"
    );
}

#[test]
fn non_ascii_before_the_opener_keeps_byte_ranges() {
    let source = concat!(
        "Feature: café ☕\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      corps\n",
        "      \"\"\"\n",
    );
    let location = locate_one_step(source);
    assert_eq!(
        location.annotation_text(source),
        Some("json"),
        "multibyte characters before the opener do not shift the annotation"
    );
    assert_eq!(
        slice(source, &location.opener),
        Some("\"\"\""),
        "the opener range covers exactly the fence run"
    );
}

#[test]
fn a_range_starting_inside_the_directive_line_resumes_at_the_next_line() {
    let directive = FEATURE
        .find("Given a step")
        .expect("the directive is present");
    // Start mid-directive, where the rest of the line holds real text, so
    // skipping the remainder of the line is load-bearing: without the resume
    // the scanner would read "step" as an unexpected statement.
    let inside_directive = directive + "Given a ".len();
    let location = locate(FEATURE, inside_directive..FEATURE.len())
        .expect("scan succeeds")
        .expect("a DocString is present");
    assert_eq!(
        location.annotation_text(FEATURE),
        Some("json"),
        "the directive line is skipped, not rejected as a statement"
    );
}

#[rstest]
#[case::unexpected(
    DocStringScanError::UnexpectedStatement { offset: 17 },
    "unexpected statement at byte 17 before a DocString",
)]
#[case::missing_quotes(
    DocStringScanError::MissingClosingFence { opener: 9, fence: Fence::Quotes },
    "DocString opened with \"\"\" at byte 9 has no closing fence in its range",
)]
#[case::missing_backticks(
    DocStringScanError::MissingClosingFence { opener: 9, fence: Fence::Backticks },
    "DocString opened with ``` at byte 9 has no closing fence in its range",
)]
#[case::invalid_range(
    DocStringScanError::InvalidRange { start: 20, end: 10 },
    "invalid DocString scan range 20..10",
)]
#[case::invalid_closing_quotes(
    DocStringScanError::InvalidClosingFence { offset: 31, fence: Fence::Quotes },
    "DocString closing fence \"\"\" at byte 31 is not followed by a line ending, trailing whitespace or a comment",
)]
#[case::invalid_closing_backticks(
    DocStringScanError::InvalidClosingFence { offset: 31, fence: Fence::Backticks },
    "DocString closing fence ``` at byte 31 is not followed by a line ending, trailing whitespace or a comment",
)]
fn scan_error_display_names_the_problem(#[case] error: DocStringScanError, #[case] expected: &str) {
    assert_eq!(
        error.to_string(),
        expected,
        "the error message states the failure"
    );
}

#[test]
fn opening_line_before_a_recorded_range_end_reads_no_further() {
    // `"""json` extends five bytes past the fence. A three-byte search sees
    // only `"""`, so the unseen `json` suffix must not turn the opener into
    // an unexpected statement; the range simply has no closing line.
    let source = "\"\"\"json\n";
    assert_eq!(
        locate(source, 0..3),
        Err(DocStringScanError::MissingClosingFence {
            opener: 0,
            fence: Fence::Quotes,
        }),
        "a three-byte range sees only the bare fence and no closing line"
    );
    let closed = format!("{source}body\n\"\"\"\n");
    let full = locate(&closed, 0..closed.len())
        .expect("the full range scans")
        .expect("the full range sees the annotated opener");
    assert_eq!(
        full.annotation_text(&closed),
        Some("json"),
        "the full range still recognizes the annotation"
    );
    assert_eq!(
        locate(&closed, 0..3),
        Err(DocStringScanError::MissingClosingFence {
            opener: 0,
            fence: Fence::Quotes,
        }),
        "the truncated range still stops at its end even when a closer follows the opener line"
    );
}

#[test]
fn fence_opening_line_excludes_crlf_and_lf_endings() {
    assert_eq!(
        Fence::from_opening_line("  \"\"\"json\r\n"),
        Some((Fence::Quotes, "json")),
        "the CRLF ending is not part of the suffix"
    );
    assert_eq!(
        Fence::from_opening_line("  ```text\n"),
        Some((Fence::Backticks, "text")),
        "the LF ending is not part of the suffix"
    );
    assert_eq!(
        Fence::from_opening_line("  \"\"\"json"),
        Some((Fence::Quotes, "json")),
        "a line without an ending keeps its suffix"
    );
}
