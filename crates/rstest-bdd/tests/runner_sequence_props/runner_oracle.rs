//! The reference-interpreter properties and their negative control.
//!
//! The oracle in `oracle.rs` derives what a generated case must produce from
//! the plan alone; these tests run the located strategy through both drivers
//! and require each real run to agree with that derivation field by field.
//! The located strategy already draws value returns, fixture errors (the
//! missing-fixture and unregistered kinds), both halves of the skip policy,
//! and a terminal at any position, so the comparison covers the whole plan
//! vocabulary INV-differential names.
//!
//! # Non-vacuity
//!
//! Agreement is trivial for a generator that only produces passes, so the
//! accumulated [`Witnesses`] must show that every status and every failure
//! classification was reached, and the first case's prediction is compared
//! against a deliberately corrupted run to prove the comparison can fail.

use proptest::prop_assert;

use crate::{
    oracle,
    oracle_check,
    sequence::{
        Arrangement,
        Kind,
        Step,
        Witnesses,
        located::{
            LocatedCase,
            LocatedStep,
            SCENARIO_LINE,
            Shape,
            run_case_located,
            run_case_located_async,
        },
    },
    sources_checks::check_located,
};

/// Both drivers agree with the reference interpreter on every generated case.
#[test]
fn both_drivers_agree_with_the_reference_interpreter() {
    let mut witnesses = Witnesses::default();
    check_located(|case| {
        let expected = oracle::predict_located(case);
        for (label, run) in [
            ("sync", run_case_located(case)),
            ("async", run_case_located_async(case)),
        ] {
            witnesses.record(
                &case
                    .steps
                    .iter()
                    .map(|located| located.step.clone())
                    .collect::<Vec<_>>(),
                case.arrangement,
                &run,
            );
            let actual = oracle_check::actual(&run);
            if let Err(report) = oracle_check::compare(&expected, &actual) {
                prop_assert!(
                    false,
                    "the {label} driver disagreed with the oracle on {:?}: {report}\nrun: {}",
                    case,
                    oracle_check::describe_outcome(&run.outcome),
                );
            }
        }
        Ok(())
    });
    witnesses.assert_complete();
}

/// The comparison rejects a run whose record was corrupted.
#[test]
fn the_oracle_comparison_rejects_a_corrupted_run() {
    let case = a_case();
    let run = run_case_located(&case);
    let expected = oracle::predict_located(&case);
    let clean = oracle_check::actual(&run);
    oracle_check::compare(&expected, &clean).expect("a real run must agree with the oracle");

    let mut corrupted = clean.clone();
    let Some(first) = corrupted.steps.first_mut() else {
        panic!("the fixture has at least one step");
    };
    first.status = rstest_bdd::runner::StepStatus::Failed;
    let report = oracle_check::compare(&expected, &corrupted)
        .expect_err("a corrupted record must be rejected");
    assert!(
        report.contains("steps:"),
        "the step record mismatch must be named; got {report}",
    );

    let mut bypassed = clean;
    bypassed.bypassed.push(case.steps.len());
    let report = oracle_check::compare(&expected, &bypassed)
        .expect_err("an invented bypassed record must be rejected");
    assert!(
        report.contains("bypassed set"),
        "the bypassed mismatch must be named; got {report}",
    );
}

/// A minimal two-step case: a passing step followed by a value-returning one.
fn a_case() -> LocatedCase {
    let located = |kind: Kind| LocatedStep {
        step: Step {
            kind,
            keyword: kind.keyword(),
            line: 1,
        },
        shape: Shape::LineAndColumn,
    };
    LocatedCase {
        steps: vec![located(Kind::Pass), located(Kind::ReturnValue)],
        arrangement: Arrangement::OneProbe,
        scenario_line: Some(SCENARIO_LINE),
        allow_skipped: false,
        fail_on_skipped: false,
    }
}
