//! JSON-report assertions for the oracle.
//!
//! The production writer's output is parsed back into a JSON value before it
//! is compared, so the assertions are about the document a consumer reads:
//! the lowercase status label, the `skip` and `failure` objects, and the
//! omission of optional fields that have no value.

use rstest_bdd::reporting::{ScenarioRecord, json};
use serde_json::Value;

use super::{FailedCause, Oracle, RecordStatus};

impl Oracle {
    /// Assert the JSON document for one record matches the oracle.
    pub(crate) fn assert_json(&self, record: &ScenarioRecord) {
        let text = match json::to_string(std::slice::from_ref(record)) {
            Ok(text) => text,
            Err(error) => panic!("JSON write failed: {error}"),
        };
        let parsed: Value = match serde_json::from_str(&text) {
            Ok(parsed) => parsed,
            Err(error) => panic!("JSON report must parse: {error}: {text}"),
        };
        let Some(scenarios) = parsed.get("scenarios").and_then(Value::as_array) else {
            panic!("scenarios array must exist: {text}");
        };
        let [scenario] = scenarios.as_slice() else {
            panic!("expected one scenario; got {scenarios:?}");
        };
        self.assert_json_value(scenario);
    }

    /// Assert one parsed JSON scenario object against the oracle.
    pub(crate) fn assert_json_value(&self, scenario: &Value) {
        self.assert_json_identity(scenario);
        let expected_label = match self.status {
            RecordStatus::Passed => "passed",
            RecordStatus::Skipped { .. } => "skipped",
            RecordStatus::Failed(_) => "failed",
        };
        assert_eq!(
            scenario.get("status").and_then(Value::as_str),
            Some(expected_label),
        );
        match self.status {
            RecordStatus::Passed => assert_json_pass(scenario),
            RecordStatus::Skipped { forced } => self.assert_json_skip(scenario, forced),
            RecordStatus::Failed(cause) => self.assert_json_failure(scenario, cause),
        }
    }

    /// Assert the identity fields every JSON scenario object carries.
    fn assert_json_identity(&self, scenario: &Value) {
        assert_eq!(
            scenario.get("scenario_name").and_then(Value::as_str),
            Some(self.name.as_str()),
        );
        assert_eq!(
            scenario.get("feature_path").and_then(Value::as_str),
            Some(self.source),
        );
        let expected_line = self
            .scenario_line
            .map_or(Value::Null, |line| Value::from(u64::from(line)));
        assert_eq!(
            scenario.get("line"),
            Some(&expected_line),
            "a missing scenario line must serialize as null",
        );
        let Some(tags) = scenario.get("tags").and_then(Value::as_array) else {
            panic!("tags array missing: {scenario}");
        };
        assert_eq!(
            tags.iter().filter_map(Value::as_str).collect::<Vec<_>>(),
            self.tags.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }

    /// Assert the skip object of a skipped JSON scenario.
    fn assert_json_skip(&self, scenario: &Value, forced: bool) {
        let Some(skip) = scenario.get("skip").and_then(Value::as_object) else {
            panic!("skip object missing: {scenario}");
        };
        assert_eq!(
            skip.get("message"),
            Some(&self.skip_message.clone().map_or(Value::Null, Value::String)),
            "the skip message must be preserved",
        );
        assert_eq!(
            skip.get("allow_skipped").and_then(Value::as_bool),
            Some(self.allow_skipped),
            "the JSON skip must carry the plan's own permission",
        );
        assert_eq!(
            skip.get("forced_failure").and_then(Value::as_bool),
            Some(forced),
        );
        assert_terminal_fields(skip, self.terminal.as_ref(), "skip", scenario);
        if forced {
            assert!(
                scenario.get("failure").is_none(),
                "a skipped record carries no failure object: {scenario}",
            );
        }
    }

    /// Assert the failure object of a failed JSON scenario.
    fn assert_json_failure(&self, scenario: &Value, cause: FailedCause) {
        let Some(failure) = scenario.get("failure").and_then(Value::as_object) else {
            panic!("failure object missing: {scenario}");
        };
        let Some(kind) = self.failure_kind() else {
            panic!("missing kind for {cause:?}");
        };
        let expected_kind = Self::wire_label(kind);
        assert_eq!(
            failure.get("kind").and_then(Value::as_str),
            Some(expected_kind),
            "failure kind label must match the oracle",
        );
        assert_terminal_fields(failure, self.terminal.as_ref(), "failure", scenario);
        assert!(
            scenario.get("skip").is_none(),
            "a failure carries no skip object: {scenario}",
        );
    }
}

/// Assert that a passing JSON scenario carries neither a skip nor a failure.
fn assert_json_pass(scenario: &Value) {
    assert!(
        scenario.get("skip").is_none(),
        "a pass has no skip: {scenario}",
    );
    assert!(
        scenario.get("failure").is_none(),
        "a pass has no failure: {scenario}",
    );
}

/// Assert optional terminal fields on a JSON object, present only when known.
fn assert_terminal_fields(
    object: &serde_json::Map<String, Value>,
    terminal: Option<&(String, u32, Option<u32>)>,
    label: &str,
    scenario: &Value,
) {
    match terminal {
        None => {
            assert!(
                object.get("terminal_path").is_none(),
                "{label} terminal_path must be omitted when unknown: {scenario}",
            );
            assert!(
                object.get("terminal_line").is_none(),
                "{label} terminal_line must be omitted when unknown: {scenario}",
            );
            assert!(
                object.get("terminal_column").is_none(),
                "{label} terminal_column must be omitted when unknown: {scenario}",
            );
        }
        Some((path, line, column)) => {
            assert_eq!(
                object.get("terminal_path").and_then(Value::as_str),
                Some(path.as_str()),
                "{label} terminal_path must be the plan's: {scenario}",
            );
            assert_eq!(
                object.get("terminal_line"),
                Some(&Value::from(u64::from(*line))),
                "{label} terminal_line must be the plan's: {scenario}",
            );
            assert_eq!(
                object.get("terminal_column").and_then(Value::as_u64),
                column.map(u64::from),
                "{label} terminal_column must be present only when supplied: {scenario}",
            );
        }
    }
}
