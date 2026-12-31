//! Seeded negative control N3: `resolve_skip_policy` fault.

use vstd::prelude::{verus, verus_spec};

pub(crate) use crate::real_kernel::{
    first_terminal_index, fold_harness_result, terminal_of,
};
pub(crate) use crate::spec::{StepStatus, TerminalKind};

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::policy_contract(plan_allows_skipping, fail_on_skipped, result),
))]
pub(crate) const fn resolve_skip_policy(
    plan_allows_skipping: bool,
    fail_on_skipped: bool,
) -> (bool, bool) {
    // Seeded fault: the effective permission ignores `fail_on_skipped`.
    (plan_allows_skipping, !plan_allows_skipping && fail_on_skipped)
}
