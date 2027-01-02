//! Conversion tests for skip policy and plan permission.
//!
//! Kept in a child module so the primary conversion tests stay inside the
//! repository's file-length budget. Each case constructs a plan and an outcome
//! that the runner could produce — or deliberately could not, for the guards —
//! and asserts the exact record or [`ConversionError`] it produces.

use rstest::rstest;

use super::support::{one_step_plan, skipped_outcome};
use crate::{
    reporting::{
        ScenarioStatus,
        conversion::{ConversionError, record_from},
    },
    runner::{ScenarioSkip, SkipPolicyRecord, SkipRecord},
};

/// Build the skip record under test: one message, no source, and the supplied
/// policy flags.
fn skip_with_policy(allow_skipped: bool, forced_failure: bool) -> ScenarioSkip {
    ScenarioSkip::new(
        0,
        SkipRecord {
            message: Some("pending".into()),
            source: None,
        },
        SkipPolicyRecord {
            allow_skipped,
            forced_failure,
        },
    )
}

/// A skip whose outcome records a consistent policy converts, and the record
/// carries the plan's own permission rather than the outcome's effective one.
#[rstest]
#[case::permissive_plan_effective_skip(false, true, false)]
#[case::allowed_plan(true, true, false)]
fn a_permitted_skip_records_the_plans_own_permission(
    #[case] plan_allows: bool,
    #[case] outcome_allows: bool,
    #[case] outcome_forced: bool,
) {
    let plan = one_step_plan(plan_allows);
    let skip = skip_with_policy(outcome_allows, outcome_forced);
    let outcome = skipped_outcome(&plan, skip);

    let record = record_from(&plan, &outcome).expect("a permitted skip converts");
    let ScenarioStatus::Skipped(stored) = record.status() else {
        panic!("expected a skip; got {:?}", record.status());
    };
    assert_eq!(
        (stored.allow_skipped(), stored.forced_failure()),
        (plan_allows, false),
        "the record must carry the plan's own permission, and fail_on_skipped is off",
    );
}

/// A skip whose outcome contradicts the plan's permission, or is both permitted
/// and forced, is rejected as a policy mismatch rather than silently recorded.
#[rstest]
#[case::below_the_plans_permission(true, false, false)]
#[case::both_permitted_and_forced(false, true, true)]
#[case::forced_under_a_permissive_plan(true, false, true)]
fn an_inconsistent_skip_policy_is_rejected(
    #[case] plan_allows: bool,
    #[case] outcome_allows: bool,
    #[case] outcome_forced: bool,
) {
    let plan = one_step_plan(plan_allows);
    let skip = skip_with_policy(outcome_allows, outcome_forced);
    let outcome = skipped_outcome(&plan, skip);

    assert!(
        matches!(
            record_from(&plan, &outcome),
            Err(ConversionError::PolicyMismatch { .. })
        ),
        "policy flags ({outcome_allows}, {outcome_forced}) contradict plan permission {plan_allows}",
    );
}
