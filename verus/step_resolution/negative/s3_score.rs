//! Seeded negative control S3: the typed-placeholder tie-break is inverted.
//!
//! The score type lives in a small, dependency-free module so the runtime,
//! macro validation, language server and Verus proof root share one ordering
//! implementation. Pattern syntax analysis stays in `specificity`.

use std::cmp::Ordering;

/// Specificity score for a step pattern.
///
/// Used to rank patterns when multiple match the same step text. Higher scores
/// indicate more specific patterns that should take precedence.
///
/// # Ordering
///
/// Patterns are compared by:
/// 1. More literal characters → more specific
/// 2. Fewer placeholders → more specific
/// 3. More typed placeholders → more specific (tiebreaker)
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::SpecificityScore;
///
/// let specific =
///     SpecificityScore::calculate("the output is foo").expect("valid specific pattern");
/// let generic =
///     SpecificityScore::calculate("the output is {value}").expect("valid generic pattern");
/// assert!(
///     specific > generic,
///     "a literal pattern must outrank a generic placeholder pattern"
/// );
/// ```
#[cfg(not(verus_keep_ghost))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct SpecificityScore {
    /// Total number of literal characters in the pattern.
    pub literal_chars: usize,
    /// Number of placeholder tokens in the pattern.
    pub placeholder_count: usize,
    /// Number of placeholders with type hints (e.g., `{n:u32}`).
    pub typed_placeholder_count: usize,
}

#[cfg(verus_keep_ghost)]
use vstd::prelude::{verus, verus_spec};

#[cfg(verus_keep_ghost)]
verus! {

/// Verus-native twin of the shipped `SpecificityScore`.
///
/// The bridge check `scripts/check_verus_kernel_bridge.py` compares the two
/// declarations so the shipped fields and derives cannot drift from the proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpecificityScore {
    /// Total number of literal characters in the pattern.
    pub literal_chars: usize,
    /// Number of placeholder tokens in the pattern.
    pub placeholder_count: usize,
    /// Number of placeholders with type hints (e.g., `{n:u32}`).
    pub typed_placeholder_count: usize,
}

}

impl SpecificityScore {
    /// Compare two scores using the selection order.
    ///
    /// This explicit comparison states the documented order in one place; the
    /// [`Ord`] implementation and the candidate-resolution fold both delegate
    /// here so they cannot drift.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::cmp::Ordering;
    ///
    /// use rstest_bdd_patterns::SpecificityScore;
    ///
    /// let literal = SpecificityScore {
    ///     literal_chars: 5,
    ///     placeholder_count: 0,
    ///     typed_placeholder_count: 0,
    /// };
    /// let placeholder = SpecificityScore {
    ///     literal_chars: 4,
    ///     placeholder_count: 1,
    ///     typed_placeholder_count: 0,
    /// };
    /// assert_eq!(
    ///     literal.cmp_score(&placeholder),
    ///     Ordering::Greater,
    ///     "a pattern with more literal characters must compare greater"
    /// );
    /// ```
    #[cfg_attr(
        verus_keep_ghost,
        verus_spec(result => ensures result == crate::spec::score_cmp(*self, *other))
    )]
    #[must_use]
    pub fn cmp_score(&self, other: &Self) -> Ordering {
        if self.literal_chars < other.literal_chars {
            return Ordering::Less;
        }
        if self.literal_chars > other.literal_chars {
            return Ordering::Greater;
        }
        if self.placeholder_count > other.placeholder_count {
            return Ordering::Less;
        }
        if self.placeholder_count < other.placeholder_count {
            return Ordering::Greater;
        }
        if self.typed_placeholder_count < other.typed_placeholder_count {
            return Ordering::Less;
        }
        // FAULT S3: more typed placeholders now ranks lower.
        if self.typed_placeholder_count > other.typed_placeholder_count {
            return Ordering::Less;
        }
        Ordering::Equal
    }
}

impl Ord for SpecificityScore {
    fn cmp(&self, other: &Self) -> Ordering { self.cmp_score(other) }
}

impl PartialOrd for SpecificityScore {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}
