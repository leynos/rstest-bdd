//! Publication seam that converts a runner outcome once and records it.
//!
//! The generated scenario body, the precondition bridge, and the harness
//! adapter all hand a finished [`ScenarioOutcome`] to this seam. It converts
//! the outcome with the one production conversion and pushes the record to the
//! collector. A conversion error panics without publishing, so an inconsistent
//! record never reaches a reporter.
//!
//! The record holds only source identity, tags, scope, and the canonical
//! failure or skip facts; it carries no rendered catalogue text, so nothing in
//! it needs re-resolving against the language active at publication time.

use crate::{
    reporting::conversion::record_from,
    runner::{
        ScenarioOutcome,
        ScenarioPlan,
        SkipPolicy,
        Terminal,
        StepOutcome,
        ValueFate,
        absorb,
        assemble,
        step_outcome,
    },
};

/// Convert and publish the record for a finished scenario outcome.
///
/// A conversion error panics without publishing, so an inconsistent pair never
/// reaches a reporter.
pub fn publish_outcome(plan: &ScenarioPlan, outcome: &ScenarioOutcome) {
    let record = match record_from(plan, outcome) {
        Ok(record) => record,
        Err(error) => panic!("could not record the outcome for {}: {error}", plan.name()),
    };
    crate::reporting::record(record);
}

/// Convert and publish a returned runner outcome, then apply the canonical
/// fold to it.
///
/// Returns the outcome's fold failure when the canonical fold rejects it, so
/// the generated body turns exactly that failure into its test panic. The
/// record is published once before either return, so a harness that catches
/// the panic still sees exactly one record. Returns `Ok(())` for a permitted
/// skip, which the fold accepts.
///
/// # Errors
///
/// Returns the outcome's [`ScenarioFailure`](crate::runner::ScenarioFailure)
/// when the canonical fold rejects it. Panics without publishing when the plan
/// and outcome do not convert.
pub fn publish_outcome_and_fold(
    plan: &ScenarioPlan,
    outcome: ScenarioOutcome,
) -> Result<(), crate::runner::ScenarioFailure> {
    let folded = outcome.clone().into_harness_result();
    publish_outcome(plan, &outcome);
    folded
}

/// Record a rejected `skip_unless` precondition.
///
/// Hands the rejection to the runner's narrow precondition bridge, converts
/// the outcome through the production conversion, publishes the record once,
/// and panics with the existing `fail_on_skipped` message when the fold
/// rejects the skip. Panics without publishing when the outcome does not
/// convert.
pub fn finish_precondition(plan: &ScenarioPlan, message: Option<String>) {
    let mut context = crate::StepContext::default();
    let scope = crate::runner::ScenarioScope::new(&mut context);
    let outcome = crate::runner::precondition_skip(plan, scope, message);
    publish_outcome(plan, &outcome);
    let Err(failure) = outcome.into_harness_result() else {
        return;
    };
    let skip_message = failure
        .skip()
        .and_then(crate::runner::ScenarioSkip::message)
        .unwrap_or("scenario skipped")
        .to_owned();
    let suffix = failure.step_source().map_or_else(String::new, |source| {
        format!("\n  at {}:{}", source.path(), source.line())
    });
    panic!(
        "Scenario skipped with fail_on_skipped enabled: {}\n(feature: {}, scenario: {}){}",
        skip_message,
        plan.source(),
        plan.name(),
        suffix,
    );
}

/// Convert and publish a scenario outcome, keeping its canonical fold result.
///
/// The harness invocation uses this form: a returned failure is published
/// once before the harness call fails, and a permitted failure is returned so
/// the harness can turn it into its panic.
///
/// # Errors
///
/// Returns the outcome's [`ScenarioFailure`](crate::runner::ScenarioFailure)
/// when the canonical fold rejects it. Panics without publishing when the
/// pair does not convert.
pub fn publish_harness_outcome(
    plan: &ScenarioPlan,
    outcome: ScenarioOutcome,
) -> Result<(), crate::runner::ScenarioFailure> {
    publish_outcome_and_fold(plan, outcome)
}

/// One generated scenario's accumulated step results, in plan order.
///
/// The generated step loop still drives execution, fixture insertion, and
/// returning values. This bridge takes each step's `Result` through the
/// runner's one decision (`absorb` then `step_outcome`), records the outcome
/// in plan order, and uses the runner's assembler and the production
/// conversion to publish exactly one record. The plan is authoritative for
/// identity, tags, scope, and every invocation's source; once a terminal event
/// is recorded, later steps are recorded as bypassed and never run.
pub struct MacroStepBridge {
    plan: ScenarioPlan,
    details: Vec<StepOutcome>,
    terminal: Option<Terminal>,
}

impl MacroStepBridge {
    /// Start a run over `plan`.
    #[must_use]
    pub fn new(plan: ScenarioPlan) -> Self {
        Self {
            plan,
            details: Vec::new(),
            terminal: None,
        }
    }

    /// Record the outcome of executing `index`.
    ///
    /// `insert` receives any returned value and reports its fate, the same
    /// seam the runner drivers use, so insertion happens once and before the
    /// error is examined. Once a terminal event has been recorded, later
    /// invocations are recorded as bypassed and never executed.
    pub fn record_step(
        &mut self,
        index: usize,
        result: Result<Option<Box<dyn std::any::Any>>, crate::ExecutionError>,
        insert: impl FnOnce(Box<dyn std::any::Any>) -> ValueFate,
    ) {
        let Some(invocation) = self.plan.steps().get(index) else {
            panic!("step index {index} is outside the plan");
        };
        if self.terminal.is_some() {
            self.details.push(StepOutcome::bypassed(index, invocation));
            return;
        }
        let absorbed = absorb(result, insert);
        let (record, stop) = if absorbed.error.as_ref().is_some_and(crate::ExecutionError::is_skip)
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
    /// recorded a terminal event is left unchanged.
    pub fn mark_skipped(&mut self, index: usize, message: Option<String>) {
        if self.terminal.is_some() {
            return;
        }
        let Some(invocation) = self.plan.steps().get(index) else {
            panic!("step index {index} is outside the plan");
        };
        if self.details.len() == index {
            self.details.push(StepOutcome::skipped(
                index,
                invocation,
                message.clone(),
            ));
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
    pub fn has_step_failure(&self) -> bool {
        matches!(self.terminal, Some(Terminal::Fail { .. }))
    }

    /// Whether a terminal event has already ended the run.
    #[must_use]
    pub fn is_terminal(&self) -> bool { self.terminal.is_some() }

    /// Build the final outcome for the plan.
    #[must_use]
    pub fn into_outcome(mut self) -> ScenarioOutcome {
        self.finish_bypassed();
        assemble(
            self.details,
            self.terminal,
            SkipPolicy::for_plan(&self.plan),
            crate::runner::scenario_identity(&self.plan),
        )
    }
}

/// Build the scenario plan a generated test records against.
///
/// The generated code passes compile-time identity, the selected case's tags
/// and skip permission, the closed step scope, the declared steps, and each
/// step's optional source line. This helper converts them into an owned
/// [`ScenarioPlan`] so the generated code stays a thin adapter and the
/// conversion's identity checks have one plan to validate against.
#[must_use]
#[expect(
    clippy::too_many_arguments,
    reason = "generated scenario metadata arrives as separate compile-time literals"
)]
pub fn macro_plan(
    scenario_name: &str,
    feature_path: &str,
    scenario_line: u32,
    scope: crate::StepScope,
    tags: &crate::reporting::ScenarioTags,
    allow_skipped: bool,
    steps: &[(
        crate::StepKeyword,
        &str,
        Option<&str>,
        Option<&[&[&str]]>,
    )],
    step_lines: &[Option<u32>],
) -> ScenarioPlan {
    let mut builder = crate::runner::ScenarioPlanBuilder::new(
        scenario_name.to_owned(),
        feature_path.to_owned(),
    )
    .allow_skipped(allow_skipped)
    .scope(scope);
    if scenario_line > 0 {
        builder = builder.at_line(scenario_line);
    }
    for tag in tags.iter() {
        builder = builder.tag(tag.clone());
    }
    for (index, (keyword, text, docstring, table)) in steps.iter().enumerate() {
        let mut invocation =
            crate::runner::StepInvocation::new(*keyword, (*text).to_owned());
        if let Some(docstring) = docstring {
            invocation = invocation.with_docstring((*docstring).to_owned());
        }
        if let Some(rows) = table {
            invocation = invocation.with_table(
                rows.iter()
                    .map(|row| {
                        row.iter()
                            .map(|cell| std::borrow::Cow::Owned((*cell).to_owned()))
                            .collect::<Vec<std::borrow::Cow<'static, str>>>()
                    })
                    .collect::<Vec<Vec<std::borrow::Cow<'static, str>>>>(),
            );
        }
        if let Some(line) = step_lines.get(index).copied().flatten() {
            invocation = invocation.at(crate::runner::SourceLocation::new(
                feature_path.to_owned(),
                line,
                None,
            ));
        }
        builder = builder.step(invocation);
    }
    builder.build()
}

/// Record identity carried by a generated scenario for publishing.
///
/// The generated code captures this once from compile-time literals and the
/// selected case's tags and scope, and passes it when it builds the plan a
/// publication converts against. Keeping the five fields together stops a call
/// site from pairing one scenario's name with another's path.
#[derive(Clone, Debug)]
pub struct RecordIdentity<'a> {
    /// Scenario name, possibly the rendered outline title for this row.
    pub name: &'a str,
    /// Frontend document path for the scenario.
    pub path: &'a str,
    /// One-based scenario line, or zero when the parser recorded none.
    pub line: u32,
    /// Tags for the selected case.
    pub tags: &'a [String],
}

impl RecordIdentity<'_> {
    /// Borrow whether the selected case permits skipping.
    #[must_use]
    pub fn allows_skipping(&self) -> bool { self.tags.iter().any(|tag| tag == "@allow_skipped") }
}

/// Build the runner plan a generated scenario publishes against.
///
/// The plan carries the scenario's identity and one invocation for each
/// declared step, in plan order, with each step's optional source line. The
/// publisher methods convert a runner outcome against this plan so the
/// record's name, path, line, tags, and scope cannot disagree with the
/// identity the generated code holds.
#[must_use]
pub fn scenario_plan(
    identity: &RecordIdentity<'_>,
    scope: crate::StepScope,
    steps: &[(crate::StepKeyword, &str, Option<&str>, Option<&[&[&str]]>, Option<u32>)],
) -> ScenarioPlan {
    let mut builder = crate::runner::ScenarioPlanBuilder::new(
        identity.name.to_owned(),
        identity.path.to_owned(),
    )
        .allow_skipped(identity.allows_skipping())
        .scope(scope);
    if identity.line > 0 {
        builder = builder.at_line(identity.line);
    }
    for tag in identity.tags {
        builder = builder.tag(tag.clone());
    }
    for (keyword, text, docstring, table, line) in steps {
        let mut invocation = crate::runner::StepInvocation::new(*keyword, (*text).to_owned());
        if let Some(docstring) = docstring {
            invocation = invocation.with_docstring((*docstring).to_owned());
        }
        if let Some(rows) = table {
            let converted = rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| std::borrow::Cow::Owned((*cell).to_owned()))
                        .collect::<Vec<std::borrow::Cow<'static, str>>>()
                })
                .collect::<Vec<Vec<std::borrow::Cow<'static, str>>>>();
            invocation = invocation.with_table(converted);
        }
        if let Some(line) = line.filter(|line| *line > 0) {
            invocation = invocation.at(crate::runner::SourceLocation::new(
                identity.path.to_owned(),
                line,
                None,
            ));
        }
        builder = builder.step(invocation);
    }
    builder.build()
}
