//! Conversion tests for skip policy and plan permission.
//!
//! Kept in a child module so the primary conversion tests stay inside the
//! repository's file-length budget. Each case constructs a plan and an outcome
//! that the runner could produce — or deliberately could not, for the guards —
//! and asserts the exact record or [`ConversionError`] it produces.

use super::support::{one_step_plan, skipped_outcome};
use crate::{
    reporting::{
        ScenarioStatus,
        conversion::{ConversionError, record_from},
    },
    runner::{ScenarioSkip, SkipPolicyRecord, SkipRecord},
};

/// A plan that permits skipping records its own permission even when the
/// outcome's effective policy permits skip because `fail_on_skipped` is off.
#[test]
fn a_permissive_skip_records_the_plans_own_permission() {
    let plan = one_step_plan(false);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: false,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    let record = record_from(&plan, &outcome).expect("a permitted skip converts");
    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!("expected a skip; got {:?}", record.status());
    };
    assert!(
        !stored.allow_skipped(),
        "the plan did not permit skipping, so the record must not say it did",
    );
    assert!(
        !stored.forced_failure(),
        "fail_on_skipped is off, so the skip is not forced",
    );
}

/// A plan that permits skipping records `allow_skipped = true` and is never
/// forced.
#[test]
fn an_allowed_skip_records_the_plans_permission() {
    let plan = one_step_plan(true);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: false,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    let record = record_from(&plan, &outcome).expect("an allowed skip converts");
    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!("expected a skip; got {:?}", record.status());
    };
    assert!(
        stored.allow_skipped(),
        "the plan permitted skipping, and the record must carry that",
    );
    assert!(!stored.forced_failure());
}

/// A skip whose outcome denies a permission the plan granted is rejected as a
/// policy mismatch rather than silently recorded.
#[test]
fn a_skip_below_the_plans_permission_is_rejected() {
    let plan = one_step_plan(true);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: false,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::PolicyMismatch { .. })
        ),
        "a plan that permits skipping cannot produce an outcome that denies it",
    );
}

/// A skip record that is both permitted and forced is rejected.
#[test]
fn a_skip_both_permitted_and_forced_is_rejected() {
    let plan = one_step_plan(false);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: true,
            forced_failure: true,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::PolicyMismatch { .. })
        ),
        "a skip cannot be both allowed and forced to fail",
    );
}

/// A plan that permits skipping cannot produce a forced-failure skip.
#[test]
fn a_forced_skip_under_a_permissive_plan_is_rejected() {
    let plan = one_step_plan(true);
    let skip = ScenarioSkip::new(
        0,
        SkipRecord {
            message: None,
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped: false,
            forced_failure: true,
        },
    );
    let outcome = skipped_outcome(&plan, skip);

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::PolicyMismatch { .. })
        ),
        "a permitting plan cannot produce a forced-failure skip",
    );
}
