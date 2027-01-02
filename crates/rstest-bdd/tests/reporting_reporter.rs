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
    runner::FailureKind,
};
use serde_json::{Map, Value};

/// Source identity a test passes to [`Entry::record`].
struct Entry<'a> {
    /// Feature path recorded as the scenario's document.
    feature: &'a str,
    /// Scenario name.
    name: &'a str,
    /// Optional scenario line; `None` records an unknown line.
    line: Option<u32>,
    /// Tags attached to the scenario.
    tags: &'a [&'a str],
}

impl<'a> Entry<'a> {
    /// Build an entry with no tags.
    fn new(feature: &'a str, name: &'a str, line: Option<u32>) -> Self {
        Self {
            feature,
            name,
            line,
            tags: &[],
        }
    }

    /// Attach tags to the entry.
    fn with_tags(mut self, tags: &'a [&'a str]) -> Self {
        self.tags = tags;
        self
    }

    /// Build one record from this entry and a status.
    fn record(&self, status: ScenarioStatus) -> ScenarioRecord {
        let mut metadata = ScenarioMetadata::new(
            self.feature,
            self.name,
            self.line.unwrap_or(1),
            self.tags
                .iter()
                .map(|tag| (*tag).to_owned())
                .collect::<Vec<String>>(),
        );
        if self.line.is_none() {
            metadata = metadata.without_line();
        }
        ScenarioRecord::from_metadata(metadata, status)
    }
}

/// Parse a JSON report and return its single scenario object.
fn single_scenario(json: &str) -> Value {
    let Ok(parsed) = serde_json::from_str::<Value>(json) else {
        panic!("JSON report must parse: {json}");
    };
    let Some(scenarios) = parsed.get("scenarios").and_then(Value::as_array) else {
        panic!("scenarios array must exist: {json}");
    };
    let [scenario] = scenarios.as_slice() else {
        panic!("expected exactly one scenario; got {scenarios:?}");
    };
    scenario.clone()
}

/// Read a string-valued field of a JSON object.
fn string_field(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Read a numeric field of a JSON object.
fn number_field(object: &Map<String, Value>, key: &str) -> Option<u64> {
    object.get(key).and_then(Value::as_u64)
}

/// Assert a string field of a JSON object.
fn assert_string(object: &Map<String, Value>, key: &str, expected: &str) {
    assert_eq!(
        string_field(object, key).as_deref(),
        Some(expected),
        "field {key} must equal {expected:?} in {object:?}",
    );
}

/// Assert a numeric field of a JSON object.
fn assert_number(object: &Map<String, Value>, key: &str, expected: u64) {
    assert_eq!(
        number_field(object, key),
        Some(expected),
        "field {key} must equal {expected} in {object:?}",
    );
}

/// Borrow a JSON value as an object.
fn as_object(value: &Value) -> &Map<String, Value> {
    let Some(object) = value.as_object() else {
        panic!("expected a JSON object; got {value}");
    };
    object
}

/// Return the object-valued `key` member of a JSON object.
fn object_member<'a>(object: &'a Map<String, Value>, key: &str) -> &'a Map<String, Value> {
    let Some(member) = object.get(key).and_then(Value::as_object) else {
        panic!("the {key} object must exist in {object:?}");
    };
    member
}

/// A failed record serializes its kind and terminal coordinates, and omits
/// absent optional fields rather than writing nulls.
#[test]
fn json_reports_failure_kind_and_terminal_coordinates() {
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(FailureKind::Assertion)
            .with_scenario("notes/cases.toml", Some(4))
            .with_terminal("notes/cases.toml", 9, Some(3)),
    );
    let entry = Entry::new("notes/cases.toml", "failed scenario", Some(4));
    let Ok(json) = json::to_string(&[entry.record(failed)]) else {
        panic!("JSON serialization must succeed");
    };
    let scenario = single_scenario(&json);
    let object = as_object(&scenario);
    assert_string(object, "status", "failed");
    let failure = object_member(object, "failure");
    assert_string(failure, "kind", "assertion");
    assert_string(failure, "terminal_path", "notes/cases.toml");
    assert_number(failure, "terminal_line", 9);
    assert_number(failure, "terminal_column", 3);
    assert!(
        scenario.get("skip").is_none(),
        "a failed record must not carry skip details: {scenario}",
    );
}

/// A failed record with no terminal omits its optional failure fields, and
/// the empty-plan kind has its own wire label.
#[test]
fn json_omits_absent_failure_coordinates() {
    for (kind, label) in [
        (FailureKind::Other, "other"),
        (FailureKind::EmptyPlan, "empty_plan"),
    ] {
        let failed = ScenarioStatus::Failed(FailedScenario::new(kind));
        let entry = Entry::new("notes/cases.toml", "empty plan", None);
        let Ok(json) = json::to_string(&[entry.record(failed)]) else {
            panic!("JSON serialization must succeed");
        };
        let scenario = single_scenario(&json);
        assert_eq!(
            scenario.get("line"),
            Some(&Value::Null),
            "an unknown line must serialize as null: {scenario}",
        );
        let failure = object_member(as_object(&scenario), "failure");
        assert_string(failure, "kind", label);
        for key in ["terminal_path", "terminal_line", "terminal_column"] {
            assert!(
                failure.get(key).is_none(),
                "optional field {key} must be omitted when absent: {failure:?}",
            );
        }
    }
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
    let entry = Entry::new("spec/cases.toml", "pending", Some(10)).with_tags(&["@allow_skipped"]);
    let Ok(json) = json::to_string(&[entry.record(skipped)]) else {
        panic!("JSON serialization must succeed");
    };
    let scenario = single_scenario(&json);
    let skip = object_member(as_object(&scenario), "skip");
    assert_string(skip, "message", "maintenance");
    assert_eq!(
        skip.get("allow_skipped").and_then(Value::as_bool),
        Some(true),
        "the plan's own skip permission must be recorded: {skip:?}",
    );
    assert_eq!(
        skip.get("forced_failure").and_then(Value::as_bool),
        Some(false),
        "a permitted skip must not be forced: {skip:?}",
    );
    assert_string(skip, "terminal_path", "spec/cases.toml");
    assert_number(skip, "terminal_line", 12);
    assert_number(skip, "terminal_column", 7);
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
            ScenarioStatus::Failed(FailedScenario::new(FailureKind::Assertion)),
            (1, 0, 1),
        ),
    ];
    for (status, expected) in cases {
        let entry = Entry::new("f.feature", "s", Some(1));
        let record = entry.record(status);
        assert_eq!(
            junit::counts(&record),
            expected,
            "unexpected JUnit counts for the status",
        );
    }
}

/// Render one record to a `JUnit` document.
fn render_junit(entry: &Entry<'_>, status: ScenarioStatus) -> String {
    let mut output = String::new();
    if let Err(error) = junit::write(&mut output, &[entry.record(status)]) {
        panic!("JUnit rendering must succeed: {error}");
    }
    output
}

/// Assert the rendered output contains a fragment.
fn assert_contains(output: &str, fragment: &str, what: &str) {
    assert!(
        output.contains(fragment),
        "{what} must appear in the document; expected {fragment:?}; got: {output}",
    );
}

/// A failed record renders a `<failure type="kind">` element with escaped text.
#[test]
fn junit_renders_failed_testcase_with_escaped_location() {
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(FailureKind::Panic)
            .with_scenario("features/a&b.feature", Some(2))
            .with_terminal("features/a&b.feature", 8, Some(2)),
    );
    let entry = Entry::new("features/a&b.feature", "name <x>", Some(2));
    let output = render_junit(&entry, failed);
    assert_contains(
        &output,
        "<failure type=\"panic\">features/a&amp;b.feature:8:2</failure>",
        "the failure element's escaped location",
    );
    assert_contains(
        &output,
        "tests=\"1\" failures=\"1\" skipped=\"0\"",
        "the suite summary for a failure",
    );
    assert_contains(
        &output,
        "<testcase name=\"name &lt;x&gt;\" classname=\"features/a&amp;b.feature\">",
        "the escaped testcase attributes",
    );
}

/// An empty-plan failure renders its distinct `empty_plan` failure type with
/// no location text.
#[test]
fn junit_renders_empty_plan_kind() {
    let failed = ScenarioStatus::Failed(
        FailedScenario::new(FailureKind::EmptyPlan).with_scenario("notes/cases.toml", Some(4)),
    );
    let entry = Entry::new("notes/cases.toml", "empty plan", Some(4));
    let output = render_junit(&entry, failed);
    assert_contains(
        &output,
        "<failure type=\"empty_plan\"></failure>",
        "the empty-plan failure element",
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
    let entry = Entry::new("f.feature", "s", Some(1));
    let output = render_junit(&entry, skipped);
    assert_contains(
        &output,
        "<skipped message=\"blocked &lt;now&gt;\" />",
        "the escaped skip message",
    );
    assert_contains(
        &output,
        "<failure type=\"fail_on_skipped\">",
        "the forced skip's failure element",
    );
    assert_contains(
        &output,
        "tests=\"1\" failures=\"1\" skipped=\"1\"",
        "the suite summary for a forced skip",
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
        FailedScenario::new(FailureKind::Assertion)
            .with_scenario("notes/cases.toml", Some(5))
            .with_terminal("notes/cases.toml", 9, Some(4)),
    );
    let entry = Entry::new("notes/cases.toml", "dump failed", None);
    record_scenario(entry.record(failed));
    let Ok(dump) = dump_registry() else {
        panic!("registry dump must serialize");
    };
    let _ = reporting::drain();
    let Ok(parsed) = serde_json::from_str::<Value>(&dump) else {
        panic!("registry dump must parse");
    };
    let Some(scenarios) = parsed.get("scenarios").and_then(Value::as_array) else {
        panic!("scenarios array must exist");
    };
    let Some(dumped) = scenarios
        .iter()
        .find(|entry| entry.get("scenario_name") == Some(&Value::String("dump failed".into())))
    else {
        panic!("the failed scenario must be dumped");
    };
    let Some(object) = dumped.as_object() else {
        panic!("a dumped scenario must be a JSON object: {dumped}");
    };
    assert_string(object, "status", "failed");
    assert_eq!(
        object.get("line"),
        Some(&Value::Null),
        "an unknown scenario line must dump as null: {object:?}",
    );
    assert_string(object, "failure_kind", "assertion");
    assert_string(object, "terminal_path", "notes/cases.toml");
    assert_number(object, "terminal_line", 9);
    assert_number(object, "terminal_column", 4);
}
