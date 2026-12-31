//! Order lemmas for the specificity score and candidate rank.
//!
//! These prove reflexivity, symmetry, transitivity, totality and antisymmetry
//! of the score and rank orders, and that the production `cmp_rank` result
//! matches the contract `cmp_contract`. The fold proof uses transitivity to
//! show the selected row stays maximal after each extension.

use std::cmp::Ordering;

use vstd::prelude::{int, verus, SpecAdd, SpecEq, SpecOrd, SpecSub};
use vstd::seq::Seq;
use vstd::view::View;
use crate::resolution::CandidateRank;
use crate::score::SpecificityScore;
use crate::spec::{
    cmp_contract, rank_eq, rank_ge, rank_gt, score_cmp, score_eq, score_ge,
};

verus! {

pub open spec fn key(a: SpecificityScore) -> (int, int, int) {
    (a.literal_chars as int, 0int - (a.placeholder_count as int), a.typed_placeholder_count as int)
}

pub proof fn lemma_score_cmp_lt(a: SpecificityScore, b: SpecificityScore)
    ensures
        (score_cmp(a, b) == Ordering::Less) ==> !score_ge(a, b),
        (score_cmp(a, b) == Ordering::Greater) ==> score_ge(a, b),
        (score_cmp(a, b) == Ordering::Equal) ==> score_ge(a, b),
        score_ge(a, b) <==> score_cmp(a, b) != Ordering::Less,
{
}

pub proof fn lemma_score_cmp_flip(a: SpecificityScore, b: SpecificityScore)
    ensures
        (a.literal_chars != b.literal_chars) ==> (
            (score_cmp(a, b) == Ordering::Less) <==> (score_cmp(b, a) == Ordering::Greater)
        ),
        (a.literal_chars == b.literal_chars && a.placeholder_count != b.placeholder_count) ==> (
            (score_cmp(a, b) == Ordering::Less) <==> (score_cmp(b, a) == Ordering::Greater)
        ),
        (a.literal_chars == b.literal_chars && a.placeholder_count == b.placeholder_count
            && a.typed_placeholder_count != b.typed_placeholder_count) ==> (
            (score_cmp(a, b) == Ordering::Less) <==> (score_cmp(b, a) == Ordering::Greater)
        ),
        (a.literal_chars == b.literal_chars && a.placeholder_count == b.placeholder_count
            && a.typed_placeholder_count == b.typed_placeholder_count) ==> (
            score_cmp(a, b) == Ordering::Equal
        ),
{
}

pub proof fn lemma_score_ge_refl(a: SpecificityScore)
    ensures score_ge(a, a)
{
}

pub proof fn lemma_key_le_trans(x: (int, int, int), y: (int, int, int), z: (int, int, int))
    requires
        (x.0 < y.0 || (x.0 == y.0 && (x.1 < y.1 || (x.1 == y.1 && x.2 <= y.2)))),
        (y.0 < z.0 || (y.0 == z.0 && (y.1 < z.1 || (y.1 == z.1 && y.2 <= z.2)))),
    ensures x.0 < z.0 || (x.0 == z.0 && (x.1 < z.1 || (x.1 == z.1 && x.2 <= z.2)))
{
    if x.0 < y.0 {
        if y.0 < z.0 {
            assert(x.0 < z.0);
        } else if y.0 == z.0 {
            assert(x.0 < z.0);
        } else {
            assert(false);
        }
    } else if x.0 == y.0 {
        if y.0 < z.0 {
            assert(x.0 < z.0);
        } else if y.0 == z.0 {
            if x.1 < y.1 {
                if y.1 < z.1 { assert(x.1 < z.1); }
                else if y.1 == z.1 { assert(x.1 < z.1); }
                else { assert(false); }
            } else if x.1 == y.1 {
                if y.1 < z.1 { assert(x.1 < z.1); }
                else if y.1 == z.1 {
                    assert(x.2 <= y.2);
                    if y.2 <= z.2 { assert(x.2 <= z.2); }
                    else { assert(false); }
                } else { assert(false); }
            } else { assert(false); }
        } else { assert(false); }
    } else { assert(false); }
}

pub proof fn lemma_score_ge_trans(a: SpecificityScore, b: SpecificityScore, c: SpecificityScore)
    requires score_ge(a, b), score_ge(b, c)
    ensures score_ge(a, c)
{
    let ka = key(a);
    let kb = key(b);
    let kc = key(c);
    // derive key_le triples from score_ge
    assert(ka.0 > kb.0 || (ka.0 == kb.0 && (ka.1 > kb.1 || (ka.1 == kb.1 && ka.2 >= kb.2)))) by {
        if a.literal_chars != b.literal_chars {
            if a.literal_chars < b.literal_chars { assert(false); }
        } else if a.placeholder_count != b.placeholder_count {
            if a.placeholder_count > b.placeholder_count { assert(false); }
        } else if a.typed_placeholder_count != b.typed_placeholder_count {
            if a.typed_placeholder_count < b.typed_placeholder_count { assert(false); }
        }
    };
    assert(kb.0 > kc.0 || (kb.0 == kc.0 && (kb.1 > kc.1 || (kb.1 == kc.1 && kb.2 >= kc.2)))) by {
        if b.literal_chars != c.literal_chars {
            if b.literal_chars < c.literal_chars { assert(false); }
        } else if b.placeholder_count != c.placeholder_count {
            if b.placeholder_count > c.placeholder_count { assert(false); }
        } else if b.typed_placeholder_count != c.typed_placeholder_count {
            if b.typed_placeholder_count < c.typed_placeholder_count { assert(false); }
        }
    };
    if ka.0 > kc.0 || (ka.0 == kc.0 && (ka.1 > kc.1 || (ka.1 == kc.1 && ka.2 >= kc.2))) {
    } else {
        assert(false);
    }
}

pub proof fn lemma_score_ge_antisym(a: SpecificityScore, b: SpecificityScore)
    requires score_ge(a, b), score_ge(b, a)
    ensures score_eq(a, b)
{
    if a.literal_chars < b.literal_chars { assert(false); }
    if a.literal_chars > b.literal_chars { assert(false); }
    if a.placeholder_count > b.placeholder_count { assert(false); }
    if a.placeholder_count < b.placeholder_count { assert(false); }
    if a.typed_placeholder_count < b.typed_placeholder_count { assert(false); }
    if a.typed_placeholder_count > b.typed_placeholder_count { assert(false); }
}

pub proof fn lemma_score_ge_total(a: SpecificityScore, b: SpecificityScore)
    ensures score_ge(a, b) || score_ge(b, a)
{
    if a.literal_chars < b.literal_chars {
        assert(score_ge(b, a));
    } else if a.literal_chars > b.literal_chars {
        assert(score_ge(a, b));
    } else if a.placeholder_count > b.placeholder_count {
        assert(score_ge(b, a));
    } else if a.placeholder_count < b.placeholder_count {
        assert(score_ge(a, b));
    } else if a.typed_placeholder_count < b.typed_placeholder_count {
        assert(score_ge(b, a));
    } else if a.typed_placeholder_count > b.typed_placeholder_count {
        assert(score_ge(a, b));
    } else {
        assert(score_ge(a, b));
    }
}

pub proof fn lemma_rank_ge_refl(a: CandidateRank)
    ensures rank_ge(a, a)
{
    if !a.is_exact {
        lemma_score_ge_refl(a.score);
    }
}

pub proof fn lemma_rank_eq_refl(a: CandidateRank)
    ensures rank_eq(a, a)
{
    if !a.is_exact {
        assert(score_eq(a.score, a.score));
    }
}

pub proof fn lemma_rank_eq_sym(a: CandidateRank, b: CandidateRank)
    ensures rank_eq(a, b) <==> rank_eq(b, a)
{
    if !a.is_exact && !b.is_exact {
        if a.score.literal_chars != b.score.literal_chars {
            assert(!score_eq(a.score, b.score));
            assert(!score_eq(b.score, a.score));
        } else if a.score.placeholder_count != b.score.placeholder_count {
            assert(!score_eq(a.score, b.score));
            assert(!score_eq(b.score, a.score));
        } else if a.score.typed_placeholder_count != b.score.typed_placeholder_count {
            assert(!score_eq(a.score, b.score));
            assert(!score_eq(b.score, a.score));
        } else {
            assert(score_eq(a.score, b.score));
            assert(score_eq(b.score, a.score));
        }
    }
}

pub proof fn lemma_contract_result(a: CandidateRank, b: CandidateRank, result: Ordering)
    requires cmp_contract(a, b, result)
    ensures
        (result == Ordering::Greater) ==> rank_gt(a, b),
        (result != Ordering::Greater) ==> !rank_gt(a, b),
        (result == Ordering::Equal) ==> rank_eq(a, b),
        (result != Ordering::Equal) ==> !rank_eq(a, b),
        rank_gt(a, b) ==> (result == Ordering::Greater),
        rank_eq(a, b) ==> (result == Ordering::Equal),
        (result != Ordering::Greater) ==> (rank_ge(a, b) ==> rank_eq(a, b)),
{
    if !(result == Ordering::Greater) {
        if rank_ge(a, b) {
            if rank_eq(a, b) {
            } else {
                assert(rank_gt(a, b));
                assert(false);
            }
        }
    }
}

pub proof fn lemma_rank_ge_trans(a: CandidateRank, b: CandidateRank, c: CandidateRank)
    requires rank_ge(a, b), rank_ge(b, c)
    ensures rank_ge(a, c)
{
    if a.is_exact {
        if c.is_exact {
            assert(rank_ge(a, c));
        } else {
            assert(rank_ge(a, c));
        }
    } else if b.is_exact {
        assert(false);
    } else if c.is_exact {
        assert(false);
    } else {
        lemma_score_ge_trans(a.score, b.score, c.score);
    }
}

pub proof fn lemma_rank_ge_from_not_gt(a: CandidateRank, b: CandidateRank)
    requires !rank_gt(a, b)
    ensures rank_ge(b, a)
{
    lemma_rank_ge_total(a, b);
}

pub proof fn lemma_rank_ge_total(a: CandidateRank, b: CandidateRank)
    ensures rank_ge(a, b) || rank_ge(b, a)
{
    if a.is_exact || b.is_exact {
    } else {
        lemma_score_ge_total(a.score, b.score);
    }
}

pub proof fn lemma_rank_ge_weaker(a: CandidateRank, b: CandidateRank)
    requires !rank_ge(a, b)
    ensures rank_ge(b, a)
{
    if a.is_exact {
        assert(false);
    } else if b.is_exact {
        assert(rank_ge(b, a));
    } else {
        lemma_score_ge_total(a.score, b.score);
    }
}

pub proof fn lemma_rank_gt_trans(a: CandidateRank, b: CandidateRank, c: CandidateRank)
    requires rank_gt(a, b), rank_ge(b, c)
    ensures rank_gt(a, c)
{
    lemma_rank_ge_trans(a, b, c);
    if rank_eq(a, c) {
        // a == c and c >= b => a >= b; a > b contradicts rank_eq(a,b)? a >= c and c >= b gives a >= b; a > b and a == c => c > b, but b >= c => contradiction
        lemma_rank_ge_trans(c, b, a);
        if a.is_exact {
            assert(c.is_exact && b.is_exact);
            assert(rank_eq(a, b));
            assert(false);
        } else {
            assert(!c.is_exact && !b.is_exact);
            // score_eq a c and ge c b and ge b a => score_eq all
            assert(score_eq(a.score, b.score)) by {
                if a.score.literal_chars != b.score.literal_chars {
                    if a.score.literal_chars < b.score.literal_chars { assert(false); }
                    else { assert(false); }
                } else if a.score.placeholder_count != b.score.placeholder_count {
                    if a.score.placeholder_count > b.score.placeholder_count { assert(false); }
                    else { assert(false); }
                } else if a.score.typed_placeholder_count != b.score.typed_placeholder_count {
                    if a.score.typed_placeholder_count < b.score.typed_placeholder_count { assert(false); }
                    else { assert(false); }
                }
            };
            assert(false);
        }
    }
}

}

