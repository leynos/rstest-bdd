//! Reporter-level assertions for failure and skip records.
//!
//! Each reporter (JSON, `JUnit`, registry dump) is driven through its public
//! writing entry point from records built by the public reporting API, so a
//! change to a record field is observed at the boundary a downstream tool
//! consumes rather than only at the struct that holds it.

#![cfg(feature = "diagnostics")]

use rstest_bdd::{
    dump_registry,
    reporting::{
        self as reporting,
        FailedScenario,
        ScenarioMetadata,
        ScenarioRecord,
        ScenarioStatus,
        SkippedScenario,
        json,
        junit,
        record as record_scenario,
    },
};
use serde_json::Value;

/// Build one record from `(feature, name, line, tags, status)`.
fn record(
    feature: &str,
    name: &str,
    line: Option<u32>,
    tags: &[&str],
    status: ScenarioStatus,
) -> ScenarioRecord {
    let mut metadata = ScenarioMetadata::new(
        feature,
        name,
        line.unwrap_or(1),
        tags.iter()
            .map(|tag| (*tag).to_owned())
            .collect::<Vec<String>>(),
    );
    if line.is_none() {
        metadata = metadata.without_line();
    }
    ScenarioRecord::from_metadata(metadata, status)
}

/// Parse a JSON report and return its scenarios array.
fn parse_scenarios(json: &str) -> Vec<Value> {
    let Ok(parsed) = serde_json::from_str::<Value>(json) else {
        panic!("JSON report must parse: {json}");
    };
    let Some(scenarios) = parsed.get("scenarios").and_then(Value::as_array) else {
        panic!("scenarios array must exist: {json}");
    };
    scenarios.clone()
}

/// A failed record serializes its kind and terminal coordinates, and omits
/// absent optional fields rather than writing nulls.
#[test]
fn json_reports_failure_kind_and_terminal_coordinates() {
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(rstest_bdd::runner::FailureKind::Assertion)
            .with_scenario("notes/cases.toml", Some(4))
            .with_terminal("notes/cases.toml", 9, Some(3)),
    );
    let record = record("notes/cases.toml", "failed scenario", Some(4), &[], failed);
    let json = json::to_string(&[record]).expect("JSON serialization must succeed");
    let scenarios = parse_scenarios(&json);
    let [scenario] = scenarios.as_slice() else {
        panic!("expected exactly one scenario; got {scenarios:?}");
    };
    assert_eq!(
        scenario.get("status").and_then(Value::as_str),
        Some("failed")
    );
    assert_eq!(scenario.get("line").and_then(Value::as_u64), Some(4));
    let failure = scenario
        .get("failure")
        .and_then(Value::as_object)
        .expect("failure object must exist");
    assert_eq!(
        failure.get("kind").and_then(Value::as_str),
        Some("assertion")
    );
    assert_eq!(
        failure.get("terminal_path").and_then(Value::as_str),
        Some("notes/cases.toml"),
    );
    assert_eq!(
        failure.get("terminal_line").and_then(Value::as_u64),
        Some(9)
    );
    assert_eq!(
        failure.get("terminal_column").and_then(Value::as_u64),
        Some(3),
    );
    assert!(
        scenario.get("skip").is_none(),
        "a failed record must not carry skip details",
    );
}

/// A failed record with no terminal omits its optional failure fields.
#[test]
fn json_omits_absent_failure_coordinates() {
    let failed =
        ScenarioStatus::Failed(FailedScenario::new(rstest_bdd::runner::FailureKind::Other));
    let record = record("notes/cases.toml", "empty plan", None, &[], failed);
    let json = json::to_string(&[record]).expect("JSON serialization must succeed");
    let scenarios = parse_scenarios(&json);
    let [scenario] = scenarios.as_slice() else {
        panic!("expected exactly one scenario; got {scenarios:?}");
    };
    assert_eq!(scenario.get("line"), Some(&Value::Null));
    let failure = scenario
        .get("failure")
        .and_then(Value::as_object)
        .expect("failure object must exist");
    assert_eq!(failure.get("kind").and_then(Value::as_str), Some("other"));
    assert!(failure.get("terminal_path").is_none());
    assert!(failure.get("terminal_line").is_none());
    assert!(failure.get("terminal_column").is_none());
}

/// A skipped record carries its terminal path, line, and column.
#[test]
fn json_reports_skip_terminal_coordinates() {
    let skipped = ScenarioStatus::Skipped(
        SkippedScenario::new(Some("maintenance".into()), true, false).with_terminal(
            "spec/cases.toml",
            12,
            Some(7),
        ),
    );
    let record = record(
        "spec/cases.toml",
        "pending",
        Some(10),
        &["@allow_skipped"],
        skipped,
    );
    let json = json::to_string(&[record]).expect("JSON serialization must succeed");
    let scenarios = parse_scenarios(&json);
    let [scenario] = scenarios.as_slice() else {
        panic!("expected exactly one scenario; got {scenarios:?}");
    };
    let skip = scenario
        .get("skip")
        .and_then(Value::as_object)
        .expect("skip object must exist");
    assert_eq!(
        skip.get("message").and_then(Value::as_str),
        Some("maintenance")
    );
    assert_eq!(
        skip.get("allow_skipped").and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        skip.get("forced_failure").and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        skip.get("terminal_path").and_then(Value::as_str),
        Some("spec/cases.toml"),
    );
    assert_eq!(skip.get("terminal_line").and_then(Value::as_u64), Some(12));
    assert_eq!(skip.get("terminal_column").and_then(Value::as_u64), Some(7));
}

/// `JUnit` counts follow the documented table for every status shape.
#[test]
fn junit_counts_follow_the_documented_table() {
    let cases: Vec<(ScenarioStatus, (usize, usize, usize))> = vec![
        (ScenarioStatus::Passed, (1, 0, 0)),
        (
            ScenarioStatus::Skipped(SkippedScenario::new(None, true, false)),
            (1, 1, 0),
        ),
        (
            ScenarioStatus::Skipped(SkippedScenario::new(None, false, true)),
            (1, 1, 1),
        ),
        (
            ScenarioStatus::Failed(FailedScenario::new(
                rstest_bdd::runner::FailureKind::Assertion,
            )),
            (1, 0, 1),
        ),
    ];
    for (status, expected) in cases {
        let record = record("f.feature", "s", Some(1), &[], status);
        assert_eq!(
            junit::counts(&record),
            expected,
            "unexpected JUnit counts for the status",
        );
    }
}

/// A failed record renders a `<failure type="kind">` element with escaped text.
#[test]
fn junit_renders_failed_testcase_with_escaped_location() {
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(rstest_bdd::runner::FailureKind::Panic)
            .with_scenario("features/a&b.feature", Some(2))
            .with_terminal("features/a&b.feature", 8, Some(2)),
    );
    let record = record("features/a&b.feature", "name <x>", Some(2), &[], failed);
    let mut output = String::new();
    junit::write(&mut output, &[record]).expect("JUnit rendering must succeed");
    assert!(
        output.contains("<failure type=\"panic\">features/a&amp;b.feature:8:2</failure>"),
        "failure element must carry the escaped location; got: {output}",
    );
    assert!(
        output.contains("tests=\"1\" failures=\"1\" skipped=\"0\""),
        "suite summary must count the failure; got: {output}",
    );
    assert!(
        output
            .contains("<testcase name=\"name &lt;x&gt;\" classname=\"features/a&amp;b.feature\">"),
        "testcase attributes must be escaped; got: {output}",
    );
}

/// A forced-failure skip renders both `<skipped>` and its `<failure>` and
/// contributes to all three `JUnit` totals.
#[test]
fn junit_renders_forced_failure_skip_with_both_counts() {
    let skipped = ScenarioStatus::Skipped(SkippedScenario::new(
        Some("blocked <now>".into()),
        false,
        true,
    ));
    let record = record("f.feature", "s", Some(1), &[], skipped);
    let mut output = String::new();
    junit::write(&mut output, &[record]).expect("JUnit rendering must succeed");
    assert!(
        output.contains("<skipped message=\"blocked &lt;now&gt;\" />"),
        "skip message must be escaped; got: {output}",
    );
    assert!(
        output.contains("<failure type=\"fail_on_skipped\">"),
        "forced skip must render its failure element; got: {output}",
    );
    assert!(
        output.contains("tests=\"1\" failures=\"1\" skipped=\"1\""),
        "forced skip must contribute to all three totals; got: {output}",
    );
}

/// The registry dump exposes failure kind, terminal coordinates, and nullable
/// scenario line for scenario records.
#[cfg(feature = "diagnostics")]
#[test]
#[serial_test::serial]
fn registry_dump_reports_failure_fields_and_nullable_line() {
    let _ = reporting::drain();
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(rstest_bdd::runner::FailureKind::Assertion)
            .with_scenario("notes/cases.toml", Some(5))
            .with_terminal("notes/cases.toml", 9, Some(4)),
    );
    record_scenario(record("notes/cases.toml", "dump failed", None, &[], failed));
    let dump = dump_registry().expect("registry dump must serialize");
    let _ = reporting::drain();
    let parsed: Value = serde_json::from_str(&dump).expect("registry dump must parse");
    let scenarios = parsed
        .get("scenarios")
        .and_then(Value::as_array)
        .expect("scenarios array must exist");
    let dumped = scenarios
        .iter()
        .find(|entry| entry.get("scenario_name") == Some(&Value::String("dump failed".into())))
        .expect("the failed scenario must be dumped");
    assert_eq!(dumped.get("status").and_then(Value::as_str), Some("failed"));
    assert_eq!(dumped.get("line"), Some(&Value::Null));
    assert_eq!(
        dumped.get("failure_kind").and_then(Value::as_str),
        Some("assertion"),
    );
    assert_eq!(
        dumped.get("terminal_path").and_then(Value::as_str),
        Some("notes/cases.toml"),
    );
    assert_eq!(dumped.get("terminal_line").and_then(Value::as_u64), Some(9));
    assert_eq!(
        dumped.get("terminal_column").and_then(Value::as_u64),
        Some(4),
    );
}
