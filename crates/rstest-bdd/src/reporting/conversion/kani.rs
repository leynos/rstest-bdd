//! Kani harnesses for the reporting conversion and count table.
//!
//! # Claim and bounds
//!
//! Three properties are checked here over finite, symbolic input domains:
//!
//! - `junit_counts_are_total`: every record status shape — pass, permitted skip, forced skip, and
//!   failure — maps to the documented `(tests, skipped, failures)` triple and contributes exactly
//!   one test.
//! - `an_empty_pass_is_not_converted`: a zero-step passing outcome is refused as
//!   [`ConversionError::EmptyPlan`] and never becomes a pass, because the record's status mapping
//!   can otherwise represent a false success.
//! - `conversion_decision_is_total`: the production decision kernel that [`record_from`] delegates
//!   to (`reporting::conversion::decision`) returns exactly the independently written decision
//!   table for every status shape, failure site, failure kind, and symbolic policy combination: the
//!   exact `Decision` (including the `allow_skipped` and `forced_failure` output flags and the
//!   preserved failure kind) for a valid shape, and the exact typed error variant and detail for an
//!   inconsistent shape.
//!
//! # What is not proved here, and why
//!
//! The harness that calls `record_from` itself on a symbolic-policy plan was
//! attempted and measured intractable: CBMC models `Vec` and `String` as heap
//! objects with symbolic lengths, and dropping a `ScenarioPlan` or collecting
//! `plan.tags()` unwinds `drop_glue`/`to_vec` past 300 iterations, holding
//! gigabytes of resident memory before reaching the property. `record_from`
//! was therefore split into a heap-free decision kernel and a thin extractor;
//! the harness below drives the kernel directly, so the status and policy
//! decision is proved over every symbolic combination while the extraction of
//! the kernel's `Copy` inputs stays covered by the `proptest` oracle and the
//! unit tests. The empty-plan harness leaks its single `ScenarioRecord`
//! result: the record owns a `Vec<String>` of tags, and because CBMC cannot
//! resolve the result variant across the call to `record_from`, dropping the
//! result unwinds the `Ok` variant's drop glue over a symbolic length. The
//! harness only reads the error variant, so leaking it bounds that drop glue
//! without weakening the guard's claim. The measured boundary is recorded in
//! the developers' guide's harness inventory.
//!
//! # Bounds
//!
//! Symbolic booleans for the status shape and policy flags, a symbolic step
//! count of `0..=3` for the failure-index comparison, and a symbolic failure
//! kind over all six [`FailureKind`] variants; one concrete empty plan for the
//! false-success guard, whose result is leaked rather than dropped. No heap
//! collection is built or dropped by the symbolic harnesses.

mod expected;

use self::expected::{expected_decision, refusal_matches};
use crate::{
    reporting::{
        ScenarioStatus,
        conversion::{
            ConversionError,
            decision::{Decision, FailureShape, OutcomeShape, SkipShape, decide},
            record_from,
        },
        junit,
    },
    runner::{
        FailureKind,
        ScenarioIdentity,
        ScenarioOutcome,
        ScenarioOutcomeParts,
        ScenarioPlanBuilder,
        ScenarioStatus as RunnerStatus,
    },
};

/// The documented `(tests, skipped, failures)` triple for a record status.
fn expected_counts(status: &ScenarioStatus) -> (usize, usize, usize) {
    match status {
        ScenarioStatus::Passed => (1, 0, 0),
        ScenarioStatus::Skipped(details) if details.forced_failure() => (1, 1, 1),
        ScenarioStatus::Skipped(_) => (1, 1, 0),
        ScenarioStatus::Failed(_) => (1, 0, 1),
    }
}

/// The `JUnit` count table is total over every record status shape.
///
/// Symbolic inputs: the status shape (passed, skipped, failed) and, for a
/// skip, the `allow_skipped` and `forced_failure` flags.
#[kani::proof]
fn junit_counts_are_total() {
    let forced: bool = kani::any();
    let allow_skipped: bool = kani::any();
    let status = if kani::any::<bool>() {
        ScenarioStatus::Passed
    } else if kani::any::<bool>() {
        ScenarioStatus::Skipped(crate::reporting::SkippedScenario::new(
            None,
            allow_skipped,
            forced,
        ))
    } else {
        ScenarioStatus::Failed(crate::reporting::FailedScenario::new(
            FailureKind::Assertion,
        ))
    };
    let metadata =
        crate::reporting::ScenarioMetadata::new("spec/cases.toml", "kani", 41, Vec::new());
    let record = crate::reporting::ScenarioRecord::from_metadata(metadata, status);
    let counts = junit::counts(&record);
    kani::assert(
        counts == expected_counts(record.status()),
        "the count table must be total over every record status",
    );
    kani::assert(
        counts.0 == 1 && counts.1 <= 1 && counts.2 <= 1,
        "exactly one test per record",
    );
    let is_failed = matches!(record.status(), ScenarioStatus::Failed(_));
    let is_forced_skip = matches!(
        record.status(),
        ScenarioStatus::Skipped(details) if details.forced_failure()
    );
    kani::assert(
        (counts.2 == 1) == (is_failed || is_forced_skip),
        "a JUnit failure is contributed by a failed record or a forced-failure skip",
    );
    kani::assert(
        matches!(record.status(), ScenarioStatus::Skipped(_)) == (counts.1 == 1),
        "a skipped record and only a skipped record contributes a JUnit skip",
    );
}

/// A zero-step passing outcome is refused as an empty plan, never a pass.
///
/// The plan has no invocations, so it carries no `Vec<StepInvocation>` drop
/// that CBMC would unwind; the outcome is built directly rather than through
/// `assemble` for the same reason.
#[kani::proof]
fn an_empty_pass_is_not_converted() {
    let plan = ScenarioPlanBuilder::new("kani", "spec/cases.toml").build();
    let outcome = ScenarioOutcome::new(ScenarioOutcomeParts {
        status: RunnerStatus::Passed,
        steps: Vec::new(),
        skip: None,
        failure: None,
        scenario: ScenarioIdentity::of(&plan),
    });
    let result = record_from(&plan, &outcome);
    kani::assert(
        matches!(&result, Err(ConversionError::EmptyPlan)),
        "a zero-step passing outcome must be refused as EmptyPlan",
    );
    // `ScenarioRecord` owns a `Vec<String>` of tags. CBMC cannot decide the
    // result's variant when `record_from` is not inlined, so dropping the
    // result would unwind the `Ok` variant's drop glue over a symbolic length
    // and never reach the assertions above. The value is not inspected past
    // its error variant, so leaking this one result is the bounded abstraction.
    std::mem::forget(result);
}

/// One symbolic input to the decision kernel.
pub(super) struct KernelInput {
    /// Whether the plan itself permits skipping.
    pub(super) plan_allows: bool,
    /// The outcome's effective skip permission.
    pub(super) effective_allows: bool,
    /// Whether policy forces the skip to fail.
    pub(super) forced: bool,
    /// The failure classification for a step failure, when present.
    pub(super) kind: Option<FailureKind>,
    /// The failure site, with its index and plan step count where applicable.
    pub(super) site: KernelSite,
}

/// The shape a kernel input's outcome takes.
pub(super) enum KernelSite {
    /// A pass with a symbolic step count and payload flag.
    Passed {
        step_count: usize,
        extra_payload: bool,
    },
    /// A skip with an optional skip record.
    Skipped { has_skip: bool },
    /// A failure with no failure record.
    UnrecordedFailure,
    /// A step failure at `index` in a plan of `step_count` steps.
    StepFailure { index: usize, step_count: usize },
    /// A forced step skip with an optional skip record.
    ForcedSkip { has_skip: bool },
    /// A forced precondition skip with an optional skip record.
    ForcedPreconditionSkip { has_skip: bool },
    /// An empty-plan failure.
    EmptyPlan,
}

/// Bounds the kernel's symbolic step count and failure index to `0..=3`.
fn bounded_index() -> usize { kani::any::<u8>() as usize % 4 }

/// A symbolic failure classification over every runner kind.
fn symbolic_failure_kind() -> FailureKind {
    match kani::any::<u8>() % 6 {
        0 => FailureKind::Undefined,
        1 => FailureKind::MissingFixture,
        2 => FailureKind::Assertion,
        3 => FailureKind::Panic,
        4 => FailureKind::Other,
        _ => FailureKind::EmptyPlan,
    }
}

/// Symbolic kernel input over every status shape, failure site and policy flag.
fn symbolic_kernel_input() -> KernelInput {
    let plan_allows = kani::any::<bool>();
    let effective_allows = kani::any::<bool>();
    let forced = kani::any::<bool>();
    let kind = if kani::any::<bool>() {
        Some(symbolic_failure_kind())
    } else {
        None
    };
    let site = match kani::any::<u8>() % 7 {
        0 => KernelSite::Passed {
            step_count: bounded_index(),
            extra_payload: kani::any::<bool>(),
        },
        1 => KernelSite::Skipped {
            has_skip: kani::any::<bool>(),
        },
        2 => KernelSite::UnrecordedFailure,
        3 => KernelSite::StepFailure {
            index: bounded_index(),
            step_count: bounded_index(),
        },
        4 => KernelSite::ForcedSkip {
            has_skip: kani::any::<bool>(),
        },
        5 => KernelSite::ForcedPreconditionSkip {
            has_skip: kani::any::<bool>(),
        },
        _ => KernelSite::EmptyPlan,
    };
    KernelInput {
        plan_allows,
        effective_allows,
        forced,
        kind,
        site,
    }
}

/// The `Copy` outcome shape one kernel input describes.
impl KernelInput {
    /// Reduce this input to the shape the kernel reads.
    fn outcome_shape(&self) -> OutcomeShape {
        let skip = SkipShape::new(self.effective_allows, self.forced);
        let optional_skip = |has_skip: bool| if has_skip { Some(skip) } else { None };
        match self.site {
            KernelSite::Passed {
                step_count,
                extra_payload,
            } => OutcomeShape::Passed {
                step_count,
                has_extra_payload: extra_payload,
            },
            KernelSite::Skipped { has_skip } => OutcomeShape::Skipped {
                plan_allows_skipped: self.plan_allows,
                skip: optional_skip(has_skip),
            },
            KernelSite::UnrecordedFailure => OutcomeShape::Failed {
                plan_allows_skipped: self.plan_allows,
                failure: None,
            },
            KernelSite::StepFailure { index, step_count } => OutcomeShape::Failed {
                plan_allows_skipped: self.plan_allows,
                failure: Some(FailureShape::Step {
                    index,
                    kind: self.kind,
                    step_count,
                }),
            },
            KernelSite::ForcedSkip { has_skip } => OutcomeShape::Failed {
                plan_allows_skipped: self.plan_allows,
                failure: Some(FailureShape::ForcedSkip {
                    skip: optional_skip(has_skip),
                }),
            },
            KernelSite::ForcedPreconditionSkip { has_skip } => OutcomeShape::Failed {
                plan_allows_skipped: self.plan_allows,
                failure: Some(FailureShape::ForcedPreconditionSkip {
                    skip: optional_skip(has_skip),
                }),
            },
            KernelSite::EmptyPlan => OutcomeShape::Failed {
                plan_allows_skipped: self.plan_allows,
                failure: Some(FailureShape::EmptyPlan),
            },
        }
    }
}

/// The decision kernel matches the documented decision table exactly.
///
/// The kernel is the whole decision `record_from` makes; the outcome shape,
/// failure site, policy flags, plan permission, failure kind, and step count
/// are symbolic (step counts of `0..=3`, which covers every index comparison
/// the kernel makes). The harness asserts exact equality with the independent
/// table above, including the output `allow_skipped` and `forced_failure`
/// flags, the preserved failure kind, and every typed refusal's detail.
#[kani::proof]
fn conversion_decision_is_total() {
    let input = symbolic_kernel_input();
    verify_decision_matches_table(&input);
}

/// Assert `decide` matches the documented table for one input.
///
/// The decisions are compared by an explicit pattern match rather than
/// `Result`/`Decision` equality: CBMC lowers `FailureKind`'s derived `PartialEq`
/// through a loop CBMC unrolls without a bound, while matching the variants
/// decides the same relation directly.
fn verify_decision_matches_table(input: &KernelInput) {
    let result = decide(input.outcome_shape());
    match expected_decision(input) {
        Ok(Decision::Passed) => kani::assert(
            matches!(result, Ok(Decision::Passed)),
            "a passing input must decide Passed",
        ),
        Ok(Decision::Skipped {
            allow_skipped,
            forced_failure,
        }) => kani::assert(
            matches!(
                result,
                Ok(Decision::Skipped {
                    allow_skipped: actual_allow_skipped,
                    forced_failure: actual_forced_failure,
                }) if actual_allow_skipped == allow_skipped
                    && actual_forced_failure == forced_failure
            ),
            "a skipped input must decide the documented skip flags",
        ),
        Ok(Decision::Failed { kind }) => kani::assert(
            matches!(result, Ok(Decision::Failed { kind: actual }) if actual == kind),
            "a failed input must preserve the documented failure kind",
        ),
        Err(expected_refusal) => kani::assert(
            refusal_matches(&result, expected_refusal),
            "an inconsistent input must be refused with the documented error",
        ),
    }
}
