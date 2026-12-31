//! Text-carrying plan entries for the macro differential fixtures.
//!
//! Split from `oracle.rs` so the shared module carries only the located-plan
//! entry point the sequence properties use: the macro fixtures describe their
//! plans with the feature's own step text, which that suite never needs.

use rstest_bdd::StepKeyword;

use crate::{
    oracle::{Expected, PlannedStep},
    sequence::{Arrangement, Kind, located::Shape},
};

/// One invocation's kind, keyword, text, and coordinate shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TextStep {
    /// Which declared result the invocation has.
    pub(crate) kind: Kind,
    /// The keyword it is invoked under.
    pub(crate) keyword: StepKeyword,
    /// The text the plan supplies.
    pub(crate) text: String,
    /// The shape of coordinate the plan supplies for it.
    pub(crate) shape: Shape,
}

/// Derive the expected run of a plan whose invocations carry their own text.
pub(crate) fn predict_text_steps(
    steps: &[TextStep],
    arrangement: Arrangement,
    scenario_line: Option<u32>,
    allow_skipped: bool,
    fail_on_skipped: bool,
) -> Expected {
    let planned: Vec<(PlannedStep, String)> = steps
        .iter()
        .map(|step| {
            (
                PlannedStep {
                    kind: step.kind,
                    keyword: step.keyword,
                    shape: step.shape,
                },
                step.text.clone(),
            )
        })
        .collect();
    let mut expected = crate::oracle::predict(
        &planned
            .iter()
            .map(|(planned, _)| *planned)
            .collect::<Vec<_>>(),
        arrangement,
        scenario_line,
        allow_skipped,
        fail_on_skipped,
    );
    for (record, (_, text)) in expected.steps.iter_mut().zip(&planned) {
        record.text.clone_from(text);
    }
    expected
}
