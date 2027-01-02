//! Tests for the capture completeness predicate and the bounded decoders.
//!
//! The cases exercise the real adapters: the shared completeness rule, the
//! Cargo build-message decoder, and the registry dump preflight/typed decode
//! pair. A test-only full-decode oracle for property comparisons lives here as
//! well, so the shipped adapters are always compared against an independent
//! implementation.

use std::{process::Command, time::Duration};

use proptest::prelude::*;
use rstest::rstest;
use rstest_bdd_harness::nested_cargo::{CollectionTerminal, run_bounded_capture};

use super::{
    admission::DumpCost,
    decode::{
        CaptureError,
        MessageError,
        decode_registry_dump,
        decode_test_binaries,
        incomplete_reason,
        require_complete,
    },
    dump::{DumpError, preflight},
};

#[rstest]
#[case::clean_eof(CollectionTerminal::Eof, false, false)]
#[case::discarded_excess(CollectionTerminal::Eof, true, true)]
#[case::read_error(
    CollectionTerminal::ReadError(std::io::Error::other("boom")),
    false,
    true
)]
#[case::deadline(CollectionTerminal::CollectionDeadline, false, true)]
#[case::deadline_after_excess(CollectionTerminal::CollectionDeadline, true, true)]
fn only_clean_eof_without_excess_is_complete(
    #[case] terminal: CollectionTerminal,
    #[case] discarded: bool,
    #[case] incomplete: bool,
) {
    let reason = incomplete_reason(&terminal, discarded, 64);
    assert_eq!(
        reason.is_some(),
        incomplete,
        "completeness must require EOF with no discarded excess",
    );
}

#[test]
fn a_valid_json_prefix_of_a_capped_stream_is_refused() {
    // The harness retains only the prefix and marks excess: a complete-looking
    // JSON document in the retained bytes must still be refused.
    let document = r#"{"steps":[],"scenarios":[],"bypassed_steps":[]}"#;
    let mut cmd = Command::new("sh");
    cmd.args(["-c", &format!("printf '%sX' '{document}'")]);
    let capture = run_bounded_capture(&mut cmd, Duration::from_secs(10), document.len())
        .expect("capture runs");
    let error = require_complete(capture.stdout(), document.len())
        .expect_err("a capped stream must not be complete even if its prefix parses");
    assert!(
        matches!(error, CaptureError::SizeExceeded { limit } if limit == document.len()),
        "a capped stream reports its bound: {error}",
    );
    assert!(
        preflight(capture.stdout().bytes(), 4096).is_ok(),
        "the retained prefix really does look like a complete JSON document",
    );
}

#[test]
fn a_json_document_exactly_at_the_stream_limit_is_accepted() {
    let document = r#"{"steps":[],"scenarios":[],"bypassed_steps":[]}"#;
    let mut cmd = Command::new("sh");
    cmd.args(["-c", &format!("printf '%s' '{document}'")]);
    let capture = run_bounded_capture(&mut cmd, Duration::from_secs(10), document.len())
        .expect("capture runs");
    let bytes =
        require_complete(capture.stdout(), document.len()).expect("exact-limit EOF is complete");
    let cost = preflight(bytes, 1024).expect("a valid document preflights");
    assert_eq!(
        cost,
        DumpCost {
            bytes: 0,
            steps: 0,
            scenarios: 0,
            bypassed_steps: 0
        },
        "empty collections count zero entries",
    );
}

#[test]
fn a_deadline_stream_with_a_valid_json_prefix_is_refused() {
    // A child that prints a valid document and then leaves an inherited writer
    // holding the pipe: collection stops at the deadline with the prefix intact
    // and complete-looking, which must not be parsed.
    let document = r#"{"steps":[]}"#;
    let mut cmd = Command::new("sh");
    cmd.args(["-c", &format!("printf '%s' '{document}'; sleep 30 &")]);
    let capture = run_bounded_capture(&mut cmd, Duration::from_secs(10), 1024)
        .expect("capture returns at the collection grace deadline");
    assert!(
        matches!(
            capture.stdout().terminal(),
            CollectionTerminal::CollectionDeadline
        ),
        "the descendant's open pipe leaves collection at the deadline",
    );
    let error = require_complete(capture.stdout(), 1024)
        .expect_err("a deadline stream must not be complete");
    assert!(
        matches!(error, CaptureError::DeadlineExpired),
        "a deadline stream reports the deadline: {error}",
    );
    assert_eq!(
        capture.stdout().bytes(),
        document.as_bytes(),
        "the complete-looking prefix is still retained for diagnostics",
    );
}

#[test]
fn trailing_bytes_after_a_valid_document_are_refused() {
    let document = br#"{"steps":[]} extra"#;
    let error = preflight(document, 1024).expect_err("trailing junk must fail preflight");
    assert!(
        matches!(error, DumpError::Malformed { .. }),
        "trailing bytes are a malformed document: {error}",
    );
}

#[test]
fn an_oversized_entry_is_refused_before_owned_decode() {
    let big = "x".repeat(200);
    let document = format!(
        r#"{{"steps":[{{"library":"l","keyword":"Given","pattern":"{big}","file":"f","line":1,"used":false}}]}}"#
    );
    let error = preflight(document.as_bytes(), 64).expect_err("an oversized entry must be refused");
    let message = error.to_string();
    assert!(
        message.contains("steps entry 0") && message.contains("record limit"),
        "the refusal names the collection, index, and bound: {message}",
    );
}

#[test]
fn unknown_fields_are_ignored_by_preflight_and_decode() {
    let document = r#"{
        "future": {"nested": [1, 2, 3]},
        "steps": [{"keyword":"Given","pattern":"x","file":"f","line":1,"used":false,"unknown":true}],
        "scenarios": [],
        "bypassed_steps": []
    }"#;
    let cost = preflight(document.as_bytes(), 4096).expect("unknown fields preflight");
    assert_eq!(cost.steps, 1, "the known entry is still counted");
    let dump = decode_registry_dump(document.as_bytes()).expect("unknown fields decode");
    assert_eq!(dump.steps.len(), 1, "the known entry is decoded");
}

#[test]
fn a_malformed_build_message_is_reported_rather_than_skipped() {
    let stream = concat!(
        r#"{"reason": "compiler-artifact", "target": "not-an-object"}"#,
        "\n"
    );
    let stream = stream.as_bytes();
    let error = decode_test_binaries(stream, 4096).expect_err("malformed JSON must be an error");
    assert!(
        matches!(error, MessageError::Malformed { line: 1, .. }),
        "the failure names the offending line: {error}",
    );
}

#[test]
fn plain_progress_lines_between_messages_are_ignored() {
    let stream = concat!(
        "   Compiling demo v0.1.0\n",
        "{\"reason\":\"build-finished\",\"success\":true}\n",
        "Finished `test` profile target(s) in 0.1s\n",
    );
    let binaries = decode_test_binaries(stream.as_bytes(), 4096).expect("progress text is ignored");
    assert!(
        binaries.is_empty(),
        "no executable is reported for a finished-only stream: {binaries:?}",
    );
}

#[test]
fn an_oversized_build_message_is_refused_before_decode() {
    let long = "a".repeat(500);
    let line = format!("{{\"reason\":\"future-kind\",\"payload\":\"{long}\"}}");
    let error = decode_test_binaries(line.as_bytes(), 128).expect_err("oversized record refused");
    assert!(
        matches!(error, MessageError::RecordTooLarge { line: 1, bytes, .. } if bytes == line.len()),
        "the refusal reports the record's byte length: {error}",
    );
}

#[test]
fn a_build_message_exactly_at_the_record_limit_is_accepted() {
    // The limit is inclusive: a record whose length equals the limit decodes,
    // and one byte more is refused. Without the accepted case, a `>` mutated
    // to `>=` would never be observed.
    let line = r#"{"reason":"build-finished","success":true}"#;
    let limit = line.len();
    let binaries = decode_test_binaries(line.as_bytes(), limit)
        .expect("a record exactly at the limit is accepted");
    assert!(
        binaries.is_empty(),
        "a build-finished record names no executable: {binaries:?}",
    );
    let error = decode_test_binaries(line.as_bytes(), limit - 1)
        .expect_err("one byte below the record's length refuses it");
    assert!(
        matches!(error, MessageError::RecordTooLarge { bytes, .. } if bytes == line.len()),
        "the refusal names the record's byte length: {error}",
    );
}

#[test]
fn unknown_cargo_message_reasons_remain_ignorable() {
    let stream = b"{\"reason\":\"future-kind\",\"payload\":\"value\"}\n";
    let binaries =
        decode_test_binaries(stream, 4096).expect("an unknown reason stays forward compatible");
    assert!(
        binaries.is_empty(),
        "an unhandled message contributes no executable: {binaries:?}",
    );
}

#[test]
fn a_truncated_unknown_reason_record_is_rejected() {
    // Serde reports the unknown tag before reading the rest of the object, so
    // forward compatibility must still require a complete JSON value.
    let stream = b"{\"reason\":\"future-kind\",\"payload\":\"value\"\n";
    let error = decode_test_binaries(stream, 4096)
        .expect_err("a truncated unknown-reason record is malformed data");
    assert!(
        matches!(error, MessageError::Malformed { line: 1, .. }),
        "the refusal names the offending line: {error}",
    );
}

/// A minimal valid dump object with the given number of steps.
fn dump_with_steps(count: usize) -> String {
    let steps: Vec<String> = (0..count)
        .map(|index| {
            format!(
                r#"{{"keyword":"Given","pattern":"p{index}","file":"f","line":{index},"used":false}}"#
            )
        })
        .collect();
    format!(
        r#"{{"steps":[{}],"scenarios":[],"bypassed_steps":[]}}"#,
        steps.join(",")
    )
}

#[test]
fn preflight_counts_and_typed_decode_agree() {
    let document = dump_with_steps(3);
    let cost = preflight(document.as_bytes(), 4096).expect("preflight succeeds");
    let dump = decode_registry_dump(document.as_bytes()).expect("decode succeeds");
    assert_eq!(
        cost.steps,
        dump.steps.len(),
        "preflight entry count matches the decoded vector",
    );
    assert_eq!(
        cost.scenarios, 0,
        "an absent scenarios array counts zero entries",
    );
}

fn step_entry() -> impl Strategy<Value = String> {
    (0usize..100, "[a-z]{1,8}", "[a-z]{1,8}").prop_map(|(line, pattern, file)| {
        format!(
            r#"{{"keyword":"Given","pattern":"{pattern}","file":"{file}","line":{line},"used":false}}"#
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Preflight entry counts equal the independent full-decode counts for
    /// arbitrary step lists, and typed decode succeeds whenever preflight does.
    #[test]
    fn preflight_agrees_with_the_full_decode_oracle(
        entries in prop::collection::vec(step_entry(), 0..8),
        limit in 32usize..8192,
    ) {
        let document = format!(
            r#"{{"steps":[{}],"scenarios":[],"bypassed_steps":[]}}"#,
            entries.join(",")
        );
        let oracle: serde_json::Value =
            serde_json::from_str(&document).expect("the generated document is valid JSON");
        let expected_steps = oracle
            .get("steps")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        match preflight(document.as_bytes(), limit) {
            Ok(cost) => {
                prop_assert_eq!(cost.steps, expected_steps, "entry count matches the oracle");
                prop_assert!(cost.scenarios == 0 && cost.bypassed_steps == 0);
                let dump = decode_registry_dump(document.as_bytes())
                    .expect("a preflighted document must decode");
                prop_assert_eq!(dump.steps.len(), expected_steps);
            }
            Err(DumpError::RecordTooLarge { bytes, limit: reported, .. }) => {
                prop_assert!(bytes > reported, "only an oversized entry is refused");
            }
            Err(other) => prop_assert!(false, "unexpected preflight failure: {other}"),
        }
    }

    /// Lowering the record limit by one below the largest entry refuses the
    /// document; the exact limit accepts it.
    #[test]
    fn the_record_limit_is_inclusive(
        entries in prop::collection::vec(step_entry(), 1..4),
    ) {
        let document = format!(
            r#"{{"steps":[{}],"scenarios":[],"bypassed_steps":[]}}"#,
            entries.join(",")
        );
        let max_entry = entries.iter().map(String::len).max().unwrap_or(0);
        prop_assert!(preflight(document.as_bytes(), max_entry).is_ok());
        let one_below = preflight(document.as_bytes(), max_entry - 1);
        prop_assert!(
            matches!(one_below, Err(DumpError::RecordTooLarge { .. })),
            "one byte below the largest entry must be refused: {one_below:?}"
        );
    }

    /// Appending even one byte after a complete valid document is refused.
    #[test]
    fn trailing_byte_after_a_complete_document_is_refused(
        entries in prop::collection::vec(step_entry(), 0..4),
    ) {
        let document = format!(
            r#"{{"steps":[{}],"scenarios":[],"bypassed_steps":[]}}"#,
            entries.join(",")
        );
        prop_assert!(preflight(document.as_bytes(), 4096).is_ok());
        let mut with_trailer = document.into_bytes();
        with_trailer.extend_from_slice(b" 1");
        match preflight(&with_trailer, 4096) {
            Err(DumpError::Malformed { .. }) => {}
            other => prop_assert!(false, "trailing data must be refused: {other:?}"),
        }
    }
}
