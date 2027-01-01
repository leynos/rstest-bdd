//! Seeded negative control N4: `fold_harness_result` fault.

use vstd::prelude::{verus, verus_spec};

pub(crate) use crate::real_kernel::{
    first_terminal_index, resolve_skip_policy, terminal_of,
};
pub(crate) use crate::spec::{FoldVerdict, StepStatus, TerminalKind};

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::fold_contract(explicit_failure, step_count, forced, result),
))]
pub(crate) fn fold_harness_result(
    explicit_failure: bool,
    step_count: usize,
    forced: bool,
) -> FoldVerdict {
    if explicit_failure {
        return FoldVerdict::ExplicitFailure;
    }
    // Seeded fault: a forced skip is reported even for an empty plan.
    if forced {
        return FoldVerdict::ForcedSkip;
    }
    if step_count == 0 {
        return FoldVerdict::EmptyPlan;
    }
    FoldVerdict::Pass
}
