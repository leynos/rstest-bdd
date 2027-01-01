//! Admission and aggregate-ordering tests for registry collection.
//!
//! The property test drives the shipped [`Collector::admit`] path over
//! generated sequences of valid dumps, some carrying unknown fields, and
//! compares acceptance, aggregate totals, ordering, and refusal atomicity with
//! an independent full-decode oracle built on `serde_json::Value`.

use std::path::Path;

use proptest::{prelude::*, strategy::BoxedStrategy};
use serde_json::{Value, json};

use super::{super::limits::RegistryLimits, Collector};

/// One generated registry dump with the identifiers its entries carry.
#[derive(Debug)]
struct GeneratedDump {
    /// The JSON document handed to [`Collector::admit`].
    json: String,
    /// Step patterns in document order.
    steps: Vec<String>,
    /// Scenario names in document order.
    scenarios: Vec<String>,
    /// Bypassed-step patterns in document order.
    bypassed: Vec<String>,
}

/// Identifiers currently held by a registry, per collection.
#[derive(Debug, PartialEq, Eq, Default)]
struct Identifiers {
    steps: Vec<String>,
    scenarios: Vec<String>,
    bypassed: Vec<String>,
}

/// Read the identifiers from a registry, in vector order.
fn snapshot(registry: &super::super::RegistryDump) -> Identifiers {
    Identifiers {
        steps: registry
            .steps
            .iter()
            .map(|step| step.pattern.clone())
            .collect(),
        scenarios: registry.scenarios.iter().map(|s| s.name.clone()).collect(),
        bypassed: registry
            .bypassed_steps
            .iter()
            .map(|s| format!("{}::{}", s.scenario_name, s.pattern))
            .collect(),
    }
}

/// Select an optional unknown field inserted into a generated entry.
fn unknown_field() -> impl Strategy<Value = Option<Value>> {
    prop_oneof![
        Just(None),
        Just(Some(json!({"future": true, "nested": [1, 2]}))),
    ]
}

/// A generated entry value paired with the identifier the test checks.
type EntryStrategy = BoxedStrategy<(Value, String)>;

/// Generate one entry from its identifier, optionally tagged with an unknown
/// field that the typed decoder must ignore.
fn entry_strategy(fields: impl Fn(&str) -> Value + Send + Sync + 'static) -> EntryStrategy {
    ("[a-z]{1,5}", unknown_field())
        .prop_map(move |(identifier, unknown)| {
            let mut entry = fields(&identifier);
            if let Some(extra) = unknown
                && let Value::Object(map) = &mut entry
            {
                map.insert("unknown".to_owned(), extra);
            }
            (entry, identifier)
        })
        .boxed()
}

/// Generate one step entry, optionally carrying an unknown field.
fn step_strategy() -> EntryStrategy {
    entry_strategy(|pattern| {
        json!({
            "keyword": "Given",
            "pattern": pattern,
            "file": "f.feature",
            "line": 1,
            "used": false,
        })
    })
}

/// Generate one scenario entry, optionally carrying an unknown field.
fn scenario_strategy() -> EntryStrategy {
    entry_strategy(|name| {
        json!({
            "feature_path": "f.feature",
            "scenario_name": name,
            "status": "passed",
            "message": null,
            "allow_skipped": false,
            "forced_failure": false,
        })
    })
}

/// Generate one bypassed-step entry.
fn bypass_strategy() -> impl Strategy<Value = (Value, String)> {
    ("[a-z]{1,5}", "[a-z]{1,5}").prop_map(|(scenario, pattern)| {
        let entry = json!({
            "keyword": "Given",
            "pattern": pattern,
            "file": "f.feature",
            "line": 1,
            "feature_path": "f.feature",
            "scenario_name": scenario,
        });
        (entry, format!("{scenario}::{pattern}"))
    })
}

/// Assemble a generated dump from its three entry lists.
fn dump_strategy() -> impl Strategy<Value = GeneratedDump> {
    (
        prop::collection::vec(step_strategy(), 0..3),
        prop::collection::vec(scenario_strategy(), 0..3),
        prop::collection::vec(bypass_strategy(), 0..2),
        any::<bool>(),
    )
        .prop_map(|(steps, scenarios, bypassed, future_top)| {
            let (step_values, step_names): (Vec<_>, Vec<_>) = steps.into_iter().unzip();
            let (scenario_values, scenario_names): (Vec<_>, Vec<_>) = scenarios.into_iter().unzip();
            let (bypass_values, bypass_names): (Vec<_>, Vec<_>) = bypassed.into_iter().unzip();
            let mut document = json!({
                "steps": step_values,
                "scenarios": scenario_values,
                "bypassed_steps": bypass_values,
            });
            if future_top && let Value::Object(map) = &mut document {
                map.insert("future".to_owned(), json!({"extra": [1, 2, 3]}));
            }
            GeneratedDump {
                json: document.to_string(),
                steps: step_names,
                scenarios: scenario_names,
                bypassed: bypass_names,
            }
        })
}

/// Independently decode a dump document and read its identifiers.
fn oracle_decode(bytes: &[u8]) -> Identifiers {
    let value: Value = serde_json::from_slice(bytes).expect("generated dump is valid JSON");
    let read = |key: &str, field: &str| -> Vec<String> {
        value
            .get(key)
            .and_then(Value::as_array)
            .expect("known arrays are present")
            .iter()
            .map(|entry| {
                entry
                    .get(field)
                    .and_then(Value::as_str)
                    .expect("identifier is a string")
                    .to_owned()
            })
            .collect()
    };
    Identifiers {
        steps: read("steps", "pattern"),
        scenarios: read("scenarios", "scenario_name"),
        bypassed: value
            .get("bypassed_steps")
            .and_then(Value::as_array)
            .expect("known arrays are present")
            .iter()
            .map(|entry| {
                format!(
                    "{}::{}",
                    entry
                        .get("scenario_name")
                        .and_then(Value::as_str)
                        .expect("scenario name"),
                    entry
                        .get("pattern")
                        .and_then(Value::as_str)
                        .expect("pattern"),
                )
            })
            .collect(),
    }
}

/// Limits whose byte and entry budgets stay small enough to hit boundaries.
fn limit_strategy() -> impl Strategy<Value = (usize, usize)> {
    (
        prop_oneof![Just(0usize), 0usize..=220usize, Just(4096usize)],
        prop_oneof![Just(0usize), 0usize..=3usize, Just(16usize)],
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Acceptance, aggregate totals, order, and refusal atomicity agree with
    /// an independent full-decode oracle over generated multi-dump sequences.
    #[test]
    fn aggregate_admission_matches_the_full_decode_oracle(
        (bytes_limit, entries_limit) in limit_strategy(),
        dumps in prop::collection::vec(dump_strategy(), 0..6),
    ) {
        let limits = RegistryLimits {
            stream_bytes: usize::MAX,
            record_bytes: 4096,
            registry_bytes: bytes_limit,
            registry_entries: entries_limit,
        };
        let mut collector = Collector::new(limits);
        let mut expected = Identifiers::default();
        let mut total_bytes = 0usize;
        let mut total_steps = 0usize;
        let mut total_scenarios = 0usize;
        let mut total_bypassed = 0usize;

        for dump in dumps {
            let before = snapshot(&collector.registry);
            let decoded = oracle_decode(dump.json.as_bytes());
            let proposed_bytes = total_bytes + dump.json.len();
            let proposed_steps = total_steps + decoded.steps.len();
            let proposed_scenarios = total_scenarios + decoded.scenarios.len();
            let proposed_bypassed = total_bypassed + decoded.bypassed.len();
            let fits = proposed_bytes <= limits.registry_bytes
                && proposed_steps <= limits.registry_entries
                && proposed_scenarios <= limits.registry_entries
                && proposed_bypassed <= limits.registry_entries;

            let result = collector.admit(Path::new("fake-binary"), dump.json.as_bytes());
            if result.is_ok() {
                prop_assert!(fits, "accepted a dump the oracle refuses");
                expected.steps.extend(dump.steps);
                expected.scenarios.extend(dump.scenarios);
                expected.bypassed.extend(dump.bypassed);
                total_bytes = proposed_bytes;
                total_steps = proposed_steps;
                total_scenarios = proposed_scenarios;
                total_bypassed = proposed_bypassed;
                prop_assert_eq!(
                    snapshot(&collector.registry),
                    Identifiers {
                        steps: expected.steps.clone(),
                        scenarios: expected.scenarios.clone(),
                        bypassed: expected.bypassed.clone(),
                    },
                    "accepted entries must keep document order across binaries",
                );
                prop_assert_eq!(
                    collector.admission.totals(),
                    super::super::admission::DumpCost {
                        bytes: total_bytes,
                        steps: total_steps,
                        scenarios: total_scenarios,
                        bypassed_steps: total_bypassed,
                    },
                    "aggregate totals must equal the sum of admitted dumps",
                );
            } else {
                prop_assert!(!fits, "refused a dump the oracle accepts");
                prop_assert_eq!(
                    snapshot(&collector.registry),
                    before,
                    "a refused dump must leave the accepted registry unchanged",
                );
            }
        }
    }
}
