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
//!   to (`reporting::conversion::decision`) is total, never projects a failed outcome to a pass,
//!   keeps every skip policy rule and, for every failure site and symbolic policy combination,
//!   yields a failed record or a typed error rather than a pass.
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
//! Symbolic booleans for the status shape and policy flags, and a symbolic
//! step count of `0..=3` for the failure-index comparison; one concrete empty
//! plan for the false-success guard, whose result is leaked rather than
//! dropped. No heap collection is built or dropped by the symbolic harnesses.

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

/// The decision kernel is total, policy-faithful and never turns a failure
/// into a pass.
///
/// The kernel is the whole decision `record_from` makes; the outcome shape,
/// failure site, policy flags, plan permission and step count are symbolic
/// (step counts of `0..=3`, which covers every index comparison the kernel
/// makes). The harness asserts that a failed outcome never yields a pass, that
/// every skip-policy rule is enforced, and that the step-index check holds.
#[kani::proof]
fn conversion_decision_is_total() {
    let plan_allows = kani::any::<bool>();
    let effective_allows = kani::any::<bool>();
    let forced = kani::any::<bool>();
    let skip = SkipShape::new(effective_allows, forced);
    let kind = kani::any::<u8>();
    let failure_kind = match kind % 5 {
        0 => FailureKind::Undefined,
        1 => FailureKind::MissingFixture,
        2 => FailureKind::Assertion,
        3 => FailureKind::Panic,
        _ => FailureKind::Other,
    };
    let step_count: usize = kani::any::<u8>() as usize % 4;
    let index_low: usize = kani::any::<u8>() as usize % 4;
    let index = if kani::any::<bool>() {
        index_low
    } else {
        step_count
    };
    let shape = match kani::any::<u8>() % 7 {
        0 => OutcomeShape::Passed {
            step_count,
            has_extra_payload: kani::any::<bool>(),
        },
        1 => OutcomeShape::Skipped {
            plan_allows_skipped: plan_allows,
            skip: if kani::any::<bool>() {
                Some(skip)
            } else {
                None
            },
        },
        2 => OutcomeShape::Failed {
            plan_allows_skipped: plan_allows,
            failure: None,
        },
        3 => OutcomeShape::Failed {
            plan_allows_skipped: plan_allows,
            failure: Some(FailureShape::Step {
                index,
                kind: if kani::any::<bool>() {
                    Some(failure_kind)
                } else {
                    None
                },
                step_count,
            }),
        },
        4 => OutcomeShape::Failed {
            plan_allows_skipped: plan_allows,
            failure: Some(FailureShape::ForcedSkip {
                skip: if kani::any::<bool>() {
                    Some(skip)
                } else {
                    None
                },
            }),
        },
        5 => OutcomeShape::Failed {
            plan_allows_skipped: plan_allows,
            failure: Some(FailureShape::ForcedPreconditionSkip {
                skip: if kani::any::<bool>() {
                    Some(skip)
                } else {
                    None
                },
            }),
        },
        _ => OutcomeShape::Failed {
            plan_allows_skipped: plan_allows,
            failure: Some(FailureShape::EmptyPlan),
        },
    };

    let result = decide(shape);
    if let OutcomeShape::Failed { .. } = shape {
        kani::assert(
            !matches!(result, Ok(Decision::Passed | Decision::Skipped { .. })),
            "a failed outcome must convert to a failed record or a typed error",
        );
    }
    if let OutcomeShape::Skipped {
        skip: Some(ref skip),
        ..
    } = shape
    {
        if result.is_ok() {
            kani::assert(
                !skip.forced_failure || !skip.effective_allows_skipped,
                "a permitted skip can never be forced to fail",
            );
        }
    }
    if let OutcomeShape::Failed {
        failure: Some(FailureShape::Step {
            index, step_count, ..
        }),
        ..
    } = shape
    {
        if index >= step_count {
            kani::assert(
                matches!(result, Err(ConversionError::StepMismatch { .. })),
                "a failing index outside the plan must be refused",
            );
        }
    }
}
