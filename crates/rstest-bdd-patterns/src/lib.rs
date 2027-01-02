//! Shared step-pattern lexing, placeholder projection and regex compilation.
//!
//! `CompiledPattern` is the single owner of step-pattern syntax for the
//! runtime, proc-macro and language-server crates: one lexing pass validates
//! placeholders and returns ordered occurrences, distinct names, specificity
//! and the compiled regex. The lower-level helpers stay public for callers
//! that only need a regex, a type pattern or Gherkin outline references.

pub mod binding;
mod capture;
mod errors;
mod hint;
mod keyword;
mod outline;
pub mod pattern;
mod specificity;
pub mod step_pattern;
mod sync;

pub use capture::extract_captured_values;
pub use errors::{PatternError, PlaceholderErrorInfo};
pub use hint::{get_type_pattern, requires_quote_stripping};
pub use keyword::{StepKeyword, StepKeywordParseError, UnsupportedStepType, resolve_step_type};
pub use outline::{OutlinePlaceholder, find_outline_placeholders};
pub use pattern::{CompiledPattern, PlaceholderOccurrence, build_regex_from_pattern};
pub use specificity::SpecificityScore;
pub use step_pattern::{Spelling, compare_key, infer_step_pattern, keys_match, spell_step_pattern};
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
    CompiledPattern::compile(pat).map(|compiled| compiled.regex().clone())
}
