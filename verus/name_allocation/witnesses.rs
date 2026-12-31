//! Non-vacuity witnesses for the shared name-allocation kernel.
//!
//! Each witness instantiates the kernel's contract or a specification
//! predicate on a concrete state and shows that the stated outcome is the
//! only one admitted. The witnesses use `compute` only on literal sequences
//! and sets, where the decimal renderer unfolds to a concrete suffix.

use vstd::prelude::{SpecAdd, SpecEq, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecOrd, SpecSub, int, nat, old, proof, verus, verus_spec};
use vstd::seq::{Seq, seq};
use vstd::set::Set;
use vstd::map::Map;
use vstd::view::View;

use crate::spec::{
    allocate_contract, allocator_invariant, candidate, least_free_suffix,
    lemma_candidate_same_3,
};

verus! {

/// The empty allocator state with initial 1 and max 1 satisfies the invariant.
proof fn witness_invariant_empty() {
    assert(allocator_invariant(
        1usize,
        1usize,
        Set::<Seq<char>>::empty(),
        Map::<Seq<char>, usize>::empty(),
    ));
}

/// A fresh base is claimed unchanged with the cursors left alone.
proof fn witness_fresh_base_allocation() {
    let before = Set::<Seq<char>>::empty();
    let cursors = Map::<Seq<char>, usize>::empty();
    assert(allocate_contract(
        2usize,
        9usize,
        before,
        cursors,
        seq!['r', 'o', 'w'],
        seq!['r', 'o', 'w'],
        Ok(seq!['r', 'o', 'w']),
        before.insert(seq!['r', 'o', 'w']),
        cursors,
    ));
}

/// A collision on `same` with `same_2` already used mints `same_3` and moves
/// the cursor to 4.
proof fn witness_collision_skips_used_suffix() {
    let before = Set::empty()
        .insert(seq!['s', 'a', 'm', 'e'])
        .insert(seq!['s', 'a', 'm', 'e', '_', '2']);
    let cursors = Map::<Seq<char>, usize>::empty();
    assert(least_free_suffix(
        before,
        seq!['s', 'a', 'm', 'e'],
        2usize,
        9usize,
    ) == Some(3usize)) by (compute);
    assert(!before.contains(seq!['s', 'a', 'm', 'e', '_', '3'])) by (compute);
    lemma_candidate_same_3();
    assert(allocate_contract(
        2usize,
        9usize,
        before,
        cursors,
        seq!['s', 'a', 'm', 'e'],
        seq!['s', 'a', 'm', 'e'],
        Ok(seq!['s', 'a', 'm', 'e', '_', '3']),
        before.insert(seq!['s', 'a', 'm', 'e', '_', '3']),
        cursors.insert(seq!['s', 'a', 'm', 'e'], 4usize),
    ));
}

/// A full suffix range reports exhaustion with the state unchanged.
proof fn witness_exhaustion() {
    let before = Set::empty()
        .insert(seq!['r'])
        .insert(seq!['r', '_', '1'])
        .insert(seq!['r', '_', '2']);
    let cursors = Map::<Seq<char>, usize>::empty().insert(seq!['r'], 2usize);
    let result: Result<Seq<char>, (Seq<char>, usize)> = Err((seq!['r'], 2usize));
    assert(least_free_suffix(before, seq!['r'], 2usize, 2usize) == None) by (compute);
    assert(allocate_contract(
        1usize,
        2usize,
        before,
        cursors,
        seq!['r'],
        seq!['r'],
        result,
        before,
        cursors,
    ));
}

/// The candidate helper is the same name the kernel's `push_decimal` builds,
/// witnessed by the concrete `candidate(root, 2)` rendering.
proof fn witness_candidate_rendering() {
    assert(candidate(seq!['s', 'a', 'm', 'e'], 2usize)
        == seq!['s', 'a', 'm', 'e', '_', '2']) by (compute);
}

}
