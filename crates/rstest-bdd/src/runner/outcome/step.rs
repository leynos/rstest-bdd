//! Per-step outcome types.
//!
//! The recorded result of one invocation. Status and payload are stored as one
//! private sum, so a `Passed` outcome carrying an error is unrepresentable
//! rather than merely untested.

use crate::{
    ExecutionError,
    StepKeyword,
    panic_support::{drop_guarded, report_drop_panic},
    runner::{StepInvocation, source::SourceLocation},
};

/// The status of one step invocation.
///
/// Fieldless and `#[non_exhaustive]`, so the representation behind
/// [`StepOutcome`] can move freely.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::StepStatus;
///
/// assert_ne!(StepStatus::Passed, StepStatus::Bypassed);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StepStatus {
    /// The step ran and succeeded.
    Passed,
    /// The step requested that the scenario be skipped.
    Skipped,
    /// The step ran and failed.
    Failed,
    /// The step never ran, because an earlier step was terminal.
    Bypassed,
}

/// What became of a step's returned value.
///
/// A projection of [`InsertOutcome`](crate::InsertOutcome) that drops the
/// displaced previous override, which cannot be compared and which the outcome
/// has no use for. This is the only signal that a returned value reached no
/// later step: the runtime warns for
/// [`AmbiguousIgnored`](Self::AmbiguousIgnored) but is silent for
/// [`NoMatch`](Self::NoMatch).
///
/// The displacement is dropped under a guard rather than by a `_` binding, so a
/// panicking destructor is logged instead of unwinding out of the conversion's
/// caller. That caller is the runner's per-step record, which runs inside
/// `run_scenario` and owes its callers a returned outcome rather than an unwind.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::ValueFate;
///
/// assert_ne!(ValueFate::Inserted, ValueFate::NoMatch);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ValueFate {
    /// The value was recorded as an override for the uniquely matching fixture.
    Inserted,
    /// No fixture matched the value's type; the value was dropped.
    NoMatch,
    /// More than one fixture matched; the value was dropped as ambiguous.
    AmbiguousIgnored,
}

impl From<crate::InsertOutcome> for ValueFate {
    fn from(outcome: crate::InsertOutcome) -> Self {
        match outcome {
            crate::InsertOutcome::Inserted(previous) => {
                // The binding is named and dropped through the guard rather
                // than matched as `_`, because `_` would drop the displaced
                // override silently on this frame. `record_step` reaches this
                // impl from inside `run_scenario`, and the runner's contract is
                // that a failure reaches the caller as a returned outcome — so
                // a destructor panic here must not become an unwind. This is
                // the same protection `insert_value` gives its own three drop
                // sites.
                report_drop_panic(drop_guarded(previous));
                Self::Inserted
            }
            crate::InsertOutcome::NoMatch => Self::NoMatch,
            crate::InsertOutcome::AmbiguousIgnored => Self::AmbiguousIgnored,
        }
    }
}

/// The status and payload of one recorded invocation.
///
/// One private sum rather than public fields, so the payload can never
/// contradict the status.
///
/// Built only by [`StepOutcome`]'s constructors, which the two drivers call
/// through `engine::drive`: `engine::drive::record_step` builds the
/// [`Passed`](StepRecord::Passed), [`Skipped`](StepRecord::Skipped), and
/// [`Failed`](StepRecord::Failed) records, and `engine::drive::bypassed` the
/// [`Bypassed`](StepRecord::Bypassed) one. The unit tests construct records
/// directly, which is why those constructors are `pub(crate)` rather than
/// private.
#[derive(Debug, Clone, PartialEq, Eq)]
enum StepRecord {
    /// The step ran and succeeded, optionally having returned a value.
    Passed {
        /// What became of the returned value, when the step returned one.
        value: Option<ValueFate>,
    },
    /// The step requested a skip, carrying its optional reason.
    Skipped {
        /// The reason the step supplied, when it supplied one.
        message: Option<String>,
    },
    /// The step ran and failed.
    Failed {
        /// The error that ended the step.
        error: Box<ExecutionError>,
    },
    /// The step never ran.
    Bypassed,
}

/// The recorded result of one invocation, in plan order.
///
/// Every terminal [`ScenarioOutcome`](crate::runner::ScenarioOutcome) contains
/// exactly one `StepOutcome` per planned invocation, in plan order, with every
/// entry after a terminal event [`Bypassed`](StepStatus::Bypassed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    /// Zero-based position of this invocation in the plan.
    index: usize,
    /// The keyword the plan recorded.
    keyword: StepKeyword,
    /// The step text the plan recorded.
    text: String,
    /// Where the invocation was written, when the plan recorded it.
    source: Option<SourceLocation>,
    /// Where the supplied DocString was written, when the plan recorded one.
    argument_source: Option<SourceLocation>,
    /// What actually happened.
    record: StepRecord,
}

/// Build an identity-only invocation for a test that has no plan.
///
/// The production path always records against a plan-built [`StepInvocation`],
/// which is where the identity legitimately comes from. Unit tests that assert
/// on the fold's arithmetic have no plan to hand and would otherwise restate the
/// same keyword, text, and source at every call site — the shape that let the
/// four status constructors drift apart in the first place.
#[cfg(test)]
pub(crate) fn test_invocation(
    keyword: StepKeyword,
    text: &str,
    source: Option<&SourceLocation>,
) -> StepInvocation {
    let invocation = StepInvocation::new(keyword, text.to_owned());
    match source {
        Some(source) => invocation.at(source.clone()),
        None => invocation,
    }
}

impl StepOutcome {
    /// Record an invocation with the given outcome, copying its identity from
    /// the plan.
    ///
    /// The single place the plan-to-record projection happens, so the four
    /// status-specific constructors below cannot drift apart on what they copy.
    /// The identity fields are read from `invocation` rather than passed
    /// individually: four parallel `(index, keyword, text, source)` tuples that
    /// must agree would otherwise have to be kept in step by hand at every call
    /// site, and a caller that reordered two steps could pair one step's text
    /// with another's position without any type noticing.
    fn recorded(index: usize, invocation: &StepInvocation, record: StepRecord) -> Self {
        Self {
            index,
            keyword: invocation.keyword(),
            text: invocation.text().to_owned(),
            source: invocation.source().cloned(),
            argument_source: invocation
                .docstring_argument()
                .and_then(|document| document.source().cloned()),
            record,
        }
    }

    /// Record a successful invocation.
    ///
    /// The production caller is `engine::drive::record_step`; the unit tests
    /// call it directly to build records to assert on.
    pub(crate) fn passed(
        index: usize,
        invocation: &StepInvocation,
        value: Option<ValueFate>,
    ) -> Self {
        Self::recorded(index, invocation, StepRecord::Passed { value })
    }

    /// Record an invocation that requested a skip.
    ///
    /// The production caller is `engine::drive::record_step`; see
    /// [`passed`](Self::passed).
    pub(crate) fn skipped(
        index: usize,
        invocation: &StepInvocation,
        message: Option<String>,
    ) -> Self {
        Self::recorded(index, invocation, StepRecord::Skipped { message })
    }

    /// Record an invocation that failed.
    ///
    /// The production caller is `engine::drive::record_step`; see
    /// [`passed`](Self::passed).
    pub(crate) fn failed(index: usize, invocation: &StepInvocation, error: ExecutionError) -> Self {
        Self::recorded(
            index,
            invocation,
            StepRecord::Failed {
                error: Box::new(error),
            },
        )
    }

    /// Record an invocation that never ran.
    ///
    /// The production caller is `engine::drive::bypassed`; see
    /// [`passed`](Self::passed).
    pub(crate) fn bypassed(index: usize, invocation: &StepInvocation) -> Self {
        Self::recorded(index, invocation, StepRecord::Bypassed)
    }

    /// Return the zero-based position of this invocation in the plan.
    #[must_use]
    pub const fn index(&self) -> usize { self.index }

    /// Return the keyword the plan recorded for this invocation.
    #[must_use]
    pub const fn keyword(&self) -> StepKeyword { self.keyword }

    /// Borrow the step text the plan recorded, without its keyword.
    #[must_use]
    pub fn text(&self) -> &str { &self.text }

    /// Borrow where the invocation was written, when the plan recorded it.
    ///
    /// Available for every status, including
    /// [`Bypassed`](StepStatus::Bypassed).
    #[must_use]
    pub const fn source(&self) -> Option<&SourceLocation> { self.source.as_ref() }

    /// Borrow where the supplied DocString was written, when the plan supplied
    /// one.
    ///
    /// Distinct from [`source`](Self::source): a step and its DocString can sit
    /// at different lines, and both identities stay inspectable. Available for
    /// every status, including [`Bypassed`](StepStatus::Bypassed).
    #[must_use]
    pub const fn argument_source(&self) -> Option<&SourceLocation> {
        self.argument_source.as_ref()
    }

    /// Return what happened to this invocation.
    #[must_use]
    pub const fn status(&self) -> StepStatus {
        match self.record {
            StepRecord::Passed { .. } => StepStatus::Passed,
            StepRecord::Skipped { .. } => StepStatus::Skipped,
            StepRecord::Failed { .. } => StepStatus::Failed,
            StepRecord::Bypassed => StepStatus::Bypassed,
        }
    }

    /// Borrow the reason the step supplied, when it requested a skip with one.
    #[must_use]
    pub fn skip_message(&self) -> Option<&str> {
        match &self.record {
            StepRecord::Skipped { message } => message.as_deref(),
            _ => None,
        }
    }

    /// Borrow the error that ended the step, when it failed.
    #[must_use]
    pub fn error(&self) -> Option<&ExecutionError> {
        match &self.record {
            StepRecord::Failed { error } => Some(error),
            _ => None,
        }
    }

    /// Project a failure onto a small stable classification.
    ///
    /// A reporter can branch on this instead of matching
    /// [`ExecutionError`]'s variants directly, which keeps extension of the
    /// error representation from freezing reporter code.
    #[must_use]
    pub fn failure_kind(&self) -> Option<crate::runner::FailureKind> {
        self.error().map(crate::runner::FailureKind::of)
    }

    /// Return what became of this step's returned value, when it returned one.
    ///
    /// [`ValueFate::NoMatch`] means the value reached no later step. The
    /// runtime emits no warning for it, so this is the only signal.
    #[must_use]
    pub const fn value_insertion(&self) -> Option<ValueFate> {
        match self.record {
            StepRecord::Passed { value } => value,
            _ => None,
        }
    }
}
