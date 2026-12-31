//! Verus-verified twin of the step-pattern occurrence projection.
//!
//! This module is compiled only when Verus expands `verus!`
//! (`cfg(verus_keep_ghost)`). It repeats the executable logic of
//! `placeholder_indices` from [`super`], with the loop invariants and final
//! assertions that establish its contract. See [`super::verified`] for the
//! bridge between the shipped definitions and the twins.

use vstd::{
    prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec},
    view::View,
};

verus! {

/// Return the offsets of every `true` flag, in ascending order.
pub fn placeholder_indices(flags: &[bool]) -> (result: Vec<usize>)
    ensures crate::spec::indices_contract(flags@, result@),
{
    let mut indices: Vec<usize> = Vec::new();
    let mut index: usize = 0;
    #[verus_spec(
        invariant
            (index as int) <= (flags@.len() as int),
            crate::spec::as_ints(indices@)
                == crate::spec::indices_ref(flags@, index as int),
        decreases flags.len() - index,
    )]
    while index < flags.len() {
        if flags.get(index).copied().unwrap_or_default() {
            proof! {
                assert(flags@[index as int]);
                crate::kernel_lemmas::lemma_indices_ref_step(flags@, index as int);
                crate::kernel_lemmas::lemma_as_ints_push(indices@, index);
            }
            indices.push(index);
        } else {
            proof! {
                assert(!flags@[index as int]);
                crate::kernel_lemmas::lemma_indices_ref_step(flags@, index as int);
            }
        }
        proof! {
            assert(index < usize::MAX);
        }
        index += 1;
    }
    proof! {
        assert(crate::spec::as_ints(indices@)
            == crate::spec::indices_ref(flags@, flags@.len() as int));
        crate::kernel_lemmas::lemma_as_ints_len(indices@);
        crate::kernel_lemmas::lemma_indices_ref_len(flags@, flags@.len() as int);
        crate::kernel_lemmas::lemma_indices_ref_sorted(flags@, flags@.len() as int);
        assert forall|j: int| #![trigger indices@[j]]
            0 <= j < indices@.len() implies
            ((indices@[j] as int) < (flags@.len() as int)
                && flags@[indices@[j] as int]) by {
            crate::kernel_lemmas::lemma_as_ints_index(indices@, j);
        }
        assert forall|j: int| #![trigger indices@[j]]
            0 <= j && j + 1 < indices@.len() implies
            ((indices@[j] as int) < (indices@[j + 1] as int)) by {
            crate::kernel_lemmas::lemma_as_ints_index(indices@, j);
            crate::kernel_lemmas::lemma_as_ints_index(indices@, j + 1);
        }
        assert forall|i: int| 0 <= i < flags@.len() as int && flags@[i] implies
            (exists|j: int| #![trigger indices@[j]] 0 <= j < indices@.len()
                && (indices@[j] as int) == i) by {
            crate::kernel_lemmas::lemma_indices_ref_complete(
                flags@,
                flags@.len() as int,
                i,
            );
            let j = choose|j: int| 0 <= j < indices@.len()
                && crate::spec::as_ints(indices@)[j] == i;
            crate::kernel_lemmas::lemma_as_ints_index(indices@, j);
            assert(indices@[j] as int == i);
        }
    }
    indices
}

}
