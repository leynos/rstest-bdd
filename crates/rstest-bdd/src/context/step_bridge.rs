//! Step-recording bridge for generated scenario bodies.
//!
//! The generated step loop drives execution, fixture insertion, and returning
//! values. This bridge takes each step's `Result` through the runner's one
//! decision (`absorb` then `step_outcome`), records the outcome in plan order,
//! and uses the runner's assembler to produce the single finished
//! [`ScenarioOutcome`]. The plan is authoritative for identity, tags, scope,
//! and every invocation's source; once a terminal event is recorded, later
//! steps are recorded as bypassed and never run.
//!
//! The skip policy is resolved once when the run starts and handed in by the
//! generated guard, so assembling the outcome never re-reads the process-wide
//! configuration.

use crate::runner::{
    ScenarioOutcome,
    ScenarioPlan,
    SkipPolicy,
    StepOutcome,
    Terminal,
    ValueFate,
    absorb,
    assemble,
    step_outcome,
};

/// One generated scenario's accumulated step results, in plan order.
pub struct MacroStepBridge {
    /// The plan the run executes; authoritative for identity and sources.
    plan: ScenarioPlan,
    /// One record per executed invocation, in plan order so far.
    details: Vec<StepOutcome>,
    /// The terminal event once a step skipped or failed.
    terminal: Option<Terminal>,
    /// The `fail_on_skipped` resolved when the run started.
    fail_on_skipped: bool,
}

impl MacroStepBridge {
    /// Start a run over `plan` with the run-start `fail_on_skipped` value.
    #[must_use]
    pub fn new(plan: ScenarioPlan, fail_on_skipped: bool) -> Self {
        Self {
            plan,
            details: Vec::new(),
            terminal: None,
            fail_on_skipped,
        }
    }

    /// Record the outcome of executing `index`.
    ///
    /// `insert` receives any returned value and reports its fate, the same
    /// seam the runner drivers use, so insertion happens once and before the
    /// error is examined. Once a terminal event has been recorded, later
    /// invocations are recorded as bypassed and never executed. An `index`
    /// the plan does not contain is ignored without running `insert`, so the
    /// outcome can only ever carry one detail per planned invocation in plan
    /// order, and the later conversion reports the missing detail rather than
    /// this bridge inventing one.
    ///
    /// # Panics
    ///
    /// Panics if `insert` panics; the bridge itself never panics.
    pub fn record_step(
        &mut self,
        index: usize,
        result: Result<Option<Box<dyn std::any::Any>>, crate::ExecutionError>,
        insert: impl FnOnce(Box<dyn std::any::Any>) -> ValueFate,
    ) {
        let Some(invocation) = self.plan.steps().get(index) else {
            return;
        };
        if self.terminal.is_some() {
            self.details.push(StepOutcome::bypassed(index, invocation));
            return;
        }
        let absorbed = absorb(result, insert);
        let (record, stop) = if absorbed
            .error
            .as_ref()
            .is_some_and(crate::ExecutionError::is_skip)
        {
            // A skip signal is recorded by `mark_skipped` once the generated
            // loop has collected its message; recording the step as passed
            // here would contradict the skip terminal that follows.
            return;
        } else {
            step_outcome(index, invocation, absorbed.fate, absorbed.error)
        };
        self.details.push(record);
        self.terminal = stop;
    }

    /// Record every remaining invocation as bypassed once the run has ended.
    ///
    /// The generated loop stops after a terminal event; recording the rest
    /// here is what makes the outcome's step list one record per planned
    /// invocation, in plan order, exactly as the runner drivers do.
    pub fn finish_bypassed(&mut self) {
        let Some(_) = self.terminal else {
            return;
        };
        let next = self.details.len();
        for index in next..self.plan.steps().len() {
            if let Some(invocation) = self.plan.steps().get(index) {
                self.details.push(StepOutcome::bypassed(index, invocation));
            }
        }
    }

    /// Record a step skip the generated loop observed on a skip signal.
    ///
    /// The generated executor returns a skip as an `ExecutionError`, but the
    /// loop reports the skip separately with its index and message, so the
    /// bridge records the skipped step's own outcome and the runner's skip
    /// terminal built from the plan's invocation source. A run that already
    /// recorded a terminal event, or a skip attributed to an `index` the plan
    /// does not contain, is left unchanged.
    ///
    /// # Panics
    ///
    /// Panics only if cloning the supplied message panics; an out-of-range
    /// `index` is ignored rather than aborting the generated loop.
    pub fn mark_skipped(&mut self, index: usize, message: Option<String>) {
        if self.terminal.is_some() {
            return;
        }
        let Some(invocation) = self.plan.steps().get(index) else {
            return;
        };
        if self.details.len() == index {
            self.details
                .push(StepOutcome::skipped(index, invocation, message.clone()));
        }
        self.terminal = Some(Terminal::Skip {
            index,
            message,
            source: invocation.source().cloned(),
        });
    }

    /// Whether a step failed and recorded a terminal failure event.
    ///
    /// A skip signal is reported separately by the generated loop, so this is
    /// true exactly for the failure path the deferred failure handler turns
    /// into a panic.
    #[must_use]
    pub fn has_step_failure(&self) -> bool { matches!(self.terminal, Some(Terminal::Fail { .. })) }

    /// Whether a terminal event has already ended the run.
    #[must_use]
    pub fn is_terminal(&self) -> bool { self.terminal.is_some() }

    /// Build the final outcome for the plan.
    ///
    /// `ScenarioOutcome` is already `#[must_use]`, so no attribute repeats it
    /// here.
    pub fn into_outcome(mut self) -> ScenarioOutcome {
        self.finish_bypassed();
        assemble(
            self.details,
            self.terminal,
            SkipPolicy::for_plan(&self.plan, self.fail_on_skipped),
            crate::runner::scenario_identity(&self.plan),
        )
    }
}

/// One generated step's compile-time metadata for [`macro_plan`].
///
/// The generated code passes its step table as a slice of these tuples: the
/// step keyword, the step text, an optional docstring, an optional data table,
/// and the step's optional source line.
pub type MacroStepMetadata<'a> = (
    crate::StepKeyword,
    &'a str,
    Option<&'a str>,
    Option<&'a [&'a [&'a str]]>,
    Option<u32>,
);

/// Everything a generated test knows at compile time about its plan.
///
/// One named-field struct rather than a positional list: the document
/// identity, the selected case's tags, the skip permission and the declared
/// steps are all compile-time constants the macro writes into the generated
/// code, and adjacent strings or booleans are easy to transpose. The output
/// is the owned [`ScenarioPlan`] the conversion's identity checks validate
/// against.
#[derive(Debug, Clone, Copy)]
pub struct MacroPlanSpec<'a> {
    /// The scenario's name, as the feature declared it.
    pub scenario_name: &'static str,
    /// The frontend's document path.
    pub feature_path: &'static str,
    /// The scenario's declared line, or `0` when the frontend has none.
    pub scenario_line: u32,
    /// The closed step-library scope.
    pub scope: crate::StepScope,
    /// The selected case's tags.
    pub tags: &'a crate::reporting::ScenarioTags,
    /// Whether the plan itself permits a skip without failing the suite.
    pub allow_skipped: bool,
    /// The scenario's declared steps, in order.
    pub steps: &'a [MacroStepMetadata<'a>],
}

/// Build the scenario plan a generated test records against.
///
/// The generated code hands over its compile-time [`MacroPlanSpec`]; this
/// helper converts the borrowed declarations into an owned [`ScenarioPlan`]
/// so the generated code stays a thin adapter and the conversion's identity
/// checks have one plan to validate against.
#[must_use]
pub fn macro_plan(spec: MacroPlanSpec<'_>) -> ScenarioPlan {
    let MacroPlanSpec {
        scenario_name,
        feature_path,
        scenario_line,
        scope,
        tags,
        allow_skipped,
        steps,
    } = spec;
    let mut builder =
        crate::runner::ScenarioPlanBuilder::new(scenario_name.to_owned(), feature_path.to_owned())
            .allow_skipped(allow_skipped)
            .scope(scope);
    if scenario_line > 0 {
        builder = builder.at_line(scenario_line);
    }
    for tag in tags.iter() {
        builder = builder.tag(tag.clone());
    }
    for step in steps {
        builder = builder.step(step_invocation(feature_path, step));
    }
    builder.build()
}

/// Turn one generated step row into a runner invocation, with its source line
/// attached when the macro recorded one.
fn step_invocation(
    feature_path: &str,
    &(keyword, text, docstring, table, source_line): &MacroStepMetadata<'_>,
) -> crate::runner::StepInvocation {
    let mut invocation = crate::runner::StepInvocation::new(keyword, text.to_owned());
    if let Some(docstring) = docstring {
        invocation = invocation.with_docstring(docstring.to_owned());
    }
    if let Some(rows) = table {
        invocation = invocation.with_table(cells_to_cows(rows));
    }
    if let Some(line) = source_line {
        invocation = invocation.at(crate::runner::SourceLocation::new(
            feature_path.to_owned(),
            line,
            None,
        ));
    }
    invocation
}

/// Convert a table's borrowed cells into the owned rows the invocation stores.
fn cells_to_cows(rows: &[&[&str]]) -> Vec<Vec<std::borrow::Cow<'static, str>>> {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| std::borrow::Cow::Owned((*cell).to_owned()))
                .collect::<Vec<std::borrow::Cow<'static, str>>>()
        })
        .collect()
}
