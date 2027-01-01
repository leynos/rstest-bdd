//! Seeded negative control N2: `first_terminal_index` fault.

use vstd::prelude::{int, proof, verus, verus_spec, SpecAdd, SpecOrd, SpecSub};
use vstd::view::View;

pub(crate) use crate::real_kernel::{
    fold_harness_result, resolve_skip_policy, terminal_of,
};
pub(crate) use crate::spec::{StepStatus, TerminalKind};

#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        crate::spec::first_terminal_contract(
            statuses@,
            match result {
                Some(k) => Some(k as int),
                None => None,
            },
        ),
))]
pub(crate) fn first_terminal_index(statuses: &[StepStatus]) -> Option<usize> {
    let mut index: usize = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= statuses.len(),
            forall|j: int| 0 <= j < index as int ==> crate::spec::terminal_spec(
                statuses@[j],
            ).is_none(),
            crate::spec::no_terminal_before(statuses@, index as int),
        decreases statuses.len() - index,
    ))]
    while index < statuses.len() {
        if terminal_of(statuses[index]).is_some() {
            // Seeded fault: report the index after the terminal.
            return Some(index + 1);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::spec::lemma_no_terminal_before(statuses@, index as int + 1);
        }
        index += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { crate::spec::lemma_no_terminal_before(statuses@, statuses.len() as int); }
    None
}
