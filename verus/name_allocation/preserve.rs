//! Preservation lemmas for the shared name-allocation invariant.
//!
//! These lemmas connect one [`crate::spec::allocate_contract`] step to the
//! next: minting a fresh suffix or recording terminal exhaustion keeps
//! `allocator_invariant` true, so an arbitrary sequence of calls preserves it.

use vstd::{
    map::Map,
    prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, proof, verus},
    seq::Seq,
    set::Set,
};

use crate::spec::{allocator_invariant, candidate, cursor_state_valid};

verus! {

/// Minting a fresh suffix preserves the allocator invariant.
pub proof fn lemma_allocate_success_preserves_invariant(
    initial: usize,
    max: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, Option<usize>>,
    stem: Seq<char>,
    start: usize,
    suffix: usize,
)
    requires
        allocator_invariant(initial, max, before_used, before_cursors),
        if before_cursors.contains_key(stem) {
            before_cursors[stem] == Some(start)
        } else {
            start == initial
        },
        initial <= start && start <= suffix && suffix <= max,
        forall|s: usize| initial <= s && s < suffix
            ==> #[trigger] before_used.contains(candidate(stem, s)),
        !before_used.contains(candidate(stem, suffix)),
    ensures
        allocator_invariant(
            initial,
            max,
            before_used.insert(candidate(stem, suffix)),
            before_cursors.insert(
                stem,
                if suffix < max { Some((suffix + 1) as usize) } else { None },
            ),
        ),
{
    let after_used = before_used.insert(candidate(stem, suffix));
    let after_cursor: Option<usize> = if suffix < max {
        Some((suffix + 1) as usize)
    } else {
        None
    };
    let after_cursors = before_cursors.insert(stem, after_cursor);
    assert(initial >= 1 && initial <= max);
    assert forall|k: Seq<char>| #[trigger] after_cursors.contains_key(k)
        implies cursor_state_valid(initial, max, after_used, k, after_cursors[k]) by {
        if k == stem {
            if suffix < max {
                assert forall|s: usize| initial <= s && s < (suffix + 1) as usize
                    implies #[trigger] after_used.contains(candidate(stem, s)) by {
                    if s == suffix {
                        assert(after_used.contains(candidate(stem, suffix)));
                    } else {
                        assert(before_used.contains(candidate(stem, s)));
                    }
                }
            } else {
                assert(suffix == max);
                assert forall|s: usize| initial <= s && s <= max
                    implies #[trigger] after_used.contains(candidate(stem, s)) by {
                    if s == suffix {
                        assert(after_used.contains(candidate(stem, suffix)));
                    } else {
                        assert(before_used.contains(candidate(stem, s)));
                    }
                }
            }
        } else {
            vstd::map::lemma_map_insert_domain(before_cursors, stem, after_cursor);
            vstd::map::axiom_map_insert_different(before_cursors, k, stem, after_cursor);
            assert(after_cursors.dom().contains(k));
            assert(before_cursors.dom().insert(stem).contains(k));
            assert(before_cursors.contains_key(k));
            assert(after_cursors[k] == before_cursors[k]);
            assert(cursor_state_valid(initial, max, before_used, k, before_cursors[k]));
            match before_cursors[k] {
                Some(next) => {
                    assert forall|s: usize| initial <= s && s < next
                        implies #[trigger] after_used.contains(candidate(k, s)) by {
                        assert(before_used.contains(candidate(k, s)));
                    }
                }
                None => {
                    assert forall|s: usize| initial <= s && s <= max
                        implies #[trigger] after_used.contains(candidate(k, s)) by {
                        assert(before_used.contains(candidate(k, s)));
                    }
                }
            }
        }
    }
}

/// Recording terminal exhaustion preserves the allocator invariant.
pub proof fn lemma_allocate_exhausted_preserves_invariant(
    initial: usize,
    max: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, Option<usize>>,
    stem: Seq<char>,
    start: usize,
    suffix: usize,
)
    requires
        allocator_invariant(initial, max, before_used, before_cursors),
        if before_cursors.contains_key(stem) {
            before_cursors[stem] == Some(start)
        } else {
            start == initial
        },
        initial <= start && start <= suffix && suffix == max,
        forall|s: usize| initial <= s && s < suffix
            ==> #[trigger] before_used.contains(candidate(stem, s)),
        before_used.contains(candidate(stem, suffix)),
    ensures
        allocator_invariant(initial, max, before_used, before_cursors.insert(stem, None)),
{
    let after_cursors = before_cursors.insert(stem, None);
    assert(initial >= 1 && initial <= max);
    assert forall|k: Seq<char>| #[trigger] after_cursors.contains_key(k)
        implies cursor_state_valid(initial, max, before_used, k, after_cursors[k]) by {
        if k == stem {
            assert forall|s: usize| initial <= s && s <= max
                implies #[trigger] before_used.contains(candidate(stem, s)) by {
                if s < suffix {
                    assert(before_used.contains(candidate(stem, s)));
                } else {
                    assert(s == max);
                    assert(before_used.contains(candidate(stem, suffix)));
                }
            }
        } else {
            vstd::map::lemma_map_insert_domain(before_cursors, stem, None);
            vstd::map::axiom_map_insert_different(before_cursors, k, stem, None);
            assert(after_cursors.dom().contains(k));
            assert(before_cursors.dom().insert(stem).contains(k));
            assert(before_cursors.contains_key(k));
            assert(after_cursors[k] == before_cursors[k]);
            assert(cursor_state_valid(initial, max, before_used, k, before_cursors[k]));
        }
    }
}


/// A one-entry cursor map inherits the invariant from its entry.
pub proof fn lemma_invariant_single_cursor(
    initial: usize,
    max: usize,
    used: Set<Seq<char>>,
    stem: Seq<char>,
    cursor: Option<usize>,
    cursors: Map<Seq<char>, Option<usize>>,
)
    requires
        initial >= 1,
        initial <= max,
        cursors.dom() == Set::<Seq<char>>::empty().insert(stem),
        cursors[stem] == cursor,
        cursor_state_valid(initial, max, used, stem, cursor),
    ensures
        allocator_invariant(initial, max, used, cursors),
{
    assert forall|k: Seq<char>| #[trigger] cursors.contains_key(k)
        implies cursor_state_valid(initial, max, used, k, cursors[k]) by {
        assert(cursors.dom().contains(k));
        assert(k == stem);
        assert(cursors[k] == cursor);
    }
}

} // verus!
