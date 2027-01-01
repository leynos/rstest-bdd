//! Seeded negative control N1: `terminal_of` fault.

use vstd::prelude::{proof, verus, verus_spec};

pub(crate) use crate::real_kernel::{
    first_terminal_index, fold_harness_result, resolve_skip_policy,
};
pub(crate) use crate::spec::{StepStatus, TerminalKind};

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::terminal_contract(status, result),
))]
pub(crate) const fn terminal_of(status: StepStatus) -> Option<TerminalKind> {
    // Seeded fault: `Passed` is reported as a skip terminal.
    match status {
        StepStatus::Skipped => {
            proof! { crate::spec::lemma_terminal_skipped(); }
            Some(TerminalKind::Skip)
        }
        StepStatus::Failed => {
            proof! { crate::spec::lemma_terminal_failed(); }
            Some(TerminalKind::Fail)
        }
        StepStatus::Passed => Some(TerminalKind::Skip),
        StepStatus::Bypassed => {
            proof! { crate::spec::lemma_terminal_bypassed(); }
            None
        }
    }
}
