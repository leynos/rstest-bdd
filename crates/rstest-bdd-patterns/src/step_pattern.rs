//! Pure step-pattern spelling and name-comparison policy.
//!
//! Both the proc-macro crate and the language server must agree on two
//! decisions when they see the same Rust step definition:
//!
//! - whether an attribute's literal text is an explicit pattern or whether the pattern is inferred
//!   from the function's identifier; and
//! - how a Rust parameter name is compared with a step-pattern placeholder name.
//!
//! Keeping both rules here, free of `syn` and language-server types, gives the
//! frontends one production implementation. The policy stays deliberately
//! small and distinct from raw-identifier handling in inline diagnostics,
//! fixture-name normalization for generated scenario names, and the Gherkin
//! `<column>` outline matcher.

/// Result of resolving a step attribute's pattern spelling.
///
/// The variant records whether the pattern came from the attribute literal or
/// was inferred from the function identifier. The language server maps
/// [`Self::is_inferred`] onto its `pattern_inferred` flag, and the macro uses
/// the variant to decide whether to rebuild a literal at the identifier span.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::step_pattern::{Spelling, spell_step_pattern};
///
/// let inferred = spell_step_pattern("r#type_logs_in", None);
/// assert_eq!(
///     inferred,
///     Spelling::Inferred("type logs in".to_owned()),
///     "a missing literal infers from a raw identifier"
/// );
/// assert!(
///     inferred.is_inferred(),
///     "the inferred spelling reports inferred"
/// );
///
/// let explicit = spell_step_pattern("user_logs_in", Some("the user signs in"));
/// assert_eq!(
///     explicit,
///     Spelling::Explicit("the user signs in".to_owned()),
///     "an explicit literal is returned verbatim"
/// );
/// assert!(
///     !explicit.is_inferred(),
///     "the explicit spelling reports explicit"
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spelling {
    /// The pattern was derived from the function identifier.
    Inferred(String),
    /// The attribute supplied an explicit pattern literal, returned verbatim.
    Explicit(String),
}

impl Spelling {
    /// Return whether the pattern was inferred from the function identifier.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::step_pattern::Spelling;
    ///
    /// assert!(
    ///     Spelling::Inferred("a b".to_owned()).is_inferred(),
    ///     "the inferred variant reports inferred"
    /// );
    /// assert!(
    ///     !Spelling::Explicit(String::new()).is_inferred(),
    ///     "the explicit variant reports explicit"
    /// );
    /// ```
    #[must_use]
    pub const fn is_inferred(&self) -> bool { matches!(self, Self::Inferred(_)) }

    /// Borrow the resolved pattern text.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::step_pattern::Spelling;
    ///
    /// assert_eq!(
    ///     Spelling::Explicit("a".to_owned()).as_str(),
    ///     "a",
    ///     "as_str borrows the explicit pattern text"
    /// );
    /// ```
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Inferred(pattern) | Self::Explicit(pattern) => pattern,
        }
    }

    /// Consume the spelling and return the owned pattern text.
    ///
    /// # Examples
    ///
    /// ```
    /// use rstest_bdd_patterns::step_pattern::Spelling;
    ///
    /// assert_eq!(
    ///     Spelling::Inferred("a".to_owned()).into_string(),
    ///     "a",
    ///     "into_string returns the inferred pattern text"
    /// );
    /// ```
    #[must_use]
    pub fn into_string(self) -> String {
        match self {
            Self::Inferred(pattern) | Self::Explicit(pattern) => pattern,
        }
    }
}

/// Resolve a step attribute's pattern spelling from its identifier and literal.
///
/// `literal` is the decoded value of any string literal the attribute supplied,
/// or `None` when the attribute carried no literal at all. A missing literal, an
/// empty literal, and a non-empty whitespace-only literal all infer a pattern
/// from `ident`. An explicit empty literal (`Some("")`) stays explicit so a step
/// can intentionally register an empty pattern. Any other explicit text is
/// returned unchanged, including its surrounding whitespace.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::step_pattern::{Spelling, spell_step_pattern};
///
/// assert_eq!(
///     spell_step_pattern("user_logs_in", None),
///     Spelling::Inferred("user logs in".to_owned()),
///     "a missing literal infers from the identifier"
/// );
/// assert_eq!(
///     spell_step_pattern("user_logs_in", Some(" ")),
///     Spelling::Inferred("user logs in".to_owned()),
///     "a whitespace-only literal infers from the identifier"
/// );
/// assert_eq!(
///     spell_step_pattern("user_logs_in", Some("")),
///     Spelling::Explicit(String::new()),
///     "an explicit empty literal stays explicit"
/// );
/// assert_eq!(
///     spell_step_pattern("user_logs_in", Some("the user logs in")),
///     Spelling::Explicit("the user logs in".to_owned()),
///     "non-blank explicit text is preserved"
/// );
/// ```
#[must_use]
pub fn spell_step_pattern(ident: &str, literal: Option<&str>) -> Spelling {
    match literal {
        Some(text) if is_explicit_pattern(text) => Spelling::Explicit(text.to_owned()),
        _ => Spelling::Inferred(infer_step_pattern(ident)),
    }
}

/// Return whether a decoded literal is an explicit, non-inferable pattern.
///
/// An explicit empty string stays explicit; empty and whitespace-only literals
/// infer. A non-empty literal with any non-whitespace character is explicit.
pub(crate) fn is_explicit_pattern(text: &str) -> bool { text.is_empty() || !text.trim().is_empty() }

/// Infer a step pattern from a Rust function identifier.
///
/// One leading Rust raw-identifier prefix `r#` is removed, then every underscore
/// is replaced with a space. Leading, trailing, and consecutive underscores
/// therefore produce leading, trailing, and repeated spaces, and letter case is
/// preserved.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::step_pattern::infer_step_pattern;
///
/// assert_eq!(
///     infer_step_pattern("user_logs_in"),
///     "user logs in",
///     "underscores become spaces"
/// );
/// assert_eq!(
///     infer_step_pattern("r#type_logs_in"),
///     "type logs in",
///     "one raw-identifier prefix is removed"
/// );
/// assert_eq!(
///     infer_step_pattern("_leading"),
///     " leading",
///     "a leading underscore becomes a leading space"
/// );
/// ```
#[must_use]
pub fn infer_step_pattern(ident: &str) -> String {
    ident.strip_prefix("r#").unwrap_or(ident).replace('_', " ")
}

/// Return the comparison key for a parameter or placeholder name.
///
/// At most one leading underscore is removed, so idiomatic unused-parameter
/// syntax (`_param`) compares equal to `param`, while a double-underscore name
/// (`__param`) keeps its leading underscore and compares equal to `_param`.
/// Other underscores, spelling, and case are preserved.
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::step_pattern::compare_key;
///
/// assert_eq!(compare_key("param"), "param", "no underscore is removed");
/// assert_eq!(
///     compare_key("_param"),
///     "param",
///     "one leading underscore is removed"
/// );
/// assert_eq!(
///     compare_key("__param"),
///     "_param",
///     "a double underscore keeps one underscore"
/// );
/// assert_eq!(compare_key("_"), "", "a lone underscore becomes empty");
/// ```
#[must_use]
pub fn compare_key(name: &str) -> &str { name.strip_prefix('_').unwrap_or(name) }

/// Return whether two names compare equal under [`compare_key`].
///
/// # Examples
///
/// ```
/// use rstest_bdd_patterns::step_pattern::keys_match;
///
/// assert!(
///     keys_match("_param", "param"),
///     "one leading underscore compares equal"
/// );
/// assert!(
///     !keys_match("__param", "param"),
///     "a double underscore does not match a plain name"
/// );
/// assert!(
///     !keys_match("__param", "_param"),
///     "a double underscore does not match a single-underscore name"
/// );
/// assert!(
///     keys_match("__param", "__param"),
///     "identical double-underscore names match"
/// );
/// ```
#[must_use]
pub fn keys_match(left: &str, right: &str) -> bool { compare_key(left) == compare_key(right) }

#[cfg(test)]
mod tests {
    //! Unit and property tests for the shared spelling and comparison policy.

    use proptest::prelude::*;

    use super::*;

    #[rstest::rstest]
    #[case::missing(None, Spelling::Inferred("user logs in".to_owned()))]
    #[case::empty(Some(""), Spelling::Explicit(String::new()))]
    #[case::ascii_space(Some(" "), Spelling::Inferred("user logs in".to_owned()))]
    #[case::tabs(Some("\t"), Spelling::Inferred("user logs in".to_owned()))]
    #[case::unicode_space(
        Some("\u{2003}"),
        Spelling::Inferred("user logs in".to_owned()),
    )]
    #[case::explicit(Some("the user logs in"), Spelling::Explicit("the user logs in".to_owned()))]
    #[case::explicit_surrounded(
        Some(" the user logs in "),
        Spelling::Explicit(" the user logs in ".to_owned()),
    )]
    fn spelling_policy_follows_decision_table(
        #[case] literal: Option<&str>,
        #[case] expected: Spelling,
    ) {
        assert_eq!(
            spell_step_pattern("user_logs_in", literal),
            expected,
            "spelling policy for {literal:?} should match the decision table"
        );
    }

    #[rstest::rstest]
    #[case("param", "param")]
    #[case("_param", "param")]
    #[case("__param", "_param")]
    #[case("___param", "__param")]
    #[case("_", "")]
    #[case("__", "_")]
    fn compare_key_table(#[case] input: &str, #[case] expected: &str) {
        assert_eq!(
            compare_key(input),
            expected,
            "comparison key for {input:?} should strip at most one underscore"
        );
    }

    #[rstest::rstest]
    #[case("param", "param", true)]
    #[case("_param", "param", true)]
    #[case("param", "_param", true)]
    #[case("__param", "param", false)]
    #[case("__param", "_param", false)]
    #[case("__param", "__param", true)]
    #[case("_param", "_param", true)]
    fn keys_match_table(#[case] left: &str, #[case] right: &str, #[case] expected: bool) {
        assert_eq!(
            keys_match(left, right),
            expected,
            "keys_match({left:?}, {right:?}) should match the table"
        );
    }

    proptest! {
        #[test]
        fn inference_strips_one_raw_prefix_only(
            ident in "[a-z][a-z0-9_]{0,16}",
        ) {
            let inferred = infer_step_pattern(&ident);
            prop_assert!(
                !inferred.contains('#'),
                "inferred pattern retains `#`: {:?}",
                inferred
            );
            prop_assert!(
                !inferred.contains('_'),
                "inferred pattern retains `_`: {:?}",
                inferred
            );
            let raw = format!("r#{ident}");
            prop_assert_eq!(
                infer_step_pattern(&raw),
                inferred,
                "a single raw prefix is stripped"
            );
        }

        #[test]
        fn comparison_key_strips_at_most_one_leading_underscore(
            underscores in 0usize..=4,
            base in "[A-Za-z][A-Za-z0-9_]{0,10}",
        ) {
            let name = format!("{}{base}", "_".repeat(underscores));
            let expected = format!("{}{base}", "_".repeat(underscores.saturating_sub(1)));
            prop_assert_eq!(
                compare_key(&name),
                expected,
                "comparison key for {:?}",
                name
            );
        }

        #[test]
        fn explicit_non_empty_non_whitespace_is_never_inferred(
            text in "[^\\s][^\\n]{0,20}",
        ) {
            let result = spell_step_pattern("some_fn_name", Some(&text));
            prop_assert!(
                matches!(result, Spelling::Explicit(ref value) if value == &text),
                "explicit text must be returned unchanged: {:?}",
                result
            );
        }
    }
}
