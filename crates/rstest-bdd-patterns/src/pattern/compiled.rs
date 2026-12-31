//! Validated step-pattern projection and compiled regular expression.
//!
//! [`CompiledPattern`] is the single value a caller needs to answer every
//! question about a step pattern: its placeholder occurrences in source order,
//! the occurrence count, the distinct placeholder names, the specificity score
//! and the compiled regular expression. It is built from one lexing pass, so
//! consumers do not rescan the pattern to ask a second question.
//!
//! The regex engine (`regex`) is trusted for matching and compilation; this
//! module owns the emitted source string and the capture ordering.

use std::sync::Arc;

use regex::Regex;

use super::{
    compiler::build_regex_from_tokens,
    kernel::placeholder_indices,
    lexer::{Token, lex_pattern},
};
use crate::{PatternError, SpecificityScore};

/// One placeholder occurrence in a step pattern, in source order.
///
/// Duplicate names are preserved: `{x} and {x}` yields two occurrences, each
/// with its own byte span and optional hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderOccurrence {
    /// Placeholder identifier (e.g., `"value"` from `"{value:u32}"`).
    pub name: String,
    /// Optional type hint (e.g., `Some("u32")`).
    pub hint: Option<String>,
    /// Byte offset of the opening `{` in the original pattern.
    pub start: usize,
    /// Exclusive byte offset after the closing `}` in the original pattern.
    pub end: usize,
}

/// A validated step pattern with its projection and compiled regex.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::CompiledPattern;
///
/// let compiled = CompiledPattern::compile("I have {count:u32} and {count:u32}")
///     .expect("pattern should compile");
/// assert_eq!(
///     compiled.occurrence_count(),
///     2,
///     "two placeholder occurrences are projected"
/// );
/// assert_eq!(
///     compiled.distinct_names().collect::<Vec<_>>(),
///     vec!["count"],
///     "distinct names keep first-seen order"
/// );
/// assert!(
///     compiled.regex().is_match("I have 2 and 3"),
///     "the compiled regex matches the rendered step"
/// );
/// ```
#[derive(Debug, Clone)]
pub struct CompiledPattern {
    /// Placeholder occurrences in source order.
    occurrences: Vec<PlaceholderOccurrence>,
    /// Distinct placeholder names in first-seen order.
    distinct: Vec<String>,
    /// Specificity score computed from the same token stream.
    specificity: SpecificityScore,
    /// Compiled anchored regular expression.
    regex: Arc<Regex>,
}

/// Build the ordered occurrences and distinct names from lexed tokens.
///
/// The kernel's `placeholder_indices` selects the placeholder positions in
/// source order, so every occurrence (including duplicate names) is kept in
/// order; the distinct list is the first-seen order of those names.
fn project_occurrences(tokens: &[Token]) -> (Vec<PlaceholderOccurrence>, Vec<String>) {
    let flags: Vec<bool> = tokens
        .iter()
        .map(|token| matches!(token, Token::Placeholder { .. }))
        .collect();
    let indices = placeholder_indices(&flags);
    let mut occurrences = Vec::with_capacity(indices.len());
    let mut distinct: Vec<String> = Vec::new();
    for index in indices {
        let Some(Token::Placeholder {
            start,
            end,
            name,
            hint,
        }) = tokens.get(index)
        else {
            continue;
        };
        if !distinct.contains(name) {
            distinct.push(name.clone());
        }
        occurrences.push(PlaceholderOccurrence {
            name: name.clone(),
            hint: hint.clone(),
            start: *start,
            end: *end,
        });
    }
    (occurrences, distinct)
}

impl CompiledPattern {
    /// Validate a pattern, compute its projection, and compile its regex.
    ///
    /// # Errors
    ///
    /// Returns [`PatternError`] if the pattern contains invalid placeholder
    /// syntax, unbalanced braces, or a regular expression that fails to
    /// compile.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("Given {n:u32}").expect("pattern should compile");
    /// assert_eq!(
    ///     compiled.occurrence_count(),
    ///     1,
    ///     "one placeholder occurrence is projected"
    /// );
    /// ```
    pub fn compile(pattern: &str) -> Result<Self, PatternError> {
        let tokens = lex_pattern(pattern)?;
        let specificity = SpecificityScore::from_tokens(&tokens);
        let (occurrences, distinct) = project_occurrences(&tokens);
        let source = build_regex_from_tokens(pattern, tokens)?;
        let regex = Regex::new(&source)?;
        Ok(Self {
            occurrences,
            distinct,
            specificity,
            regex: Arc::new(regex),
        })
    }

    /// Return the placeholder occurrences in source order.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("{x} and {x}").expect("pattern compiles");
    /// let occurrences = compiled.occurrences();
    /// assert_eq!(
    ///     occurrences.len(),
    ///     2,
    ///     "both occurrences are kept in source order"
    /// );
    /// assert_eq!(
    ///     occurrences[0].name, "x",
    ///     "the first occurrence names the placeholder"
    /// );
    /// ```
    #[must_use]
    pub fn occurrences(&self) -> &[PlaceholderOccurrence] { &self.occurrences }

    /// Return the number of placeholder occurrences.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("{x} then {x}").expect("pattern compiles");
    /// assert_eq!(
    ///     compiled.occurrence_count(),
    ///     2,
    ///     "duplicate names count as two occurrences"
    /// );
    /// ```
    #[must_use]
    pub fn occurrence_count(&self) -> usize { self.occurrences.len() }

    /// Return the distinct placeholder names in first-seen order.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("{x} then {x} then {y}").expect("pattern compiles");
    /// assert_eq!(
    ///     compiled.distinct_names().collect::<Vec<_>>(),
    ///     vec!["x", "y"],
    ///     "distinct names keep first-seen order"
    /// );
    /// ```
    pub fn distinct_names(&self) -> impl Iterator<Item = &str> {
        self.distinct.iter().map(String::as_str)
    }

    /// Return the compiled regular expression.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("Given {n:u32}").expect("pattern compiles");
    /// assert!(
    ///     compiled.regex().is_match("Given 42"),
    ///     "the compiled regex matches the rendered step"
    /// );
    /// ```
    #[must_use]
    pub fn regex(&self) -> &Regex { &self.regex }

    /// Return the specificity score for this pattern.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::CompiledPattern;
    ///
    /// let compiled = CompiledPattern::compile("I have {count:u32} apples").expect("pattern compiles");
    /// let score = compiled.specificity();
    /// assert_eq!(
    ///     score.literal_chars, 14,
    ///     "literal characters exclude the placeholder"
    /// );
    /// assert_eq!(
    ///     score.placeholder_count, 1,
    ///     "one placeholder contributes to the score"
    /// );
    /// ```
    #[must_use]
    pub fn specificity(&self) -> SpecificityScore { self.specificity }
}

#[cfg(test)]
mod tests {
    //! Unit tests for the compiled pattern projection.

    use super::*;

    #[test]
    fn preserves_occurrence_order_and_multiplicity() {
        let compiled = CompiledPattern::compile("{x} then {y:string} then {x:u32}")
            .expect("pattern should compile");
        assert_eq!(
            compiled.occurrence_count(),
            3,
            "every occurrence keeps its own place in source order"
        );
        assert_eq!(
            compiled.distinct_names().collect::<Vec<_>>(),
            vec!["x", "y"],
            "distinct names keep first-seen order"
        );
        let occurrences = compiled.occurrences();
        assert_eq!(
            occurrences
                .iter()
                .map(|occurrence| (occurrence.name.as_str(), occurrence.hint.as_deref()))
                .collect::<Vec<_>>(),
            vec![("x", None), ("y", Some("string")), ("x", Some("u32"))],
            "duplicate names are preserved with their hints in source order"
        );
    }

    #[test]
    fn equal_distinct_sets_with_different_multiplicity_differ() {
        let once = CompiledPattern::compile("{x} {y}").expect("pattern compiles");
        let twice = CompiledPattern::compile("{x} {y} {x}").expect("pattern compiles");
        assert_eq!(
            once.distinct_names().collect::<Vec<_>>(),
            twice.distinct_names().collect::<Vec<_>>(),
            "both patterns have the same distinct name set"
        );
        assert_eq!(
            once.occurrence_count(),
            2,
            "the first pattern has two occurrences"
        );
        assert_eq!(
            twice.occurrence_count(),
            3,
            "the second pattern has three occurrences"
        );
    }

    #[test]
    fn rejects_unmatched_braces() {
        assert!(
            CompiledPattern::compile("broken}").is_err(),
            "an unmatched closing brace is rejected"
        );
        assert!(
            CompiledPattern::compile("broken {").is_err(),
            "an unmatched opening brace is rejected"
        );
    }

    #[test]
    fn reports_the_specificity_of_the_compiled_pattern() {
        let compiled =
            CompiledPattern::compile("I have {count:u32} apples").expect("pattern should compile");
        let score =
            SpecificityScore::calculate("I have {count:u32} apples").expect("pattern should score");
        assert_eq!(
            compiled.specificity(),
            score,
            "the compiled score matches the standalone calculation"
        );
        assert_ne!(
            score,
            SpecificityScore::default(),
            "a non-empty pattern has a non-default score"
        );
    }
}
