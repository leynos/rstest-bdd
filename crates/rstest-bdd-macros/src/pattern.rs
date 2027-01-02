//! Compile-time pattern helpers shared across the macros crate.

#[cfg(feature = "compile-time-validation")]
mod validation {
    //! Lazily compiled step patterns used for compile-time validation.

    use std::sync::OnceLock;

    use proc_macro_error3::abort;
    use proc_macro2::Span;
    use regex::Regex;
    use rstest_bdd_patterns::{SpecificityScore, build_regex_from_pattern};

    /// A lazily compiled pattern used by compile-time macro validation.
    pub(crate) struct MacroPattern {
        /// The source pattern supplied by the macro author.
        text: &'static str,
        /// The compiled regular expression, initialized on first use.
        regex: OnceLock<Regex>,
        /// The specificity score, initialized on first use.
        specificity: OnceLock<Result<SpecificityScore, String>>,
    }

    /// Abort macro expansion with a diagnostic for an invalid pattern.
    fn abort_invalid_pattern(span: Span, pattern: &str, err: impl std::fmt::Display) -> ! {
        abort!(
            span,
            "rstest-bdd-macros: invalid step pattern `{}`: {}",
            pattern,
            err
        )
    }

    impl MacroPattern {
        /// Create a pattern that will compile its regular expression lazily.
        pub(crate) const fn new(value: &'static str) -> Self {
            Self {
                text: value,
                regex: OnceLock::new(),
                specificity: OnceLock::new(),
            }
        }

        /// Return the original pattern source.
        pub(crate) const fn as_str(&self) -> &'static str { self.text }

        /// Return the compiled regular expression, reporting invalid syntax at `span`.
        pub(crate) fn regex(&self, span: Span) -> &Regex {
            self.regex.get_or_init(|| {
                let source = build_regex_from_pattern(self.text)
                    .unwrap_or_else(|err| abort_invalid_pattern(span, self.text, err));

                Regex::new(&source)
                    .unwrap_or_else(|err| abort_invalid_pattern(span, self.text, err))
            })
        }

        /// Test whether `text` matches this pattern without capturing values.
        pub(crate) fn matches(&self, span: Span, text: &str) -> bool {
            self.regex(span).is_match(text)
        }

        /// Calculate and cache the specificity score.
        ///
        /// A scoring-only failure is recorded and logged at the selection
        /// boundary so the pattern keeps the default score instead of turning
        /// an otherwise matching step into a missing one.
        pub(crate) fn specificity(&self) -> Result<SpecificityScore, String> {
            let cached = self.specificity.get_or_init(|| {
                SpecificityScore::calculate(self.text).map_err(|err| err.to_string())
            });
            match cached {
                Ok(score) => Ok(*score),
                Err(message) => Err(message.clone()),
            }
        }
    }

    impl From<&'static str> for MacroPattern {
        fn from(value: &'static str) -> Self { Self::new(value) }
    }

    #[cfg(test)]
    mod tests {
        //! Unit tests for compile-time pattern helpers.

        use proc_macro2::Span;

        use super::MacroPattern;

        #[test]
        fn compiles_pattern_once() {
            let pattern = MacroPattern::new("a literal step");
            let span = Span::call_site();
            let first = pattern.regex(span);
            let second = pattern.regex(span);
            assert!(std::ptr::eq(first, second));
        }

        #[test]
        fn matches_step_text_without_captures() {
            let pattern = MacroPattern::new("I have {count:u32}");
            let span = Span::call_site();
            assert!(
                pattern.matches(span, "I have 3"),
                "typed pattern must match"
            );
            assert!(
                !pattern.matches(span, "I have many"),
                "pattern must not match non-numeric text"
            );
        }

        #[test]
        fn caches_specificity_score() {
            let pattern = MacroPattern::new("I have {count:u32} apples");
            let first = pattern.specificity().expect("typed pattern should score");
            let second = pattern.specificity().expect("typed pattern should score");
            assert_eq!(first, second, "specificity must be cached and stable");
        }
    }
}

#[cfg(feature = "compile-time-validation")]
pub(crate) use validation::MacroPattern;
