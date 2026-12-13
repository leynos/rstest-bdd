//! Unit tests for the reporting module.

use serial_test::serial;

use super::*;

#[test]
#[serial]
fn drain_clears_records() {
    let _ = drain();
    let metadata = ScenarioMetadata::new("feature", "scenario", 1, Vec::new());
    record(ScenarioRecord::from_metadata(
        metadata,
        ScenarioStatus::Passed,
    ));
    assert_eq!(snapshot().len(), 1);
    let drained = drain();
    assert_eq!(drained.len(), 1);
    assert_eq!(snapshot(), []);
}

#[test]
#[serial]
fn skipped_records_store_metadata() {
    let _ = drain();
    let details = SkippedScenario::new(Some("pending".into()), true, false);
    let metadata = ScenarioMetadata::new("feature", "scenario", 2, vec!["@allow_skipped".into()]);
    record(ScenarioRecord::from_metadata(
        metadata,
        ScenarioStatus::Skipped(details.clone()),
    ));
    let records = drain();
    assert_eq!(records.len(), 1);
    let Some(record) = records.first() else {
        panic!("collector should retain the recorded skip");
    };
    match record.status() {
        ScenarioStatus::Skipped(stored) => {
            assert_eq!(stored.message(), Some("pending"));
            assert!(stored.allow_skipped());
            assert!(!stored.forced_failure());
        }
        ScenarioStatus::Passed => panic!("expected skipped record"),
    }
}

#[test]
fn skipped_records_keep_the_terminal_step_line() {
    let details =
        SkippedScenario::new(Some("pending".into()), true, false).with_terminal_line(Some(7));
    assert_eq!(
        details.terminal_line(),
        Some(7),
        "a skip must retain the line of the step that requested it",
    );
    assert_eq!(
        SkippedScenario::new(None, true, false).terminal_line(),
        None,
        "a frontend without a step line must leave it unset",
    );
}
