//! Shared step-pattern parsing utilities for rstest-bdd.
//!
//! The crate exposes placeholder parsing helpers reused by both the runtime
//! and proc-macro crates so they can share validation logic without duplicating
//! the regex construction code paths.

mod capture;
pub mod docstring;
mod errors;
mod hint;
mod keyword;
mod outline;
pub mod pattern;
mod resolution;
#[cfg(test)]
mod resolution_props;
#[cfg(test)]
mod resolution_rank_props;
#[cfg(test)]
mod resolution_tests;
mod score;
pub mod source;
mod specificity;
mod sync;

pub use capture::extract_captured_values;
pub use errors::{PatternError, PlaceholderErrorInfo};
pub use hint::{get_type_pattern, requires_quote_stripping};
pub use keyword::{StepKeyword, StepKeywordParseError, UnsupportedStepType, resolve_step_type};
pub use outline::{OutlinePlaceholder, find_outline_placeholders};
pub use pattern::build_regex_from_pattern;
pub use resolution::{CandidateRank, CandidateResolution, resolve_candidates};
pub use score::SpecificityScore;
pub use sync::{MutexExt, RwLockExt, recover_poison};

/// Build and compile a `Regex` from a step pattern.
///
/// # Errors
/// Returns [`PatternError`] if the pattern translation or regex compilation fails.
///
/// # Examples
/// ```
/// use rstest_bdd_patterns::compile_regex_from_pattern;
/// let regex = compile_regex_from_pattern("Given {n:u32}").unwrap();
/// assert!(regex.is_match("Given 42"));
/// ```
pub fn compile_regex_from_pattern(pat: &str) -> Result<regex::Regex, PatternError> {
    let src = build_regex_from_pattern(pat)?;
    regex::Regex::new(&src).map_err(PatternError::from)
}
