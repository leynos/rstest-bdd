//! Non-vacuity witnesses for the shared name-allocation kernel.
//!
//! Each witness instantiates the kernel's contract or a specification
//! predicate on a concrete state and shows that the stated outcome is the
//! only one admitted. The witnesses use `compute` only on literal sequences
//! and sets, where the decimal renderer unfolds to a concrete suffix.

use vstd::{
    map::Map,
    prelude::{
        SpecAdd,
        SpecEq,
        SpecEuclideanMod,
        SpecEuclideanOrRealDiv,
        SpecOrd,
        SpecSub,
        int,
        nat,
        old,
        proof,
        verus,
        verus_spec,
    },
    seq::{Seq, seq},
    set::Set,
    view::View,
};

use crate::{
    preserve::lemma_invariant_single_cursor,
    spec::{
        allocate_contract,
        allocator_invariant,
        candidate,
        cursor_state_valid,
        least_free_suffix,
        lemma_candidate_same_3,
        lemma_decimal_three,
        lemma_decimal_two,
    },
};

verus! {

/// The empty allocator state with initial 1 and max 1 satisfies the invariant.
proof fn witness_invariant_empty() {
    assert(allocator_invariant(
        1usize,
        1usize,
        Set::<Seq<char>>::empty(),
        Map::<Seq<char>, Option<usize>>::empty(),
    ));
}

/// A fresh base is claimed unchanged with the cursors left alone.
proof fn witness_fresh_base_allocation() {
    let before = Set::<Seq<char>>::empty();
    let cursors = Map::<Seq<char>, Option<usize>>::empty();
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
    let cursors = Map::<Seq<char>, Option<usize>>::empty();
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
        cursors.insert(seq!['s', 'a', 'm', 'e'], Some(4usize)),
    ));
}

/// A full suffix range reports exhaustion with the used set unchanged and the
/// exhausted stem's cursor recorded as `None`.
proof fn witness_exhaustion() {
    let before = Set::empty()
        .insert(seq!['r'])
        .insert(seq!['r', '_', '1'])
        .insert(seq!['r', '_', '2']);
    let before_cursors = Map::<Seq<char>, Option<usize>>::empty().insert(seq!['r'], Some(2usize));
    let after_cursors = before_cursors.insert(seq!['r'], None);
    let result: Result<Seq<char>, (Seq<char>, usize)> = Err((seq!['r'], 2usize));
    lemma_decimal_two();
    lemma_decimal_three();
    assert(candidate(seq!['r'], 1usize) == seq!['r', '_', '1']);
    assert(candidate(seq!['r'], 2usize) == seq!['r', '_', '2']);
    assert(before.contains(candidate(seq!['r'], 1usize)));
    assert(before.contains(candidate(seq!['r'], 2usize)));
    assert(least_free_suffix(before, seq!['r'], 2usize, 2usize) == None) by (compute);
    assert(cursor_state_valid(1usize, 2usize, before, seq!['r'], None));
    assert(before_cursors.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_domain(before_cursors, seq!['r'], None);
    assert(after_cursors.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_same(before_cursors, seq!['r'], None);
    assert(after_cursors[seq!['r']] == None);
    lemma_invariant_single_cursor(
        1usize, 2usize, before, seq!['r'], None, after_cursors,
    );
    assert(allocate_contract(
        1usize,
        2usize,
        before,
        before_cursors,
        seq!['r'],
        seq!['r'],
        result,
        before,
        after_cursors,
    ));
}

/// A terminal exhaustion cursor rejects a repeat without probing or wrapping.
proof fn witness_terminal_exhaustion_repeat() {
    let before = Set::empty()
        .insert(seq!['r'])
        .insert(seq!['r', '_', '1'])
        .insert(seq!['r', '_', '2']);
    let empty_cursors = Map::<Seq<char>, Option<usize>>::empty();
    let cursors = empty_cursors.insert(seq!['r'], None);
    lemma_decimal_two();
    assert(candidate(seq!['r'], 1usize) == seq!['r', '_', '1']);
    assert(candidate(seq!['r'], 2usize) == seq!['r', '_', '2']);
    assert(before.contains(candidate(seq!['r'], 1usize)));
    assert(before.contains(candidate(seq!['r'], 2usize)));
    assert(least_free_suffix(before, seq!['r'], 1usize, 2usize) == None) by (compute);
    assert(cursor_state_valid(1usize, 2usize, before, seq!['r'], None));
    assert(empty_cursors.dom() == Set::<Seq<char>>::empty());
    vstd::map::lemma_map_insert_domain(empty_cursors, seq!['r'], None);
    assert(cursors.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_same(empty_cursors, seq!['r'], None);
    assert(cursors[seq!['r']] == None);
    lemma_invariant_single_cursor(
        1usize, 2usize, before, seq!['r'], None, cursors,
    );
    assert(allocate_contract(
        1usize,
        2usize,
        before,
        cursors,
        seq!['r'],
        seq!['r'],
        Err((seq!['r'], 2usize)),
        before,
        cursors,
    ));
}

/// A chain of allocations composes: every step preserves the invariant and
/// ends in terminal exhaustion without wrapping.
proof fn witness_allocation_sequence_preserves_invariant() {
    let empty = Set::<Seq<char>>::empty();
    let no_cursors = Map::<Seq<char>, Option<usize>>::empty();
    let after_one = empty.insert(seq!['r']);
    assert(allocate_contract(
        1usize, 3usize, empty, no_cursors,
        seq!['r'], seq!['r'], Ok(seq!['r']), after_one, no_cursors,
    ));
    assert(allocator_invariant(1usize, 3usize, after_one, no_cursors));
    lemma_decimal_two();
    lemma_decimal_three();
    assert(candidate(seq!['r'], 1usize) == seq!['r', '_', '1']);
    assert(candidate(seq!['r'], 2usize) == seq!['r', '_', '2']);
    assert(candidate(seq!['r'], 3usize) == seq!['r', '_', '3']);
    let after_two = after_one.insert(seq!['r', '_', '1']);
    let cursors_two = no_cursors.insert(seq!['r'], Some(2usize));
    assert(least_free_suffix(after_one, seq!['r'], 1usize, 3usize) == Some(1usize)) by (compute);
    lemma_decimal_two();
    lemma_decimal_three();
    assert(candidate(seq!['r'], 1usize) == seq!['r', '_', '1']);
    assert(after_two.contains(candidate(seq!['r'], 1usize)));
    assert(cursor_state_valid(1usize, 3usize, after_two, seq!['r'], Some(2usize)));
    assert(no_cursors.dom() == Set::<Seq<char>>::empty());
    vstd::map::lemma_map_insert_domain(no_cursors, seq!['r'], Some(2usize));
    assert(cursors_two.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_same(no_cursors, seq!['r'], Some(2usize));
    assert(cursors_two[seq!['r']] == Some(2usize));
    lemma_invariant_single_cursor(
        1usize, 3usize, after_two, seq!['r'], Some(2usize), cursors_two,
    );
    assert(allocate_contract(
        1usize, 3usize, after_one, no_cursors,
        seq!['r'], seq!['r'], Ok(seq!['r', '_', '1']), after_two, cursors_two,
    ));
    let after_three = after_two.insert(seq!['r', '_', '2']);
    let cursors_three = cursors_two.insert(seq!['r'], Some(3usize));
    assert(least_free_suffix(after_two, seq!['r'], 2usize, 3usize) == Some(2usize)) by (compute);
    assert(after_three.contains(candidate(seq!['r'], 1usize)));
    assert(after_three.contains(candidate(seq!['r'], 2usize)));
    assert(cursor_state_valid(1usize, 3usize, after_three, seq!['r'], Some(3usize)));
    vstd::map::lemma_map_insert_domain(cursors_two, seq!['r'], Some(3usize));
    assert(cursors_three.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_same(cursors_two, seq!['r'], Some(3usize));
    assert(cursors_three[seq!['r']] == Some(3usize));
    lemma_invariant_single_cursor(
        1usize, 3usize, after_three, seq!['r'], Some(3usize), cursors_three,
    );
    assert(allocate_contract(
        1usize, 3usize, after_two, cursors_two,
        seq!['r'], seq!['r'], Ok(seq!['r', '_', '2']), after_three, cursors_three,
    ));
    let after_four = after_three.insert(seq!['r', '_', '3']);
    let cursors_four = cursors_three.insert(seq!['r'], None);
    assert(least_free_suffix(after_three, seq!['r'], 3usize, 3usize) == Some(3usize)) by (compute);
    assert(candidate(seq!['r'], 3usize) == seq!['r', '_', '3']);
    assert(after_four.contains(candidate(seq!['r'], 1usize)));
    assert(after_four.contains(candidate(seq!['r'], 2usize)));
    assert(after_four.contains(candidate(seq!['r'], 3usize)));
    assert(cursor_state_valid(1usize, 3usize, after_four, seq!['r'], None));
    vstd::map::lemma_map_insert_domain(cursors_three, seq!['r'], None);
    assert(cursors_four.dom() == Set::<Seq<char>>::empty().insert(seq!['r']));
    vstd::map::lemma_map_insert_same(cursors_three, seq!['r'], None);
    assert(cursors_four[seq!['r']] == None);
    lemma_invariant_single_cursor(
        1usize, 3usize, after_four, seq!['r'], None, cursors_four,
    );
    assert(allocate_contract(
        1usize, 3usize, after_three, cursors_three,
        seq!['r'], seq!['r'], Ok(seq!['r', '_', '3']), after_four, cursors_four,
    ));
    assert(allocator_invariant(1usize, 3usize, after_four, cursors_four));
    assert(least_free_suffix(after_four, seq!['r'], 1usize, 3usize) == None) by (compute);
    assert(allocate_contract(
        1usize, 3usize, after_four, cursors_four,
        seq!['r'], seq!['r'], Err((seq!['r'], 3usize)), after_four, cursors_four,
    ));
}

/// The candidate helper is the same name the kernel's `push_decimal` builds,
/// witnessed by the concrete `candidate(root, 2)` rendering.
proof fn witness_candidate_rendering() {
    assert(candidate(seq!['s', 'a', 'm', 'e'], 2usize)
        == seq!['s', 'a', 'm', 'e', '_', '2']) by (compute);
}

}
