//! Pattern placeholder evidence for binding decisions.
//!
//! [`PatternBinding`] wraps the shared [`CompiledPattern`] projection so the
//! binding derivation can look up placeholders without re-lexing the pattern.
//! Placeholder names keep their spelling; the shared single-leading-underscore
//! comparison key is applied to the *parameter* side only, so `{_value}` stays
//! distinct from `{value}` while `_value` and `value` both request `value`.

use crate::{CompiledPattern, PatternError};

/// One placeholder occurrence as carried by a [`PatternBinding`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPlaceholder {
    /// The placeholder name as written in the pattern.
    name: String,
    /// The optional type hint.
    hint: Option<String>,
}

impl BoundPlaceholder {
    /// The placeholder name.
    #[must_use]
    pub fn name(&self) -> &str { &self.name }

    /// The optional type hint.
    #[must_use]
    pub fn hint(&self) -> Option<&str> { self.hint.as_deref() }
}

/// One distinct placeholder name, as first written in the pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct KeyedPlaceholder {
    /// The literal placeholder name, never rewritten.
    pub(super) key: String,
}

/// The placeholder evidence a binding decision runs against.
///
/// Built once from a [`CompiledPattern`], it holds the ordered occurrences
/// (with multiplicity preserved) and the distinct literal names so a
/// repeated name is claimed once while `{_value}` stays distinct from
/// `{value}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternBinding {
    /// Placeholder occurrences in source order.
    occurrences: Vec<BoundPlaceholder>,
    /// Distinct placeholders in first-seen order.
    keyed: Vec<KeyedPlaceholder>,
}

impl PatternBinding {
    /// Build the binding view from the shared projection.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::{CompiledPattern, binding::PatternBinding};
    /// let compiled = CompiledPattern::compile("{count} and {count}").expect("valid");
    /// let binding = PatternBinding::from_compiled(&compiled);
    /// assert_eq!(binding.occurrence_count(), 2, "both occurrences are kept");
    /// assert_eq!(
    ///     binding.distinct_names(),
    ///     ["count"],
    ///     "a repeated placeholder name is listed once"
    /// );
    /// ```
    #[must_use]
    pub fn from_compiled(compiled: &CompiledPattern) -> Self {
        let occurrences: Vec<BoundPlaceholder> = compiled
            .occurrences()
            .iter()
            .map(|occ| BoundPlaceholder {
                name: occ.name.clone(),
                hint: occ.hint.clone(),
            })
            .collect();
        let keyed = compiled
            .distinct_names()
            .map(|name| KeyedPlaceholder {
                key: name.to_owned(),
            })
            .collect();
        Self { occurrences, keyed }
    }

    /// Compile a pattern and build its binding view in one step.
    ///
    /// # Errors
    ///
    /// Returns [`PatternError`] when the pattern does not compile; callers
    /// treat an uncompilable pattern as incomplete evidence.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::binding::PatternBinding;
    /// let binding = PatternBinding::from_pattern("hello {name}").expect("valid pattern");
    /// assert_eq!(
    ///     binding.occurrence_count(),
    ///     1,
    ///     "the pattern carries one placeholder occurrence"
    /// );
    /// ```
    pub fn from_pattern(pattern: &str) -> Result<Self, PatternError> {
        CompiledPattern::compile(pattern).map(|compiled| Self::from_compiled(&compiled))
    }

    /// Placeholder occurrences in source order.
    #[must_use]
    pub fn occurrences(&self) -> &[BoundPlaceholder] { &self.occurrences }

    /// Distinct literal placeholder names in first-seen order.
    #[must_use]
    pub fn distinct_names(&self) -> Vec<&str> {
        self.keyed.iter().map(|entry| entry.key.as_str()).collect()
    }

    /// The number of placeholder occurrences.
    #[must_use]
    pub fn occurrence_count(&self) -> usize { self.occurrences.len() }

    /// Look up the distinct placeholder matching a parameter's binding key.
    ///
    /// The parameter key has already had at most one leading underscore
    /// removed; placeholder names are matched verbatim, so `{_value}` and
    /// `{value}` stay distinct placeholders.
    pub(super) fn find(&self, key: &str) -> Option<&KeyedPlaceholder> {
        self.keyed.iter().find(|entry| entry.key == key)
    }

    /// Whether a distinct placeholder is literally named `name`.
    ///
    /// The macro's signature classifier checks the literal identifier against
    /// the placeholder set before recognizing reserved Gherkin arguments.
    pub(super) fn contains_literal(&self, name: &str) -> bool {
        self.keyed.iter().any(|entry| entry.key == name)
    }

    /// Every distinct placeholder key, in first-seen order.
    pub(super) fn keys(&self) -> impl Iterator<Item = &str> {
        self.keyed.iter().map(|entry| entry.key.as_str())
    }
}
