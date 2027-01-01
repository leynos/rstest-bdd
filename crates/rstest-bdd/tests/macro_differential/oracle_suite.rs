//! Oracle comparison for the macro-generated test suites.
//!
//! The callable `#[scenario(..., attributes = [])]` fixtures compare the
//! record, bypass registry and action log against the reference interpreter.
//! The generated tests — `scenarios!` suites and `#[scenario]` outline rows —
//! cannot be called under `catch_unwind` because they carry their test
//! wrapper, so this harness runs inside each generated test and compares the
//! thread-local action log against the same oracle prediction for the scenario
//! metadata the harness received. Every generated case therefore agrees with
//! the oracle, not merely with its own step assertions.

use rstest_bdd::StepKeyword;
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::scenarios;

// The `DifferentialValue` fixture type `scenarios!` injects.
use crate::steps::DifferentialValue;
use crate::{
    cases::{ALLOWED_SKIP_PLAN, RULE_PLAN, VALUE_PLAN, describe},
    oracle::{Expected, RunFacts},
    oracle_text::{self, TextStep},
    props::assert_log,
    sequence::{Arrangement, Kind, located::Shape},
    steps::{self, FEATURE_PATH, POLICY_FEATURE_PATH, differential_value_fixture},
};

/// The oracle comparison harness for generated scenario tests.
#[derive(Default)]
pub(crate) struct DifferentialOracleHarness;

impl HarnessAdapter for DifferentialOracleHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        let (scenario_name, feature_path) = {
            let metadata = request.metadata();
            (
                metadata.scenario_name().to_owned(),
                metadata.feature_path().to_owned(),
            )
        };
        let value = request.run_without_context();
        let Some((expected, expected_path)) = expected_for(&scenario_name) else {
            panic!("the differential oracle has no expectation for `{scenario_name}`");
        };
        assert_eq!(
            feature_path, expected_path,
            "the harness must receive the scenario's feature path",
        );
        let actual = steps::snapshot_log();
        assert_log(&expected, &actual);
        Ok(value)
    }
}

/// The default run facts for a passing scenario with no custom skip message.
fn plain_facts() -> RunFacts {
    RunFacts {
        arrangement: Arrangement::NoProbe,
        scenario_line: None,
        allow_skipped: false,
        fail_on_skipped: false,
    }
}

/// Predict the oracle outcome for the scenario named in the harness metadata.
fn expected_for(scenario_name: &str) -> Option<(Expected, &'static str)> {
    let facts = plain_facts();
    match scenario_name {
        "Regular passing scenario with a value return" => Some((
            oracle_text::predict_text_steps(&describe(VALUE_PLAN), facts),
            FEATURE_PATH,
        )),
        "Rule background precedes its scenario steps" => Some((
            oracle_text::predict_text_steps(&describe(RULE_PLAN), facts),
            FEATURE_PATH,
        )),
        "A permitted skip stops the scenario" => Some((
            oracle_text::predict_text_steps(
                &describe(ALLOWED_SKIP_PLAN),
                RunFacts {
                    allow_skipped: true,
                    ..facts
                },
            ),
            POLICY_FEATURE_PATH,
        )),
        name => {
            let row = name.strip_prefix("Outline rows substitute ")?;
            Some((
                oracle_text::predict_text_steps(&outline_row_steps(row), facts),
                FEATURE_PATH,
            ))
        }
    }
}

/// Describe one outline row's substituted plan for the oracle.
fn outline_row_steps(row: &str) -> Vec<TextStep> {
    let row_step = format!("the differential row {row} is recorded");
    let then_step = format!("the differential log is [ruled, row:{row}]");
    vec![
        text_step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log is empty",
        ),
        text_step(
            Kind::Pass,
            StepKeyword::Given,
            "the differential log records ruled",
        ),
        text_step(Kind::Pass, StepKeyword::When, &row_step),
        text_step(Kind::Pass, StepKeyword::Then, &then_step),
    ]
}

/// Build one oracle text step.
fn text_step(kind: Kind, keyword: StepKeyword, text: &str) -> TextStep {
    TextStep {
        kind,
        keyword,
        text: text.to_owned(),
        shape: Shape::LineAndColumn,
    }
}

scenarios!(
    "tests/features/macro_differential",
    fixtures = [differential_value_fixture: DifferentialValue],
    harness = DifferentialOracleHarness,
);

scenarios!(
    "tests/features/macro_differential_policy",
    tags = "@allow_skipped",
    harness = DifferentialOracleHarness,
);
