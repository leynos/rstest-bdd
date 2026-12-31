//! Seeded negative control S4: the specificity order is reversed for regex rows.
//!
//! The proof modules are the real ones; only the seeded copy replaces
//! `resolution`.
//!
//! Eligibility (keyword and closed step-library scope) belongs to each
//! adapter. This module owns only the ranking decision over a slice of
//! eligible candidate ranks, one row per distinct definition identity: raw
//! exact pattern text wins first, then specificity score order, and tied
//! maxima retain every row index.
//!
//! # Examples
//!
//! ```
//! use rstest_bdd_patterns::{
//!     CandidateRank,
//!     CandidateResolution,
//!     SpecificityScore,
//!     resolve_candidates,
//! };
//!
//! let exact = CandidateRank::exact(SpecificityScore::default());
//! let generic = CandidateRank::regex(SpecificityScore {
//!     literal_chars: 1,
//!     placeholder_count: 0,
//!     typed_placeholder_count: 0,
//! });
//! assert_eq!(
//!     resolve_candidates(&[generic, exact]),
//!     CandidateResolution::Unique(1),
//! );
//! ```

use std::cmp::Ordering;

use crate::score::SpecificityScore;

/// Outcome of resolving eligible candidate identities.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidateResolution {
    /// No eligible candidate was supplied.
    Missing,
    /// Exactly one row has the maximal rank; the value is its row index.
    Unique(usize),
    /// Every row with the maximal rank, in input order.
    Tied(Vec<usize>),
}

/// One eligible candidate's ranking facts.
///
/// Rows map to caller identities by their position in the slice supplied to
/// [`resolve_candidates`]; the identity itself stays in the adapter.
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CandidateRank {
    /// Whether the raw registered pattern equals the scenario step text.
    pub is_exact: bool,
    /// Specificity score for the candidate. Exact rows rank as one class and
    /// ignore this value for ordering.
    pub score: SpecificityScore,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecOrd, SpecSub, int, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(verus_keep_ghost)]
verus! {

/// Verus-native twin of the shipped `CandidateResolution`.
///
/// `verus/harness_borrow`-style proof roots import this file with `#[path]`
/// and verify [`resolve_candidates`] directly. The bridge check
/// `scripts/check_verus_kernel_bridge.py` compares the twin against the
/// shipped definition.
#[verifier::allow(autoderive_clone_without_spec)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CandidateResolution {
    /// No eligible candidate was supplied.
    Missing,
    /// Exactly one row has the maximal rank; the value is its row index.
    Unique(usize),
    /// Every row with the maximal rank, in input order.
    Tied(Vec<usize>),
}

/// Verus-native twin of the shipped `CandidateRank`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CandidateRank {
    /// Whether the raw registered pattern equals the scenario step text.
    pub is_exact: bool,
    /// Specificity score for the candidate. Exact rows rank as one class and
    /// ignore this value for ordering.
    pub score: SpecificityScore,
}

}

impl CandidateRank {
    /// Build a rank row for a raw exact-text match.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::{CandidateRank, SpecificityScore};
    ///
    /// let row = CandidateRank::exact(SpecificityScore::default());
    /// assert!(
    ///     row.is_exact,
    ///     "the exact constructor must set the exact flag"
    /// );
    /// ```
    #[must_use]
    pub const fn exact(score: SpecificityScore) -> Self {
        Self {
            is_exact: true,
            score,
        }
    }

    /// Build a rank row for a pattern match that is not raw exact text.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::{CandidateRank, SpecificityScore};
    ///
    /// let row = CandidateRank::regex(SpecificityScore::default());
    /// assert!(
    ///     !row.is_exact,
    ///     "the regex constructor must clear the exact flag"
    /// );
    /// ```
    #[must_use]
    pub const fn regex(score: SpecificityScore) -> Self {
        Self {
            is_exact: false,
            score,
        }
    }

    /// Compare two candidate ranks for selection.
    ///
    /// The exact class is a single top class. Within the regex class, the
    /// shared [`SpecificityScore`] order applies.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::cmp::Ordering;
    ///
    /// use rstest_bdd_patterns::{CandidateRank, SpecificityScore};
    ///
    /// let exact = CandidateRank::exact(SpecificityScore::default());
    /// let regex = CandidateRank::regex(SpecificityScore {
    ///     literal_chars: 100,
    ///     placeholder_count: 0,
    ///     typed_placeholder_count: 0,
    /// });
    /// assert_eq!(
    ///     exact.cmp_rank(&regex),
    ///     Ordering::Greater,
    ///     "an exact candidate must outrank every regex candidate",
    /// );
    /// ```
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(result => ensures crate::spec::cmp_contract(*self, *other, result))
    )]
    #[must_use]
    pub fn cmp_rank(&self, other: &Self) -> Ordering {
        match (self.is_exact, other.is_exact) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            // FAULT S4: the specificity order is reversed for regex rows.
            (false, false) => match self.score.cmp_score(&other.score) {
                Ordering::Less => Ordering::Greater,
                Ordering::Greater => Ordering::Less,
                Ordering::Equal => Ordering::Equal,
            },
        }
    }
}

/// Find the first maximal candidate row.
///
/// The returned index names a maximal row and its rank reports whether it is
/// raw exact or regex-only. An empty slice has no candidate.
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(result => ensures match result {
        Some((idx, value)) => {
            let i = idx as int;
            0 <= i < rows@.len()
                && value == rows@[i]
                && crate::spec::all_below(rows@, value, rows@.len() as int)
                && crate::spec::is_maximal(rows@, i)
        },
        None => rows@.len() == 0,
    })
)]
fn best_candidate(rows: &[CandidateRank]) -> Option<(usize, CandidateRank)> {
    if rows.is_empty() {
        return None;
    }
    let mut position: usize = 1;
    let mut best_index: usize = 0;
    let mut best = rows[0];
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(best == rows@[0]);
        crate::fold_lemmas::lemma_all_below_zero(rows@, best);
        crate::fold_lemmas::lemma_all_below_one(rows@, best, 0);
    }
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(
            invariant
                position <= rows.len(),
                position >= 1,
                best_index < position,
                best == rows@[best_index as int],
                crate::spec::all_below(rows@, best, position as int),
            decreases rows.len() - position,
        )
    )]
    while position < rows.len() {
        #[expect(clippy::indexing_slicing, reason = "`position` is in bounds")]
        let row = rows[position];
        let order = row.cmp_rank(&best);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(row == rows@[position as int]);
            assert(order == Ordering::Greater <==> crate::spec::rank_gt(row, best));
            assert(order == Ordering::Equal <==> crate::spec::rank_eq(row, best));
        }
        match order {
            Ordering::Greater => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(crate::spec::rank_gt(row, best));
                    crate::fold_lemmas::lemma_all_below_stronger(
                        rows@, best, row, position as int,
                    );
                }
                best = row;
                best_index = position;
            }
            Ordering::Less | Ordering::Equal => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!crate::spec::rank_gt(row, best));
                    crate::fold_lemmas::lemma_all_below_weaker(
                        rows@, best, row, position as int,
                    );
                }
            }
        }
        position += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(position == rows.len());
        crate::fold_lemmas::lemma_best_complete(rows@, best, best_index as int);
    }
    Some((best_index, best))
}

/// Collect every row index equal to the maximal `best` rank, in input order.
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(result => ensures crate::spec::loop_inv(
        rows@, best, result@, rows@.len() as int,
    ))
)]
fn maximal_indices(rows: &[CandidateRank], best: CandidateRank) -> Vec<usize> {
    let mut indices = Vec::new();
    let mut scan: usize = 0;
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(
            invariant
                crate::spec::loop_inv(rows@, best, indices@, scan as int),
            decreases rows.len() - scan,
        )
    )]
    while scan < rows.len() {
        #[expect(clippy::indexing_slicing, reason = "`scan` is in bounds")]
        let row = rows[scan];
        let order = row.cmp_rank(&best);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(order == Ordering::Greater <==> crate::spec::rank_gt(row, best));
            assert(order == Ordering::Equal <==> crate::spec::rank_eq(row, best));
            assert(row == rows@[scan as int]);
        }
        match order {
            Ordering::Equal => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(crate::spec::rank_eq(row, best));
                    crate::order_lemmas::lemma_rank_eq_sym(row, best);
                    assert(crate::spec::rank_eq(best, rows@[scan as int]));
                    crate::fold_lemmas::lemma_push_extends(rows@, best, indices@, scan as int);
                }
                indices.push(scan);
            }
            Ordering::Less | Ordering::Greater => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(!crate::spec::rank_eq(row, best));
                    crate::order_lemmas::lemma_rank_eq_sym(row, best);
                    assert(!crate::spec::rank_eq(best, rows@[scan as int]));
                    crate::fold_lemmas::lemma_skip_extends(rows@, best, indices@, scan as int);
                }
            }
        }
        scan += 1;
    }
    indices
}

/// Select the unique maximal candidate or retain every tied maximal identity.
///
/// The comparison treats a raw exact candidate as strictly above every
/// regex-only candidate. Within the regex class, [`SpecificityScore`] ordering
/// applies. A single candidate has a unique maximum; equal maximal rows are
/// returned as tied in input order. Row indices are the caller's identity
/// positions.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::{CandidateRank, CandidateResolution, resolve_candidates};
///
/// assert_eq!(
///     resolve_candidates(&[]),
///     CandidateResolution::Missing,
///     "an empty row slice must resolve as missing",
/// );
/// let rows = [
///     CandidateRank::exact(Default::default()),
///     CandidateRank::exact(Default::default()),
/// ];
/// assert_eq!(
///     resolve_candidates(&rows),
///     CandidateResolution::Tied(vec![0, 1]),
///     "two exact rows must retain both identities as a tie",
/// );
/// ```
#[cfg_attr(
    verus_keep_ghost,
    verus_spec(result => ensures crate::spec::is_resolution_of(rows@, result))
)]
#[must_use]
pub fn resolve_candidates(rows: &[CandidateRank]) -> CandidateResolution {
    let Some((best_index, best)) = best_candidate(rows) else {
        return CandidateResolution::Missing;
    };
    let indices = maximal_indices(rows, best);
    if indices.len() == 1 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(rows.len() <= usize::MAX);
            crate::contract_lemmas::lemma_unique_contract(
                rows@, best, best_index as int, indices@,
            );
        }
        return CandidateResolution::Unique(best_index);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(indices.len() != 1);
        crate::fold_lemmas::lemma_max_indices_len(rows@, best, rows.len() as int);
        assert(indices@.len() <= rows.len() as int);
        assert(rows.len() <= usize::MAX);
        assert(rows.len() as int <= usize::MAX as int);
        assert(indices@.len() == indices.len() as int);
        assert(crate::spec::rank_eq(best, rows@[best_index as int]));
        crate::max_indices_lemmas::lemma_max_indices_complete(
            rows@, best, rows.len() as int, best_index as int,
        );
        assert(indices@.contains(best_index as usize));
        assert(indices@.len() >= 1);
        assert(indices.len() > 1);
        crate::contract_lemmas::lemma_tied_contract(rows@, best, best_index as int, indices);
    }
    CandidateResolution::Tied(indices)
}
