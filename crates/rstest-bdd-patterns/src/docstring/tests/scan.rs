//! Scanner-level tests for range bounds, lookahead and whitespace skipping.
//!
//! These drive the `match_nl` and `find_closing` helpers directly so the
//! scanned bytes and the skip offsets are observable, not only the ranges
//! `locate` happens to return.

use rstest::rstest;

use super::{
    super::{
        DocStringScanError,
        locate,
        scan::{
            NewlineMatch,
            find_closing,
            match_nl,
            next_body_position,
            parse_opening,
            range_within,
        },
    },
    closing::feature_with,
    slice,
    step_line_end,
};

#[test]
fn range_within_requires_both_bounds_inside_the_outer_range() {
    let source = "abcdef";
    assert_eq!(
        range_within(source, &(2..5), 0, 3),
        None,
        "a start before the outer range is rejected even when the end lies inside it"
    );
    assert_eq!(
        range_within(source, &(2..5), 3, 6),
        None,
        "an end past the outer range is rejected even when the start lies inside it"
    );
    assert_eq!(
        range_within(source, &(2..5), 3, 4),
        Some(3..4),
        "both bounds inside the outer range and on character boundaries are accepted"
    );
}

#[test]
fn range_within_rejects_an_end_inside_a_multibyte_character() {
    let source = "aé";
    assert_eq!(
        range_within(source, &(0..source.len()), 0, 2),
        None,
        "an end that splits a character is not a source slice"
    );
}

/// One `next_body_position` input and the result it must return.
struct NextStepCase {
    /// The scanned text.
    source: &'static str,
    /// The cursor passed to the helper.
    cursor: usize,
    /// The whitespace-run end reported by `match_nl`.
    resume: usize,
    /// The end of the search range.
    search_end: usize,
    /// The next body position, or `None` when the range ended.
    expected: Option<usize>,
}

#[rstest]
#[case::resume(NextStepCase { source: "abcdef", cursor: 1, resume: 3, search_end: 5, expected: Some(3) })]
#[case::ascii(NextStepCase { source: "abc", cursor: 0, resume: 0, search_end: 3, expected: Some(1) })]
#[case::utf8(NextStepCase { source: "aé", cursor: 1, resume: 1, search_end: 3, expected: Some(3) })]
#[case::range_end_before_next_char(NextStepCase { source: "a", cursor: 0, resume: 0, search_end: 0, expected: None })]
#[case::cursor_inside_character(NextStepCase { source: "é", cursor: 1, resume: 1, search_end: 2, expected: None })]
fn next_body_position_stays_inside_source_and_range(#[case] case: NextStepCase) {
    let NextStepCase {
        source,
        cursor,
        resume,
        search_end,
        expected,
    } = case;
    assert_eq!(
        next_body_position(source, cursor, resume, search_end),
        expected,
        "cursor {cursor} in {source:?} with resume {resume} and range end {search_end}"
    );
}

#[rstest]
#[case::attached_tag("@tag")]
#[case::not_a_tag(" xy")]
fn a_closing_tail_without_a_separated_tag_is_invalid(#[case] trailing: &str) {
    let source = feature_with(
        "      \"\"\"\n",
        &format!("      body\"\"\"{trailing}\n    And another\n"),
    );
    let start = step_line_end(&source).expect("the step line ends");
    let end = source.find("And another").expect("the next step");
    let located = locate(&source, start..end);
    assert!(
        matches!(located, Err(DocStringScanError::InvalidClosingFence { .. })),
        "a closing fence followed by {trailing:?} is not a valid close: {located:?}"
    );
}

#[test]
fn an_empty_range_never_reads_the_byte_at_its_start() {
    assert_eq!(
        match_nl("\nX", 0, 0),
        NewlineMatch::NoMatch(0),
        "a newline at the start of an empty range is not matched"
    );
    assert_eq!(
        match_nl("\r\n", 0, 0),
        NewlineMatch::NoMatch(0),
        "a CRLF at the start of an empty range is not matched"
    );
    assert_eq!(
        match_nl("  #x\n", 0, 0),
        NewlineMatch::NoMatch(0),
        "a comment at the start of an empty range is not matched"
    );
}

#[test]
fn match_nl_never_reads_a_hash_at_the_limit() {
    // `limit` sits on the `#`. The old lookahead read that byte, recognized a
    // comment and returned a match past the limit; the guard must stop first.
    let source = "  #x\nmore";
    assert_eq!(
        match_nl(source, 0, 2),
        NewlineMatch::NoMatch(2),
        "the hash at byte 2 is outside the range and cannot start a comment"
    );
    assert_eq!(
        match_nl(source, 0, 3),
        NewlineMatch::Truncated,
        "a comment cut by the limit after its hash is truncated"
    );
    assert_eq!(
        match_nl(source, 0, 5),
        NewlineMatch::Matched(5),
        "a comment whose newline lies inside the range matches it"
    );
    assert_eq!(
        match_nl(source, 9, 9),
        NewlineMatch::NoMatch(9),
        "a start at the limit reports no match at the limit"
    );
}

#[rstest]
#[case::lf("  # note\n", 9)]
#[case::crlf("  # note\r\n", 10)]
#[case::tab_then_hash("\t#x\n", 4)]
#[case::blank("\r\n", 2)]
fn matched_offsets_never_pass_the_limit(#[case] source: &str, #[case] expected: usize) {
    let matched = match_nl(source, 0, source.len());
    assert_eq!(
        matched,
        NewlineMatch::Matched(expected),
        "the match ends inside the range"
    );
    assert!(
        expected <= source.len(),
        "the matched offset {expected} stays within the range"
    );
}

#[test]
fn a_range_ending_before_the_hash_does_not_read_the_comment() {
    let source = concat!(
        "Feature: f\n",
        "  Scenario: s\n",
        "    Given a step\n",
        "      \"\"\"json\n",
        "      body\n",
        "      # \"\"\"\n",
        "      \"\"\"\n",
    );
    let start = step_line_end(source).expect("the step line ends");
    let hash = source.find("# \"").expect("the comment hash");
    let located = locate(source, start..hash);
    assert!(
        matches!(located, Err(DocStringScanError::MissingClosingFence { .. })),
        "a range ending right before a comment hash cannot close the block: {located:?}"
    );
    let full = locate(source, start..source.len())
        .expect("the full range scans")
        .expect("the full range has a block");
    assert_eq!(
        slice(source, &full.content),
        Some("json\n      body\n      # \"\"\"\n      "),
        "with the comment inside the range it is body text, not a closer"
    );
}

#[test]
fn a_long_whitespace_run_is_skipped_in_one_step() {
    let run = 24;
    let source = format!("{}x", " ".repeat(run));
    assert_eq!(
        match_nl(&source, 0, source.len()),
        NewlineMatch::NoMatch(run),
        "the whole whitespace run is reported as one skip target"
    );
    for cursor in 0..run {
        assert_eq!(
            match_nl(&source, cursor, source.len()),
            NewlineMatch::NoMatch(run),
            "cursor {cursor} inside the run jumps straight to its end"
        );
    }
    let limited = match_nl(&source, 0, run);
    assert_eq!(
        limited,
        NewlineMatch::NoMatch(run),
        "a range ending at the run's end reports the range end as the skip target"
    );
}

#[test]
fn trailing_spaces_are_skipped_before_a_closer() {
    let source =
        "Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"\n      a   \n      \"\"\"\n";
    let start = step_line_end(source).expect("the step line ends");
    let located = locate(source, start..source.len())
        .expect("the scan succeeds")
        .expect("a block is present");
    assert_eq!(
        slice(source, &located.content),
        Some("\n      a   \n      "),
        "spaces before ordinary text stay in the content"
    );
}

#[test]
fn a_large_whitespace_body_scans_linearly() {
    let spaces = 500_000;
    let mut source =
        String::from("Feature: f\n  Scenario: s\n    Given a step\n      \"\"\"\n      ");
    source.push_str(&" ".repeat(spaces));
    source.push_str("x\n      \"\"\"\n");
    let start = step_line_end(&source).expect("the step line ends");
    let began = std::time::Instant::now();
    let located = locate(&source, start..source.len())
        .expect("the scan succeeds")
        .expect("a block is present");
    let elapsed = began.elapsed();
    assert_eq!(
        located.content.len(),
        "\n      ".len() + spaces + "x\n      ".len(),
        "the content covers the long whitespace run and the text after it"
    );
    assert!(
        elapsed.as_secs() < 10,
        "a {spaces}-byte whitespace run must scan in linear time, took {elapsed:?}"
    );
}

#[rstest]
#[case::quotes("\"\"\"")]
#[case::backticks("```")]
fn a_closer_at_the_range_end_without_trailing_bytes_is_missing(#[case] fence: &str) {
    let source = format!(
        "Feature: f\n  Scenario: s\n    Given a step\n      {fence}\n      body\n      {fence}\n"
    );
    let start = step_line_end(&source).expect("the step line ends");
    let closer_start = source.rfind(fence).expect("closer");
    let opener = parse_opening(&source, start, closer_start).expect("opener line");
    assert_eq!(opener.fence.as_str(), fence, "the opener family is parsed");
    let error = find_closing(&source, &opener, &(start..closer_start))
        .expect_err("a range ending at the fence start has no closer");
    assert!(
        matches!(
            error,
            DocStringScanError::MissingClosingFence { fence: family, .. } if family == opener.fence
        ),
        "the missing closer names the opened family: {error:?}"
    );
}
