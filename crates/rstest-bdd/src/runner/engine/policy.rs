//! Every decision a scenario run makes, and no I/O.
//!
//! The split this file exists for: the two drivers (`drive_sync` and
//! `drive_async`) differ only in how they *await* a step, so anything they
//! would otherwise both decide would exist twice and could drift. The stop
//! decision is the one that matters — INV-1 hangs on it — so it lives here,
//! once, as a total function of a step's error.
//!
//! Nothing here takes a `StepContext`, touches the step registry, or awaits.
//! That is deliberate rather than incidental: it is what makes the whole of
//! the decision logic checkable with hand-built values, and what stops a
//! future change from smuggling I/O into the layer the drivers both trust.
//!
//! The name is broader than "skip" on purpose: [`SkipPolicy`] is the one rule
//! here that the *outcome* layer must agree with, but [`classify`] and
//! [`assemble`] are the drivers' shared control flow and have no counterpart on
//! the record side.

use crate::runner::{
    ScenarioFailure,
    ScenarioIdentity,
    ScenarioOutcome,
    ScenarioOutcomeParts,
    ScenarioSkip,
    ScenarioStatus,
    SkipPolicyRecord,
    SkipRecord,
    ValueFate,
    outcome::StepOutcome,
    source::SourceLocation,
};

/// A step result with its returned value already absorbed.
///
/// The two fields are mutually exclusive by construction: `fate` is `Some`
/// only when the step returned a value, and a step that returned a value did
/// not fail. They are separate fields rather than one sum because merging them
/// would mean deciding between "ran" and "failed" here, and that
/// discrimination is [`classify`]'s job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Absorbed {
    /// What became of the step's returned value, when it returned one.
    pub(crate) fate: Option<ValueFate>,
    /// The error the step ended with, when it ended with one.
    pub(crate) error: Option<crate::ExecutionError>,
}

/// Absorb a step result: insert any returned value through `insert`, and keep
/// the insertion's fate alongside the error, if any.
///
/// The insertion is a parameter rather than a `StepContext` because this
/// module is context-free by contract (LEM-1); the closure is how the driver
/// supplies the context without the engine naming it. Making insertion
/// required is also what makes "insertion happens before classification"
/// structural: there is no path to [`classify`] that skipped it.
pub(crate) fn absorb(
    result: Result<Option<Box<dyn std::any::Any>>, crate::ExecutionError>,
    insert: impl FnOnce(Box<dyn std::any::Any>) -> ValueFate,
) -> Absorbed {
    match result {
        Ok(value) => Absorbed {
            fate: value.map(insert),
            error: None,
        },
        Err(error) => Absorbed {
            fate: None,
            error: Some(error),
        },
    }
}

/// What one step result means for the run.
///
/// Three variants, and the driver's body is a single `match` on this value —
/// which is where "no `if` on a step result" is actually enforced. `classify`
/// itself may branch freely, because it is the designated home for the policy.
///
/// The terminal variants are separate because a *permitted* skip carries no
/// failure: an outcome stores `skip` and `failure` independently, and the
/// forced-skip failure is derived at fold time rather than stored. A single
/// `Stop(ScenarioFailure)` could not represent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StepDecision {
    /// The step ran. Any returned value was inserted by [`absorb`].
    Continue,
    /// The step requested a skip; the run stops and the outcome will skip.
    Skip {
        /// The reason the step supplied, when it supplied one.
        message: Option<String>,
    },
    /// The step failed; the error is the terminal failure, carried verbatim.
    Fail(crate::ExecutionError),
}

/// The event that stopped a run, named by the invocation it happened at.
///
/// Built by the driver from the same values it recorded as a `StepOutcome`, so
/// [`assemble`] never has to scan the record for the terminal entry. Carrying
/// the plan-side identity here is what keeps `status: Skipped` and
/// `skip: Some(_)` inseparable: one match arm in [`assemble`] produces both.
///
/// A precondition rejection is its own variant rather than a `Skip` at index
/// zero: it happens before any invocation ran, so it has no index and no
/// invocation source, and every planned invocation is bypassed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Terminal {
    /// The scenario's precondition rejected it before any step ran.
    PreconditionSkip {
        /// The reason the predicate returned, when it described one.
        message: Option<String>,
    },
    /// The run stopped because a step requested a skip.
    Skip {
        /// Zero-based index of the skipping invocation.
        index: usize,
        /// The reason the step supplied, when it supplied one.
        message: Option<String>,
        /// Where the skipping invocation was written, from the plan.
        source: Option<SourceLocation>,
    },
    /// The run stopped because a step failed.
    Fail {
        /// Zero-based index of the failing invocation.
        index: usize,
        /// The error that ended the run.
        error: crate::ExecutionError,
        /// Where the failing invocation was written, from the plan.
        source: Option<SourceLocation>,
    },
}

/// Classify one step's error.
///
/// `None` is a step that ran; `Some` is a step that did not. The single
/// discrimination is [`ExecutionError::is_skip`], because a skip is control
/// flow and everything else is a failure. Failure *labels* are deliberately
/// not computed here: [`FailureKind`](crate::runner::FailureKind) is a
/// projection of the error that a reporter can apply later, and a decision
/// carrying one would duplicate it.
#[must_use]
pub(crate) fn classify(error: Option<crate::ExecutionError>) -> StepDecision {
    match error {
        None => StepDecision::Continue,
        Some(error) if error.is_skip() => StepDecision::Skip {
            message: error.skip_message().map(str::to_owned),
        },
        Some(error) => StepDecision::Fail(error),
    }
}

/// The resolved skip policy for one run, as the record needs it.
///
/// Computed once per run, so that a run cannot observe the process-global
/// configuration changing part-way through it. The two halves are read at
/// different times and that is deliberate: `ScenarioScope::new` reads
/// `config::fail_on_skipped()` and stores it, and the driver calls
/// [`resolve`](Self::resolve) once the plan's own flag is also in hand, because
/// the plan is not available to the scope.
///
/// The fields are private and the two questions are asked as one because
/// [`ScenarioSkip::new`] must record *both*, and they are not independent:
/// `forced_failure` is exactly `!allow_skipped && fail_on_skipped`. Asking them
/// as one leaves the caller no way to hand over a pair the record's own
/// invariant would then have to reject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SkipPolicy {
    /// Whether this run permits a skip without failing the suite.
    ///
    /// The *effective* flag: the plan's own value, or the explicit per-run
    /// override, already folded with `fail_on_skipped`. The `||
    /// !fail_on_skipped` term in [`resolve`](Self::resolve) is what makes it
    /// effective, so the record's invariant holds of the recorded value and not
    /// merely of the policy that produced it.
    allow_skipped: bool,
    /// The resolved `fail_on_skipped` for this run.
    fail_on_skipped: bool,
}

impl SkipPolicy {
    /// Resolve a policy from a plan's own flag and the process-global setting.
    #[must_use]
    pub(crate) const fn resolve(plan_allows_skipping: bool, fail_on_skipped: bool) -> Self {
        // `forced_failure` is recomputed in `SkipPolicy::forced_failure` from
        // the resolved fields via the same kernel call, so no second copy of
        // the rule exists here.
        let (allow_skipped, _forced_failure) =
            super::fold_kernel::resolve_skip_policy(plan_allows_skipping, fail_on_skipped);
        Self {
            allow_skipped,
            fail_on_skipped,
        }
    }

    /// The permission and the forced-failure flag, as the record `ScenarioSkip`
    /// carries.
    ///
    /// The constructors are the only way to carry the pair together, so a
    /// caller cannot build a skip record whose two flags came from different
    /// resolves.
    #[must_use]
    pub(crate) const fn into_record(self) -> SkipPolicyRecord {
        SkipPolicyRecord {
            allow_skipped: self.allow_skipped(),
            forced_failure: self.forced_failure(),
        }
    }

    /// Resolve the policy for `plan`, applying the current `fail_on_skipped`.
    ///
    /// The process-wide setting is read from
    /// [`config::fail_on_skipped`](crate::config::fail_on_skipped), the same
    /// one the drivers resolve through
    /// [`ScenarioScope`](crate::runner::ScenarioScope), so the generated-test
    /// bridge and the runners agree on the policy record.
    #[must_use]
    pub(crate) fn for_plan(plan: &crate::runner::ScenarioPlan) -> Self {
        Self::resolve(plan.allow_skipped(), crate::config::fail_on_skipped())
    }

    /// Whether this run permits a skip without failing the suite.
    ///
    /// The *effective* flag. [`Self::resolve`]'s `|| !fail_on_skipped` term is
    /// what makes it effective, so the record's own invariant holds of the
    /// value this returns and not merely of the policy that produced it.
    #[must_use]
    pub(crate) const fn allow_skipped(self) -> bool { self.allow_skipped }

    /// The resolved `fail_on_skipped` for this run.
    ///
    /// Read for the tracing span, not for the record: the record carries the
    /// two *derived* values, and `fail_on_skipped` alone is not one of them.
    #[must_use]
    pub(crate) const fn fail_on_skipped(self) -> bool { self.fail_on_skipped }

    /// Whether a skip under this policy must fail the suite.
    ///
    /// Exactly `!allow_skipped && fail_on_skipped`, resolved once per run. The
    /// rule is the fold kernel's `resolve_skip_policy`, the definition the
    /// Verus proof in `verus/scenario_fold` verifies.
    #[must_use]
    pub(crate) const fn forced_failure(self) -> bool {
        let (_allow_skipped, forced_failure) =
            super::fold_kernel::resolve_skip_policy(self.allow_skipped, self.fail_on_skipped);
        forced_failure
    }
}

/// Assemble the outcome of one executed invocation.
///
/// The driver and the macro bridge both hand each step's result through this
/// single function, so the two cannot disagree about what a step result means:
/// a skip becomes a [`StepOutcome::skipped`] record and a [`Terminal::Skip`]
/// event, a failure a [`StepOutcome::failed`] record and a [`Terminal::Fail`]
/// event, and anything else a [`StepOutcome::passed`] record. The caller
/// inserts any returned value first and passes the resulting fate and error,
/// because this module is context-free.
///
/// The terminal event carries the invocation's own source, cloned from the
/// plan, so the outcome names where the terminal invocation was written.
#[must_use]
pub(crate) fn step_outcome(
    index: usize,
    invocation: &crate::runner::StepInvocation,
    fate: Option<ValueFate>,
    error: Option<crate::ExecutionError>,
) -> (StepOutcome, Option<Terminal>) {
    match classify(error) {
        StepDecision::Continue => (StepOutcome::passed(index, invocation, fate), None),
        StepDecision::Skip { message } => {
            let record = StepOutcome::skipped(index, invocation, message.clone());
            let terminal = Terminal::Skip {
                index,
                message,
                source: invocation.source().cloned(),
            };
            (record, Some(terminal))
        }
        StepDecision::Fail(error) => {
            let record = StepOutcome::failed(index, invocation, error.clone());
            let terminal = Terminal::Fail {
                index,
                error,
                source: invocation.source().cloned(),
            };
            (record, Some(terminal))
        }
    }
}

/// Whether the recorded step statuses have the first-terminal shape the
/// kernel's `first_terminal_index` defines for the captured terminal.
///
/// A debug-only check: the proof in `verus/scenario_fold` establishes that a
/// driver's records always satisfy this, and checking it here catches a
/// driver that breaks or skips an invocation out of order in development.
#[cfg(debug_assertions)]
fn debug_terminal_matches(details: &[StepOutcome], terminal: Option<&Terminal>) -> bool {
    use crate::runner::outcome::StepStatus;
    let statuses: Vec<StepStatus> = details.iter().map(StepOutcome::status).collect();
    let first = super::fold_kernel::first_terminal_index(&statuses);
    let expected = match terminal {
        None | Some(Terminal::PreconditionSkip { .. }) => None,
        Some(Terminal::Skip { index, .. } | Terminal::Fail { index, .. }) => Some(*index),
    };
    first == expected
}

#[cfg(not(debug_assertions))]
fn debug_terminal_matches(_details: &[StepOutcome], _terminal: Option<&Terminal>) -> bool { true }

/// Assemble the terminal outcome from the recorded details and the terminal.
///
/// An empty plan is a [`ScenarioStatus::Failed`] outcome carrying an
/// [`crate::runner::FailureSite::EmptyPlan`] failure, not a pass. A scenario
/// that executed no steps proves nothing, so treating absence of errors as
/// success would report a false green. The empty-plan rule takes precedence
/// over every terminal event: a plan with nothing to run is malformed whether
/// or not a step skip, step failure or precondition rejection was also
/// supplied, and the fold checks the step list before skip policy for the same
/// reason. Without that precedence an empty plan rejected by its precondition
/// assembled as a permitted skip while folding to an `EmptyPlan` failure, so
/// the outcome, the fold and the published record disagreed.
///
/// This rule lives here, in the one place every run assembles its outcome, so
/// a driver cannot forget it; the fold keeps its own defensive check because
/// outcomes can be built by hand.
///
/// The `#[must_use]` is deliberately absent: `ScenarioOutcome` already carries
/// it on the type, which is D13's whole point, so repeating it here would only
/// trigger `clippy::double_must_use`.
pub(crate) fn assemble(
    details: Vec<StepOutcome>,
    terminal: Option<Terminal>,
    policy: SkipPolicy,
    scenario: ScenarioIdentity,
) -> ScenarioOutcome {
    debug_assert!(
        debug_terminal_matches(&details, terminal.as_ref()),
        "the recorded statuses must have the first terminal the driver captured",
    );
    if details.is_empty() {
        let failure = ScenarioFailure::empty_plan(scenario.clone());
        return assemble_terminated(details, scenario, Termination::Fail(failure));
    }
    match terminal {
        None => ScenarioOutcome::new(ScenarioOutcomeParts {
            status: ScenarioStatus::Passed,
            steps: details,
            skip: None,
            failure: None,
            scenario,
        }),
        Some(Terminal::PreconditionSkip { message }) => {
            let skip = ScenarioSkip::precondition(message, policy.into_record());
            assemble_terminated(details, scenario, Termination::Skip(skip))
        }
        Some(Terminal::Skip {
            index,
            message,
            source,
        }) => {
            let skip =
                ScenarioSkip::new(index, SkipRecord { message, source }, policy.into_record());
            assemble_terminated(details, scenario, Termination::Skip(skip))
        }
        Some(Terminal::Fail {
            index,
            error,
            source,
        }) => {
            let failure = ScenarioFailure::step(scenario.clone(), index, error, source);
            assemble_terminated(details, scenario, Termination::Fail(failure))
        }
    }
}

/// The terminal payload a stopped run contributes to its outcome.
enum Termination {
    /// The run skipped; policy decides whether that fails the suite.
    Skip(ScenarioSkip),
    /// The run failed, for the recorded reason.
    Fail(ScenarioFailure),
}

/// Assemble the outcome of a run stopped by a skip or a failure.
fn assemble_terminated(
    details: Vec<StepOutcome>,
    scenario: ScenarioIdentity,
    termination: Termination,
) -> ScenarioOutcome {
    let (status, skip, failure) = match termination {
        Termination::Skip(skip) => (ScenarioStatus::Skipped, Some(skip), None),
        Termination::Fail(failure) => (ScenarioStatus::Failed, None, Some(failure)),
    };
    ScenarioOutcome::new(ScenarioOutcomeParts {
        status,
        steps: details,
        skip,
        failure,
        scenario,
    })
}
