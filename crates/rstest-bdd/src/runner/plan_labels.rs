//! Label snapshot binding an outcome to the exact plan it executed.
//!
//! [`ScenarioIdentity`](super::source::ScenarioIdentity) exposes the scenario's
//! source coordinates — document path and optional line — and carries a private
//! snapshot of the plan's labels and step payloads. Conversion compares that
//! snapshot with the plan it is handed, so a different plan at the same
//! document and line cannot relabel a run by changing the scenario name, tags,
//! step-library scope, or a step's docstring or data table. The snapshot is
//! built once per run and shared by reference count, so cloning an identity
//! into an outcome or a folded failure does not copy the labels.

use std::borrow::Cow;

use crate::{
    StepScope,
    runner::{ScenarioPlan, StepInvocation},
};

/// A snapshot of the scenario labels and step payloads conversion validates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlanLabels {
    /// The scenario name the plan declared.
    name: String,
    /// The scenario tags, in plan order.
    tags: Vec<String>,
    /// The closed step-library scope the run resolved in.
    scope: StepScope,
    /// One entry per planned invocation, in plan order.
    steps: Vec<StepLabels>,
}

/// The per-step payloads the recorded outcome cannot reconstruct.
///
/// [`StepOutcome`](crate::runner::StepOutcome) records the index, keyword,
/// text, and source of each invocation but not its docstring or data table, so
/// those two labels live only in this snapshot and are compared against the
/// plan during validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepLabels {
    /// The docstring the plan attached to the invocation, when any.
    docstring: Option<String>,
    /// The data table the plan attached to the invocation, when any.
    table: Option<Vec<Vec<String>>>,
}

impl PlanLabels {
    /// Snapshot the labels of `plan`.
    pub(crate) fn of(plan: &ScenarioPlan) -> Self {
        Self {
            name: plan.name().to_owned(),
            tags: plan.tags().map(str::to_owned).collect(),
            scope: plan.scope(),
            steps: plan.steps().iter().map(StepLabels::of).collect(),
        }
    }

    /// Return the first scenario label that differs from `plan`.
    ///
    /// `allow_skipped` is deliberately absent here: it is stored beside the
    /// shared snapshot in `source::BoundPlan` and compared by
    /// `ScenarioIdentity::labels_mismatch` as part of the plan identity, so a
    /// plan that differs only in skip permission is refused as an identity
    /// mismatch on `scenario allow_skipped` rather than here.
    pub(crate) fn scenario_mismatch(&self, plan: &ScenarioPlan) -> Option<&'static str> {
        if self.name != plan.name() {
            return Some("scenario name");
        }
        if !self.tags.iter().map(String::as_str).eq(plan.tags()) {
            return Some("scenario tags");
        }
        if self.scope != plan.scope() {
            return Some("scenario scope");
        }
        None
    }

    /// Borrow the per-step payload snapshots, in plan order.
    pub(crate) fn steps(&self) -> &[StepLabels] { &self.steps }
}

impl StepLabels {
    /// Snapshot the payload labels of `invocation`.
    fn of(invocation: &StepInvocation) -> Self {
        Self {
            docstring: invocation.docstring().map(str::to_owned),
            table: invocation.table().map(|rows| {
                rows.iter()
                    .map(|row| row.iter().map(ToString::to_string).collect())
                    .collect()
            }),
        }
    }

    /// Return the docstring the plan attached, when any.
    pub(crate) fn docstring(&self) -> Option<&str> { self.docstring.as_deref() }

    /// Whether this snapshot's table matches `table`, if any.
    pub(crate) fn table_matches(&self, table: Option<&[Vec<Cow<'static, str>>]>) -> bool {
        match (&self.table, table) {
            (None, None) => true,
            (Some(rows), Some(other)) => table_cells_equal(rows, other),
            _ => false,
        }
    }
}

/// Compare a snapshot table with the plan's borrowed cells.
fn table_cells_equal(rows: &[Vec<String>], other: &[Vec<Cow<'static, str>>]) -> bool {
    rows.len() == other.len()
        && rows.iter().zip(other).all(|(left, right)| {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(cell, other_cell)| cell == other_cell.as_ref())
        })
}
