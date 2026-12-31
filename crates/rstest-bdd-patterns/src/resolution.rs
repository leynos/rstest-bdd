//! Pure best-candidate resolution shared by runtime, macro validation and LSP.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CandidateRank {
    /// Whether the raw registered pattern equals the scenario step text.
    pub is_exact: bool,
    /// Specificity score for the candidate. Exact rows rank as one class and
    /// ignore this value for ordering.
    pub score: SpecificityScore,
}

impl CandidateRank {
    /// Build a rank row for a raw exact-text match.
    #[must_use]
    pub const fn exact(score: SpecificityScore) -> Self {
        Self {
            is_exact: true,
            score,
        }
    }

    /// Build a rank row for a pattern match that is not raw exact text.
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
    #[must_use]
    pub fn cmp_rank(&self, other: &Self) -> Ordering {
        match (self.is_exact, other.is_exact) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => self.score.cmp_score(&other.score),
        }
    }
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
/// assert_eq!(resolve_candidates(&[]), CandidateResolution::Missing);
/// let rows = [
///     CandidateRank::exact(Default::default()),
///     CandidateRank::exact(Default::default()),
/// ];
/// assert_eq!(
///     resolve_candidates(&rows),
///     CandidateResolution::Tied(vec![0, 1])
/// );
/// ```
#[must_use]
pub fn resolve_candidates(rows: &[CandidateRank]) -> CandidateResolution {
    let mut best: Option<CandidateRank> = None;
    let mut position = 0usize;

    while position < rows.len() {
        let Some(row) = rows.get(position) else {
            break;
        };
        match best {
            None => {
                best = Some(*row);
            }
            Some(current) => {
                if row.cmp_rank(&current) == Ordering::Greater {
                    best = Some(*row);
                }
            }
        }
        position += 1;
    }

    let Some(best) = best else {
        return CandidateResolution::Missing;
    };

    let mut indices = Vec::new();
    let mut scan = 0usize;
    while scan < rows.len() {
        let Some(row) = rows.get(scan) else {
            break;
        };
        if row.cmp_rank(&best) == Ordering::Equal {
            indices.push(scan);
        }
        scan += 1;
    }
    if indices.len() == 1 {
        if let Some(only) = indices.first() {
            return CandidateResolution::Unique(*only);
        }
        return CandidateResolution::Missing;
    }
    CandidateResolution::Tied(indices)
}
