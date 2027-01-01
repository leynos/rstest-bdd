//! Specifications for the shared first-free name allocator.
//!
//! The allocator state is a set of used names plus a per-stem cursor over the
//! eligible suffix range `[initial, max]`. A cursor is `Some(next)` while
//! suffix search continues, or `None` once the stem is terminally exhausted.
//! `allocator_invariant` states the invariant every public operation preserves:
//!
//! * the suffix range is non-empty;
//! * every stored `Some` cursor lies in the eligible range, and every suffix strictly below it is
//!   already used as a full candidate name;
//! * every stored `None` cursor means every suffix in the range is used.
//!
//! `allocate_contract` states what `NameAllocator::allocate` promises: a fresh
//! base name is claimed unchanged with cursors untouched; a colliding request
//! returns the least eligible free candidate from the cursor onward, preserving
//! every prior reservation and the allocator invariant, or reports exhaustion
//! with the used set unchanged, the exhausted stem recorded as `None`, and no
//! counter wrap.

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

verus! {

/// Decimal representation of a natural number.
pub open spec fn decimal(n: nat) -> Seq<char>
    decreases n,
{
    if n < 10 {
        seq![(48 + n) as char]
    } else {
        decimal(n / 10) + seq![(48 + (n % 10)) as char]
    }
}

/// The candidate name for collision stem `stem` and suffix `s`.
pub open spec fn candidate(stem: Seq<char>, s: usize) -> Seq<char> {
    stem + seq!['_' as char] + decimal(s as nat)
}

/// Whether one stored cursor is consistent with the used set.
pub open spec fn cursor_state_valid(
    initial: usize,
    max: usize,
    used: Set<Seq<char>>,
    stem: Seq<char>,
    cursor: Option<usize>,
) -> bool {
    match cursor {
        Some(next) => {
            initial <= next
            && next <= max
            && (forall|s: usize| initial <= s && s < next
                ==> #[trigger] used.contains(candidate(stem, s)))
        }
        None => forall|s: usize| initial <= s && s <= max
            ==> #[trigger] used.contains(candidate(stem, s)),
    }
}

/// The invariant every public allocator operation preserves.
pub open spec fn allocator_invariant(
    initial: usize,
    max: usize,
    used: Set<Seq<char>>,
    cursors: Map<Seq<char>, Option<usize>>,
) -> bool {
    initial >= 1
    && initial <= max
    && (forall|k: Seq<char>| #[trigger] cursors.contains_key(k) ==>
        cursor_state_valid(initial, max, used, k, cursors[k]))
}

/// Whether a candidate name was already handed out.
pub open spec fn is_used(used: Set<Seq<char>>, name: Seq<char>) -> bool {
    used.contains(name)
}

/// The least free suffix for `stem` at or above `from` and at most `max`, if
/// one exists.
pub open spec fn least_free_suffix(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    from: usize,
    max: usize,
) -> Option<usize>
    decreases if from <= max { max - from } else { 0 },
{
    if from > max {
        None
    } else if !used.contains(candidate(stem, from)) {
        Some(from)
    } else if from == max {
        None
    } else {
        least_free_suffix(used, stem, (from + 1) as usize, max)
    }
}

/// The full postcondition of one allocation call.
///
/// When `result` is `Ok(name)`, `name` is fresh against `before_used`, the
/// post state adds exactly that one name, and the allocator invariant holds:
///
/// * if `base` itself was unused, `name == base` and the cursors are unchanged;
/// * otherwise `name == candidate(stem, s)` for the least eligible free suffix
///   `s` from the stem's cursor onward, and the stem's cursor advances to
///   `Some(min(s + 1, max_suffix))`, or `None` when `s == max_suffix`.
///
/// When `result` is `Err((err_stem, err_last_suffix))`, `err_stem` equals
/// `stem`, `err_last_suffix` equals `max_suffix`, the used set is unchanged,
/// no free suffix remains, and the stem is recorded as terminally exhausted
/// (`None`) without wrapping.
pub open spec fn allocate_contract(
    initial: usize,
    max_suffix: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, Option<usize>>,
    base: Seq<char>,
    stem: Seq<char>,
    result: Result<Seq<char>, (Seq<char>, usize)>,
    after_used: Set<Seq<char>>,
    after_cursors: Map<Seq<char>, Option<usize>>,
) -> bool {
    let start: Option<usize> = if before_cursors.contains_key(stem) {
        before_cursors[stem]
    } else {
        Some(initial)
    };
    match result {
        Ok(name) => {
            is_used(before_used, name) == false
            && after_used == before_used.insert(name)
            && (if !is_used(before_used, base) {
                name == base
                && after_cursors == before_cursors
            } else {
                match start {
                    Some(from) => match least_free_suffix(before_used, stem, from, max_suffix) {
                        Some(sv) => {
                            name == candidate(stem, sv)
                            && after_cursors == before_cursors.insert(
                                stem,
                                if sv < max_suffix { Some((sv + 1) as usize) } else { None },
                            )
                        }
                        None => false,
                    },
                    None => false,
                }
            })
            && allocator_invariant(initial, max_suffix, after_used, after_cursors)
        }
        Err((err_stem, err_last_suffix)) => {
            err_stem == stem
            && err_last_suffix == max_suffix
            && (match start {
                None => {
                    is_used(before_used, base)
                    && after_used == before_used
                    && after_cursors == before_cursors
                    && least_free_suffix(before_used, stem, initial, max_suffix) is None
                }
                Some(from) => match least_free_suffix(before_used, stem, from, max_suffix) {
                    None => is_used(before_used, base)
                        && after_used == before_used
                        && after_cursors == before_cursors.insert(stem, None),
                    Some(_) => false,
                },
            })
            && allocator_invariant(initial, max_suffix, after_used, after_cursors)
        }
    }
}

/// Loop invariant for the collision search of [`allocate_contract`].
///
/// It combines the allocator invariant with the search state: the saved
/// `start` suffix matches the stem's cursor (or `initial`), `suffix` has not
/// passed `max`, the used set and cursors are still the pre-call state, the
/// requested `base` is already used, and every suffix from `initial` up to
/// `suffix` is used as a full candidate name.
pub open spec fn allocate_loop_invariant(
    initial: usize,
    max: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, Option<usize>>,
    used: Set<Seq<char>>,
    cursors: Map<Seq<char>, Option<usize>>,
    stem: Seq<char>,
    base: Seq<char>,
    start: usize,
    suffix: usize,
) -> bool {
    allocator_invariant(initial, max, used, cursors)
    && (if before_cursors.contains_key(stem) {
        before_cursors[stem] == Some(start)
    } else {
        start == initial
    })
    && initial <= start && start <= suffix && suffix <= max
    && used == before_used
    && used.contains(base)
    && cursors == before_cursors
    && (forall|s: usize|
        initial <= s && s < suffix
        ==> #[trigger] used.contains(candidate(stem, s)))
}

/// A terminally exhausted cursor admits no free suffix.
pub proof fn lemma_exhausted_cursor_no_free(
    initial: usize,
    max: usize,
    used: Set<Seq<char>>,
    cursors: Map<Seq<char>, Option<usize>>,
    stem: Seq<char>,
)
    requires
        allocator_invariant(initial, max, used, cursors),
        cursors.contains_key(stem),
        cursors[stem] is None,
    ensures
        forall|s: usize| initial <= s && s <= max ==> #[trigger] used.contains(candidate(stem, s)),
        least_free_suffix(used, stem, initial, max) is None,
{
    assert(cursor_state_valid(initial, max, used, stem, cursors[stem]));
    assert(forall|s: usize| initial <= s && s <= max ==> #[trigger] used.contains(candidate(stem, s)));
    lemma_all_used_no_suffix(used, stem, initial, max);
}

/// A free candidate at `suffix` is the least free suffix from `start`.
pub proof fn lemma_allocate_success(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    start: usize,
    suffix: usize,
    max: usize,
)
    requires
        start <= suffix,
        suffix <= max,
        !used.contains(candidate(stem, suffix)),
        forall|s: usize| start <= s && s < suffix ==> #[trigger] used.contains(candidate(stem, s)),
    ensures
        least_free_suffix(used, stem, start, max) == Some(suffix),
{
    lemma_least_free_suffix_is_some(used, stem, start, suffix, max);
}

/// A used candidate at `max` means every eligible suffix is used.
pub proof fn lemma_allocate_exhausted(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    start: usize,
    suffix: usize,
    max: usize,
)
    requires
        start <= suffix,
        suffix == max,
        used.contains(candidate(stem, suffix)),
        forall|s: usize| start <= s && s < suffix ==> #[trigger] used.contains(candidate(stem, s)),
    ensures
        forall|s: usize| start <= s && s <= max ==> #[trigger] used.contains(candidate(stem, s)),
        least_free_suffix(used, stem, start, max) is None,
{
    lemma_combined_all_used(used, stem, start, suffix, max);
    lemma_all_used_no_suffix(used, stem, start, max);
}

/// If every eligible suffix from `from` through `max` is used, no free suffix
/// exists.
pub proof fn lemma_all_used_no_suffix(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    from: usize,
    max: usize,
)
    requires
        from <= max,
        forall|t: usize| from <= t && t <= max ==> #[trigger] used.contains(candidate(stem, t)),
    ensures
        least_free_suffix(used, stem, from, max) is None,
    decreases max - from,
{
    assert(used.contains(candidate(stem, from)));
    if from < max {
        lemma_all_used_no_suffix(used, stem, (from + 1) as usize, max);
    }
}

/// If `s` is free and every earlier suffix from `from` is used, `s` is the
/// least free suffix.
pub proof fn lemma_least_free_suffix_is_some(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    from: usize,
    s: usize,
    max: usize,
)
    requires
        from <= s,
        s <= max,
        !used.contains(candidate(stem, s)),
        forall|t: usize| from <= t && t < s ==> #[trigger] used.contains(candidate(stem, t)),
    ensures
        least_free_suffix(used, stem, from, max) == Some(s),
    decreases s - from,
{
    if from == s {
    } else {
        assert(used.contains(candidate(stem, from)));
        lemma_least_free_suffix_is_some(used, stem, (from + 1) as usize, s, max);
    }
}


/// Combine two used ranges into one covering range.
pub proof fn lemma_combined_all_used(
    used: Set<Seq<char>>,
    stem: Seq<char>,
    start: usize,
    suffix: usize,
    max: usize,
)
    requires
        start <= suffix,
        suffix <= max,
        forall|t: usize| start <= t && t < suffix ==> #[trigger] used.contains(candidate(stem, t)),
        forall|t: usize| suffix <= t && t <= max ==> #[trigger] used.contains(candidate(stem, t)),
    ensures
        forall|t: usize| start <= t && t <= max ==> #[trigger] used.contains(candidate(stem, t)),
{
}


/// Decimal `2` renders as the single character `'2'`.
pub proof fn lemma_decimal_two() {
    assert(decimal(2) == seq!['2']) by (compute);
}

/// Decimal `3` renders as the single character `'3'`.
pub proof fn lemma_decimal_three() {
    assert(decimal(3) == seq!['3']) by (compute);
}

/// The candidate for suffix `2` over `same` is `same_2`.
pub proof fn lemma_candidate_same_2()
    ensures candidate(seq!['s', 'a', 'm', 'e'], 2usize)
        == seq!['s', 'a', 'm', 'e', '_', '2'],
{
    lemma_decimal_two();
}

/// The candidate for suffix `3` over `same` is `same_3`.
pub proof fn lemma_candidate_same_3()
    ensures candidate(seq!['s', 'a', 'm', 'e'], 3usize)
        == seq!['s', 'a', 'm', 'e', '_', '3'],
{
    lemma_decimal_three();
}

/// Adding a different final character produces a different sequence.
pub proof fn lemma_push_ne<A>(prefix: Seq<A>, left: A, right: A)
    requires left != right,
    ensures prefix.push(left) != prefix.push(right),
{
    assert((prefix.push(left)).last() == left);
    assert((prefix.push(right)).last() == right);
}

/// The candidate for suffix `3` over `same` is `same_3` and differs from
/// `same_2`.
pub proof fn lemma_candidate_same_3_differs() {
    lemma_candidate_same_3();
    lemma_candidate_same_2();
    lemma_push_ne(seq!['s', 'a', 'm', 'e', '_'], '2', '3');
    assert(candidate(seq!['s', 'a', 'm', 'e'], 3usize) != candidate(seq!['s', 'a', 'm', 'e'], 2usize));
}

} // verus!
