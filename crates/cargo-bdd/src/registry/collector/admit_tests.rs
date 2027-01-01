//! Boundary tests for the admission ordering inside [`Collector::admit`].
//!
//! The pre-decode admission charges the wire bytes, so an over-budget dump is
//! refused as a byte excess before the typed decoder allocates owned records.
//! A dump that would also fail its typed decode therefore still reports the
//! budget refusal, which is what pins the order of the two checks.

use std::path::Path;

use super::{super::limits::RegistryLimits, Collector};

/// A dump that passes preflight (valid JSON, known arrays) but fails the
/// typed decode because a step entry omits its required `pattern` field.
fn typed_decode_failure() -> String {
    concat!(
        r#"{"steps":[{"keyword":"Given","file":"f.feature","line":1,"used":false}],"#,
        r#""scenarios":[],"bypassed_steps":[]}"#,
    )
    .to_owned()
}

#[test]
fn an_over_budget_dump_is_refused_before_its_typed_decode() {
    let dump = typed_decode_failure();
    let limits = RegistryLimits {
        stream_bytes: usize::MAX,
        record_bytes: 1024 * 1024,
        registry_bytes: dump.len() - 1,
        registry_entries: 16,
    };
    let mut collector = Collector::new(limits);
    let error = collector
        .admit(Path::new("bin"), dump.as_bytes())
        .expect_err("an over-budget dump must be refused");
    let message = format!("{error:#}");
    assert!(
        message.contains("wire bytes budget"),
        "the wire-byte excess is decided before the typed decode: {message}",
    );
    assert!(
        !message.contains("invalid registry dump JSON"),
        "the typed decoder must not run on an over-budget dump: {message}",
    );
    assert!(
        collector.into_registry().steps.is_empty(),
        "a refused dump must leave the accepted registry unchanged",
    );
}
