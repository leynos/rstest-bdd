//! Specifications for the shared first-free name allocator.
//!
//! The allocator state is a set of used names plus a per-stem cursor over the
//! eligible suffix range `[initial, max]`. `allocator_invariant` states the
//! invariant every public operation preserves:
//!
//! * the suffix range is non-empty;
//! * every stored cursor lies in the eligible range;
//! * every suffix strictly below a stored cursor is already in the used set as
//!   a full candidate name.
//!
//! `allocate_contract` states what `NameAllocator::allocate` promises: a fresh
//! base name is claimed unchanged with cursors untouched; a colliding request
//! returns the least eligible free candidate from the cursor onward, preserving
//! every prior reservation, or reports exhaustion with both the used set and
//! the cursors unchanged. In the successful collision case the stem's cursor
//! advances only to just above the minted suffix (clamped at `max`), so the
//! next request for that stem never re-probes a suffix below the candidate it
//! already skipped.

use vstd::prelude::{SpecAdd, SpecEq, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecOrd, SpecSub, int, nat, old, proof, verus, verus_spec};
use vstd::seq::{Seq, seq};
use vstd::set::Set;
use vstd::map::Map;
use vstd::view::View;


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

/// The invariant every public allocator operation preserves.
pub open spec fn allocator_invariant(
    initial: usize,
    max: usize,
    used: Set<Seq<char>>,
    cursors: Map<Seq<char>, usize>,
) -> bool {
    initial >= 1
    && initial <= max
    && (forall|k: Seq<char>| #[trigger] cursors.contains_key(k) ==>
        initial <= cursors[k] && cursors[k] <= max)
    && (forall|k: Seq<char>, s: usize|
        cursors.contains_key(k) && initial <= s && s < cursors[k]
        ==> #[trigger] used.contains(candidate(k, s)))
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
/// When `result` is `Ok(name)`, `name` is fresh against `before_used` and the
/// post state adds exactly that one name:
///
/// * if `base` itself was unused, `name == base` and the cursors are unchanged;
/// * otherwise `name == candidate(stem, s)` for the least eligible free suffix
///   `s` from the stem's cursor onward, and the stem's cursor advances to
///   `min(s + 1, max_suffix)` while every other cursor is unchanged.
///
/// When `result` is `Err((err_stem, err_last_suffix))`, `err_stem` equals
/// `stem`, `err_last_suffix` equals `max_suffix`, every eligible suffix from
/// the stem's cursor through `max_suffix` was already used, and both the used
/// set and the cursors are unchanged.
pub open spec fn allocate_contract(
    initial: usize,
    max_suffix: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, usize>,
    base: Seq<char>,
    stem: Seq<char>,
    result: Result<Seq<char>, (Seq<char>, usize)>,
    after_used: Set<Seq<char>>,
    after_cursors: Map<Seq<char>, usize>,
) -> bool {
    let start = if before_cursors.contains_key(stem) {
        before_cursors[stem]
    } else {
        initial
    };
    match result {
        Ok(name) => {
            is_used(before_used, name) == false
            && after_used == before_used.insert(name)
            && (if !is_used(before_used, base) {
                name == base
                && after_cursors == before_cursors
            } else {
                match least_free_suffix(before_used, stem, start, max_suffix) {
                    Some(sv) => {
                        name == candidate(stem, sv)
                        && after_cursors == before_cursors.insert(
                            stem,
                            if sv < max_suffix { (sv + 1) as usize } else { max_suffix },
                        )
                    }
                    None => false,
                }
            })
        }
        Err((err_stem, err_last_suffix)) => {
            err_stem == stem
            && err_last_suffix == max_suffix
            && match least_free_suffix(before_used, stem, start, max_suffix) {
                None => {
                    is_used(before_used, base)
                    && after_used == before_used
                    && after_cursors == before_cursors
                }
                Some(_) => false,
            }
        }
    }
}


/// Loop invariant for the collision search of [`allocate_contract`].
///
/// It combines the allocator invariant with the search state: the saved
/// `start` suffix matches the stem's cursor (or `initial`), `suffix` has not
/// passed `max`, the used set and cursors are still the pre-call state, the
/// requested `base` is already used, and every suffix strictly below `suffix`
/// from `start` onward is used as a full candidate name.
pub open spec fn allocate_loop_invariant(
    initial: usize,
    max: usize,
    before_used: Set<Seq<char>>,
    before_cursors: Map<Seq<char>, usize>,
    used: Set<Seq<char>>,
    cursors: Map<Seq<char>, usize>,
    stem: Seq<char>,
    base: Seq<char>,
    start: usize,
    suffix: usize,
) -> bool {
    allocator_invariant(initial, max, used, cursors)
    && start == (if before_cursors.contains_key(stem) {
        before_cursors[stem]
    } else {
        initial
    })
    && initial <= start && start <= suffix && suffix <= max
    && used == before_used
    && used.contains(base)
    && cursors == before_cursors
    && (forall|s: usize|
        initial <= s && s < suffix
        ==> #[trigger] used.contains(candidate(stem, s)))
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
