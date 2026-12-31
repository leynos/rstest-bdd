//! Seeded negative control N1: the projection drops a duplicate occurrence.
//!
//! Copies the real projection twin and seeds one fault: a placeholder whose
//! index already appears in the result is skipped. Removing the
//! `&& !indices.contains(&index)` fault restores the verified projection.

use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec};
use vstd::view::View;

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
        if flags[index] && !indices.contains(&index) {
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
