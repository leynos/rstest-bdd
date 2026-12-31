//! Kani harnesses for the reporting conversion and count table.
//!
//! # Claim and bounds
//!
//! Two properties are checked here over finite, symbolic input domains:
//!
//! - `junit_counts_are_total`: every record status shape — pass, permitted skip, forced skip, and
//!   failure — maps to the documented `(tests, skipped, failures)` triple and contributes exactly
//!   one test.
//! - `an_empty_pass_is_not_converted`: a zero-step passing outcome is refused as
//!   [`ConversionError::EmptyPlan`] and never becomes a pass, because the record's status mapping
//!   can otherwise represent a false success.
//!
//! # What is not proved here, and why
//!
//! The full policy matrix over assembled runner outcomes was attempted and
//! measured intractable. CBMC models `Vec` and `String` as heap objects with
//! symbolic lengths; dropping a `ScenarioPlan` (whose `steps: Vec<StepInvocation>`
//! and `tags: Vec<Cow<str>>` are heap-backed) or collecting `plan.tags()` into
//! a `Vec<String>` inside `record_from` unwinds `drop_glue`/`to_vec` past
//! 300 iterations, holding gigabytes of resident memory, and never reaches the
//! property. The measured boundary is recorded in the developers' guide's
//! harness inventory: the plan-and-outcome conversion path is covered by the
//! `proptest` decision-table oracle and the unit tests, while Kani covers the
//! status-to-count mapping and the empty-pass guard, which are the finite
//! kernels without heap collections.
//!
//! # Bounds
//!
//! Symbolic booleans for the status shape and policy flags; one concrete empty
//! plan for the false-success guard. No loops are introduced by the harnesses.

use crate::{
    reporting::{
        ScenarioStatus,
        conversion::{ConversionError, record_from},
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
        matches!(result, Err(ConversionError::EmptyPlan)),
        "a zero-step passing outcome must be refused as EmptyPlan",
    );
}
