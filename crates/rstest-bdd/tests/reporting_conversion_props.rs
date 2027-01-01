//! Property tests for the runner-to-report conversion and its consumers.
//!
//! The suite treats the conversion
//! `reporting::conversion::record_from` and the three report writers as one
//! pipeline: generated plans run through the production runner, the outcome is
//! converted by the production conversion, and the resulting record is checked
//! against an independent decision-table oracle ([`oracle`]) and rendered
//! through the production JSON and `JUnit` writers. The rendered output is
//! parsed back before it is compared, so the assertions are about the
//! document a consumer reads rather than about formatted text.
//!
//! # Why the oracle is separate
//!
//! The oracle re-derives status, failure classification, terminal
//! coordinates, skip permission and `JUnit` counts from the plan spec and the
//! two policy booleans directly. It shares no helper with
//! `reporting::conversion`, `reporting::junit` or `reporting::json`, so a
//! production rule that moves without the specification fails the property
//! instead of being mirrored by a common helper.
//!
//! # What the public API can and cannot express
//!
//! Outcomes are produced by the production runner and the precondition
//! bridge, so every generated outcome is one a real run can produce. Pairs the
//! runner cannot produce (a passed outcome carrying a skip payload, a failed
//! outcome with no failure record, a forced skip built by hand) are built
//! through crate-private constructors in the conversion's unit tests instead;
//! this suite covers the same contract at the public boundary by pairing a
//! real outcome with a *different* plan, which the public signature permits.
//! An empty plan is generated too and must convert, as a failure, never as a
//! pass.
//!
//! # Why the case budget is pinned
//!
//! `proptest`'s default of 256 cases would make this binary slow under
//! nextest's 60-second case timeout: every case builds a plan, drives a real
//! registry lookup, converts it and renders two reports. The budget is pinned
//! to [`CASES`] so the suite stays comfortably inside the timeout while still
//! sampling widely.

#![cfg(feature = "diagnostics")]

#[path = "reporting_conversion_props/junit_parse/mod.rs"]
mod junit_parse;
#[path = "reporting_conversion_props/oracle/mod.rs"]
mod oracle;
#[path = "reporting_conversion_props/pairs.rs"]
mod pairs;
#[path = "reporting_conversion_props/panic_quiet.rs"]
mod panic_quiet;
#[path = "reporting_conversion_props/spec.rs"]
mod spec;
#[path = "reporting_conversion_props/steps.rs"]
mod steps;
#[path = "reporting_conversion_props/strategies.rs"]
mod strategies;

use std::cell::RefCell;

use proptest::{
    prelude::*,
    test_runner::{TestCaseError, TestRunner},
};
use rstest_bdd::{
    StepContext,
    reporting::{
        ScenarioRecord,
        conversion::{ConversionError, record_from},
        json,
        junit,
    },
    runner::{ScenarioOutcome, ScenarioPlan, ScenarioScope, precondition_skip, run_scenario},
};

use crate::{
    junit_parse::parse_junit,
    oracle::Oracle,
    pairs::PairError,
    panic_quiet::silenced,
    spec::{PlanSpec, PolicySpec},
};

/// Cases per property, chosen to stay inside nextest's 60-second slow timeout
/// on a contended host while sampling every generated dimension.
const CASES: u32 = 64;

/// Run `body` over `strategy` with the pinned case budget.
///
/// `TestRunner::run` requires `Fn`; the accumulator behind `RefCell` lets the
/// suite-assembly properties fold several cases into one document and assert
/// once, after all cases, as `runner_sequence_props` does.
fn check<S, F>(strategy: S, mut body: F)
where
    S: proptest::strategy::Strategy,
    F: FnMut(S::Value) -> Result<(), TestCaseError>,
{
    let mut runner = TestRunner::new(proptest::test_runner::Config {
        cases: CASES,
        ..proptest::test_runner::Config::default()
    });
    let body = RefCell::new(&mut body);
    let result = runner.run(&strategy, |value| body.borrow_mut()(value));
    assert!(result.is_ok(), "the property failed: {result:?}");
}

/// Execute `plan` under the policy the spec and booleans describe.
fn run(spec: &PlanSpec, plan: &ScenarioPlan, policy: PolicySpec) -> ScenarioOutcome {
    let mut ctx = StepContext::default();
    let scope = ScenarioScope::new(&mut ctx).with_skip_policy(policy.fail_on_skipped);
    // A panicking step is caught by the runner and returned as a failed
    // outcome; the hook is silenced only around the run so that the caught
    // panic does not print as if the test itself had failed.
    silenced(|| match &spec.precondition {
        spec::Precondition::None => run_scenario(plan, scope),
        spec::Precondition::Rejected(message) => precondition_skip(plan, scope, message.clone()),
    })
}

/// Convert the plan and run one generated case end to end against the oracle.
fn check_case(spec: &PlanSpec, policy: PolicySpec) {
    let plan = spec.build();
    let outcome = run(spec, &plan, policy);
    let record = match record_from(&plan, &outcome) {
        Ok(record) => record,
        Err(error) => {
            panic!("the oracle says this plan converts, but production refused it: {error:?}")
        }
    };
    let oracle = Oracle::of(spec, policy);
    oracle.assert_fold(spec, &outcome);
    oracle.assert_record(&record);
    oracle.assert_json(&record);
    oracle.assert_junit(&record);
}

#[test]
fn generated_plans_match_the_decision_table() {
    check(
        (
            strategies::any_plan_spec(),
            proptest::prelude::any::<bool>(),
        ),
        |(spec, fail_on_skipped)| {
            check_case(&spec, PolicySpec { fail_on_skipped });
            Ok(())
        },
    );
}

#[test]
fn empty_plans_never_convert_to_passes() {
    check(
        (
            proptest::prelude::any::<bool>(),
            proptest::prelude::any::<bool>(),
            strategies::any_precondition(),
        ),
        |(allow_skipped, fail_on_skipped, precondition)| {
            let spec = PlanSpec::empty(allow_skipped, precondition);
            let policy = PolicySpec { fail_on_skipped };
            check_case(&spec, policy);
            let plan = spec.build();
            let outcome = run(&spec, &plan, policy);
            let record = match record_from(&plan, &outcome) {
                Ok(record) => record,
                Err(error) => panic!("an empty plan still has a record: {error:?}"),
            };
            proptest::prop_assert_ne!(
                record.status().label(),
                "passed",
                "an empty plan must never appear as a pass; got {:?}",
                record.status(),
            );
            Ok(())
        },
    );
}

#[test]
fn missing_optional_coordinates_stay_absent() {
    check(
        (
            strategies::any_plan_spec(),
            strategies::any_step_shape(),
            proptest::prelude::any::<bool>(),
            proptest::prelude::any::<bool>(),
        ),
        |(mut spec, shape, scenario_has_line, fail_on_skipped)| {
            spec.apply_shape(shape, scenario_has_line);
            check_case(&spec, PolicySpec { fail_on_skipped });
            Ok(())
        },
    );
}

#[test]
fn precondition_skips_match_the_policy_table() {
    check(
        (
            strategies::any_plan_spec(),
            proptest::prelude::any::<bool>(),
            proptest::prelude::any::<bool>(),
            strategies::any_skip_message(),
        ),
        |(mut spec, allow_skipped, fail_on_skipped, message)| {
            spec.allow_skipped = allow_skipped;
            spec.precondition = spec::Precondition::Rejected(message);
            check_case(&spec, PolicySpec { fail_on_skipped });
            Ok(())
        },
    );
}

#[test]
fn inconsistent_pairs_are_refused_with_a_typed_error() {
    check(
        (
            strategies::any_inconsistent_kind(),
            proptest::prelude::any::<bool>(),
        ),
        |(kind, fail_on_skipped)| {
            let (plan_a, plan_b, policy, expected) = pairs::pair_for(kind, fail_on_skipped);
            let outcome_plan = plan_a.build();
            let outcome = run(&plan_a, &outcome_plan, policy);
            let result = record_from(&plan_b.build(), &outcome);
            let matched = matches!(
                (expected, &result),
                (
                    PairError::Identity,
                    Err(ConversionError::IdentityMismatch { .. })
                ) | (PairError::Step, Err(ConversionError::StepMismatch { .. }))
                    | (
                        PairError::Policy,
                        Err(ConversionError::PolicyMismatch { .. })
                    )
            );
            proptest::prop_assert!(
                matched,
                "pair {kind:?} must be refused with {expected:?}, got {result:?}",
            );
            Ok(())
        },
    );
}

/// Strategy for a plan spec paired with a different scenario name and tags.
///
/// The name must differ from the plan's own, so the property can tell a record
/// that took the paired plan's label from one that kept the original. The
/// filter is on the strategy rather than an assertion inside the body because
/// the name strategy includes the original name.
fn relabel_pair() -> impl proptest::strategy::Strategy<Value = (PlanSpec, (String, Vec<String>))> {
    (
        strategies::any_plan_spec(),
        prop::collection::vec(strategies::any_tag(), 0..=3)
            .prop_flat_map(|tags| (strategies::any_segment(), proptest::strategy::Just(tags))),
    )
        .prop_filter(
            "the relabelled name must differ from the original",
            |(spec, (new_name, _))| spec.name != *new_name,
        )
}

#[test]
fn relabelled_plans_supply_the_records_labels() {
    check(
        (relabel_pair(), proptest::prelude::any::<bool>()),
        |((mut spec, (new_name, new_tags)), fail_on_skipped)| {
            spec.precondition = spec::Precondition::None;
            let outcome_plan = spec.build();
            let outcome = run(&spec, &outcome_plan, PolicySpec { fail_on_skipped });
            let old_name = spec.name.clone();
            spec.name.clone_from(&new_name);
            spec.tags.clone_from(&new_tags);
            let paired = spec.build();
            let record = record_from(&paired, &outcome).unwrap_or_else(|error| {
                panic!("a relabelled plan with the same identity converts: {error:?}")
            });
            proptest::prop_assert_eq!(record.scenario_name(), new_name.as_str());
            proptest::prop_assert_eq!(record.tags(), new_tags.as_slice());
            proptest::prop_assert_ne!(record.scenario_name(), old_name.as_str());
            Ok(())
        },
    );
}

#[test]
fn junit_suite_totals_sum_per_record_counts() {
    check(
        (
            prop::collection::vec(strategies::suite_entry(), 0..=5),
            proptest::prelude::any::<bool>(),
        ),
        |(entries, fail_on_skipped)| {
            let policy = PolicySpec { fail_on_skipped };
            let mut records: Vec<ScenarioRecord> = Vec::new();
            let mut expected_totals = (0usize, 0usize, 0usize);
            for spec in &entries {
                let plan = spec.build();
                let outcome = run(spec, &plan, policy);
                let Ok(record) = record_from(&plan, &outcome) else {
                    panic!("a generated plan must convert");
                };
                let oracle = Oracle::of(spec, policy);
                oracle.assert_junit(&record);
                let (tests, skipped, failures) = oracle.counts();
                expected_totals.0 += tests;
                expected_totals.1 += failures;
                expected_totals.2 += skipped;
                records.push(record);
            }
            let mut output = String::new();
            if let Err(error) = junit::write(&mut output, &records) {
                panic!("JUnit write failed: {error}");
            }
            let suite = parse_junit(&output);
            proptest::prop_assert_eq!(
                (suite.tests, suite.failures, suite.skipped),
                expected_totals,
                "suite totals must equal the sum of per-record contributions",
            );
            proptest::prop_assert_eq!(suite.cases.len(), records.len());
            Ok(())
        },
    );
}

#[test]
fn json_report_matches_the_oracle_for_a_suite() {
    check(
        (
            prop::collection::vec(strategies::suite_entry(), 0..=5),
            proptest::prelude::any::<bool>(),
        ),
        |(entries, fail_on_skipped)| {
            let policy = PolicySpec { fail_on_skipped };
            let mut records: Vec<ScenarioRecord> = Vec::new();
            let mut oracles = Vec::new();
            for spec in &entries {
                let plan = spec.build();
                let outcome = run(spec, &plan, policy);
                let Ok(record) = record_from(&plan, &outcome) else {
                    panic!("a generated plan must convert");
                };
                records.push(record);
                oracles.push(Oracle::of(spec, policy));
            }
            let text = match json::to_string(&records) {
                Ok(text) => text,
                Err(error) => panic!("JSON write failed: {error}"),
            };
            let parsed: serde_json::Value = match serde_json::from_str(&text) {
                Ok(parsed) => parsed,
                Err(error) => panic!("JSON report must parse: {error}: {text}"),
            };
            let Some(scenarios) = parsed
                .get("scenarios")
                .and_then(serde_json::Value::as_array)
            else {
                panic!("scenarios array must exist: {text}");
            };
            proptest::prop_assert_eq!(scenarios.len(), records.len());
            for (scenario, oracle) in scenarios.iter().zip(&oracles) {
                oracle.assert_json_value(scenario);
            }
            Ok(())
        },
    );
}
