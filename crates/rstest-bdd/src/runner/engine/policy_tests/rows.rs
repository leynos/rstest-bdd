//! The skip-policy resolution table: every accessor of a resolved [`SkipPolicy`].
//!
//! `assemble` tests the policy through the record it produces; this module
//! pins the four rows of `SkipPolicy::resolve` directly, because the drivers
//! and the macro bridge read the flags before any outcome exists (the tracing
//! event in each driver reads `fail_on_skipped()`), and a wrong field there
//! would not show up in a record assertion.

use crate::runner::engine::policy::SkipPolicy;

#[test]
fn resolved_policy_accessors_follow_the_four_rows() {
    let rows = [
        // (plan_allows_skipping, fail_on_skipped, allow_skipped, fail_on_skipped, forced)
        (false, false, true, false, false),
        (false, true, false, true, true),
        (true, false, true, false, false),
        (true, true, true, true, false),
    ];
    for (plan_allows, fail, allow, fail_echo, forced) in rows {
        let policy = SkipPolicy::resolve(plan_allows, fail);
        assert_eq!(
            (policy.allow_skipped(), policy.fail_on_skipped()),
            (allow, fail_echo),
            "resolve({plan_allows}, {fail}) must keep both flags",
        );
        let record = policy.into_record();
        assert_eq!(
            (record.allow_skipped, record.forced_failure),
            (allow, forced),
            "resolve({plan_allows}, {fail}) records (allow_skipped, forced_failure)",
        );
        assert_eq!(
            policy.forced_failure(),
            !allow && fail,
            "forced_failure is !allow_skipped && fail_on_skipped",
        );
    }
}
