//! The terminal skip records.
//!
//! Split from the outcome root so that file stays inside the repository's
//! line budget while the skip record keeps its own documentation. The types
//! are re-exported unchanged, so every path that named them keeps working.

use crate::runner::source::SourceLocation;

/// The resolved skip policy, as a record rather than as a rule.
///
/// Both fields are the *resolved* values, so a reader asking "would this skip
/// have failed the suite?" gets the run's own answer rather than a rule it
/// would have to re-evaluate against a policy it no longer has.
///
/// The fields are crate-private because the invariant they carry is only
/// meaningful as a resolved pair: an externally built
/// `SkipPolicyRecord { allow_skipped: true, forced_failure: true }` satisfies
/// the type and violates `forced_failure == !allow_skipped && fail_on_skipped`,
/// and the accessors on [`ScenarioSkip`] are the read surface that exists
/// instead. Keeping construction inside the crate also means a field added
/// later is not a breaking change for a caller who cannot name the fields at
/// all.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::SkipPolicyRecord;
/// // Records are produced by the runner.
/// # let _ = std::marker::PhantomData::<SkipPolicyRecord>;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkipPolicyRecord {
    /// The *effective* permission to skip, which is not the plan's own flag.
    ///
    /// A run grants permission when the plan asks for it **or** when
    /// `fail_on_skipped` is off, so this holds
    /// `plan.allow_skipped() || !fail_on_skipped` rather than the plan's flag
    /// alone. Recording the effective value is what makes
    /// `forced_failure == !allow_skipped && fail_on_skipped` hold of the record
    /// itself and not merely of the policy that built it.
    pub(crate) allow_skipped: bool,
    /// `!allow_skipped && fail_on_skipped`, resolved once per run.
    pub(crate) forced_failure: bool,
}

/// Why a run stopped early, in the words the invocation gave.
///
/// The pair a skip record's *message* half is built from, which is why the two
/// travel together: a caller storing one and reading the other from elsewhere
/// could pair a message with a location that did not produce it. The policy
/// half is [`SkipPolicyRecord`].
///
/// Like the policy record, the fields are crate-private: a skip record is built
/// once by the runner and read through [`ScenarioSkip`]'s accessors, so making
/// the fields public would offer a second construction path to a value only the
/// engine can produce meaningfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkipRecord {
    /// The reason the step supplied, when it supplied one.
    pub(crate) message: Option<String>,
    /// Where the skipping step was written, when the plan recorded it.
    pub(crate) source: Option<SourceLocation>,
}

/// The terminal skip, retained so a caller can see *why* the run stopped
/// early.
///
/// A skip is not itself a failure: whether the suite treats it as one is
/// [`forced_failure`](Self::forced_failure)'s job, and
/// [`ScenarioOutcome::into_harness_result`](crate::runner::ScenarioOutcome::into_harness_result)
/// is the one place that fold happens.
///
/// Nothing later in the run can upgrade the status to
/// [`Failed`](crate::runner::ScenarioStatus::Failed). A value destructor that
/// panics during cleanup is caught and logged by the scope's cleanup guard and
/// does not reach the outcome, because `ScenarioOutcome` carries exactly one
/// failure channel. See [`ScenarioFailure`](crate::runner::ScenarioFailure) for
/// the channels that do exist.
///
/// # Examples
///
/// ```
/// use rstest_bdd::runner::ScenarioSkip;
/// // Skip records are produced by the runner.
/// # let _ = std::marker::PhantomData::<ScenarioSkip>;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenarioSkip {
    /// Zero-based index of the step that requested the skip, or `None` for a
    /// precondition skip that rejected the scenario before any step ran.
    at: Option<usize>,
    /// Why it stopped, in the invocation's own words.
    record: SkipRecord,
    /// The policy the run had resolved when it did.
    policy: SkipPolicyRecord,
}

impl ScenarioSkip {
    /// Construct a skip record.
    ///
    /// The caller is the runner's engine, which builds one whenever an
    /// invocation asks to be skipped, so this is crate-private: an external
    /// caller has no `SkipRecord` or `SkipPolicyRecord` it could pass, and the
    /// accessors below are the read surface that exists instead.
    ///
    /// `#[must_use]`: a skip built and dropped would leave the invocation that
    /// requested it recorded as skipped with no reason attached, which is the
    /// silently-green shape [`ScenarioOutcome`](crate::runner::ScenarioOutcome)
    /// already guards against.
    #[must_use]
    pub(crate) fn new(at: usize, record: SkipRecord, policy: SkipPolicyRecord) -> Self {
        Self {
            at: Some(at),
            record,
            policy,
        }
    }

    /// Construct a skip requested by the scenario's precondition, which runs
    /// before any step. It carries no step index or invocation source.
    #[must_use]
    pub(crate) fn precondition(message: Option<String>, policy: SkipPolicyRecord) -> Self {
        Self {
            at: None,
            record: SkipRecord {
                message,
                source: None,
            },
            policy,
        }
    }

    /// Return the zero-based index of the step that requested the skip.
    ///
    /// # Panics
    ///
    /// Panics when this is a precondition skip, which has no step index. Use
    /// [`skip_index`](Self::skip_index) or [`is_precondition`](Self::is_precondition)
    /// first when the origin is not known to be a step.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd::{
    ///     StepContext,
    ///     StepKeyword,
    ///     runner::{ScenarioPlanBuilder, ScenarioScope, run_scenario},
    /// };
    ///
    /// let mut ctx = StepContext::default();
    /// let plan = ScenarioPlanBuilder::new("demo", "spec/cases.toml")
    ///     .step_at(StepKeyword::Given, "a missing step", 7)
    ///     .build();
    /// let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx));
    /// // A failure outcome exposes `skip_index` as `None`.
    /// assert_eq!(
    ///     outcome
    ///         .skip()
    ///         .and_then(rstest_bdd::runner::ScenarioSkip::skip_index),
    ///     None
    /// );
    /// ```
    #[must_use]
    pub const fn at(&self) -> usize {
        if let Some(index) = self.at {
            index
        } else {
            panic!("a precondition skip has no step index")
        }
    }

    /// Return the zero-based index of the step that requested the skip, or
    /// `None` for a precondition skip that rejected the scenario before any
    /// step ran.
    #[must_use]
    pub const fn skip_index(&self) -> Option<usize> { self.at }

    /// Whether this skip was requested by the scenario's precondition rather
    /// than by a step invocation.
    #[must_use]
    pub const fn is_precondition(&self) -> bool { self.at.is_none() }

    /// Borrow the reason the step supplied, when it supplied one.
    #[must_use]
    pub fn message(&self) -> Option<&str> { self.record.message.as_deref() }

    /// Borrow where the skipping step was written, when the plan recorded it.
    #[must_use]
    pub const fn source(&self) -> Option<&SourceLocation> { self.record.source.as_ref() }

    /// Whether this run permitted skipping, having resolved the policy.
    ///
    /// This is the *effective* permission, so it is `true` either because the
    /// plan asked for it or because `fail_on_skipped` was off. It is therefore
    /// not a readback of the plan's own `allow_skipped` flag, and a caller
    /// asking whether the *plan* permits skipping must consult the plan.
    #[must_use]
    pub const fn allow_skipped(&self) -> bool { self.policy.allow_skipped }

    /// Whether skip policy converts this skip into a suite failure.
    ///
    /// Exactly `!allow_skipped && fail_on_skipped`, resolved once per run.
    #[must_use]
    pub const fn forced_failure(&self) -> bool { self.policy.forced_failure }
}
