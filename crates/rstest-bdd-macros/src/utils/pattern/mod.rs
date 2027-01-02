//! Pattern utilities for compile-time analysis.
//!
//! Provides the placeholder projection used by the macro to distinguish
//! fixtures from step arguments. Lexing, brace validation, placeholder
//! metadata and regex construction all belong to `rstest-bdd-patterns`; this
//! module only adapts the shared [`CompiledPattern`] into the names and hints
//! the macro's wrapper configuration needs.
//!
//! Also provides name normalization for underscore-prefixed parameters, enabling
//! `_param` to match placeholder `param` for idiomatic unused parameter marking.

use std::collections::HashSet;

use rstest_bdd_patterns::CompiledPattern;
use syn::{Ident, LitStr, Result};

/// Information about a single placeholder extracted from a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceholderInfo {
    /// The placeholder name (e.g., `args` from `{args:string}`).
    pub name: String,
    /// The optional type hint (e.g., `string` from `{args:string}`).
    pub hint: Option<String>,
}

/// Ordered and deduplicated placeholder information extracted from a pattern.
pub(crate) struct PlaceholderSummary {
    /// Placeholder info in textual order (duplicates preserved).
    pub ordered: Vec<PlaceholderInfo>,
    /// Unique placeholder names used for parameter classification.
    pub unique: HashSet<String>,
}

impl From<CompiledPattern> for PlaceholderSummary {
    fn from(compiled: CompiledPattern) -> Self {
        let ordered = compiled
            .occurrences()
            .iter()
            .map(|occurrence| PlaceholderInfo {
                name: occurrence.name.clone(),
                hint: occurrence.hint.clone(),
            })
            .collect();
        let unique = compiled.distinct_names().map(str::to_owned).collect();
        Self { ordered, unique }
    }
}

/// Extract placeholder identifiers from a pattern string.
///
/// Delegates lexing and validation to the shared `rstest-bdd-patterns`
/// compiler so the macro, runtime and language server agree on what a valid
/// step pattern is. The returned summary keeps placeholder occurrences in
/// textual order (duplicates preserved) alongside the set of unique names.
///
/// # Errors
/// Returns a [`syn::Error`] when the pattern is rejected by the shared
/// compiler, carrying the compiler's message (including the byte position of
/// the offending syntax).
pub(crate) fn placeholder_names(pattern: &str) -> Result<PlaceholderSummary> {
    CompiledPattern::compile(pattern)
        .map(PlaceholderSummary::from)
        .map_err(|err| syn::Error::new(proc_macro2::Span::call_site(), err.to_string()))
}

/// Build an inferred pattern literal carrying the identifier's source span.
///
/// Thin adapter over [`rstest_bdd_patterns::step_pattern::infer_step_pattern`]:
/// the shared crate owns the spelling policy (strip one `r#`, then map every
/// underscore to a space), while this adapter only attaches the identifier span
/// so compile errors point at the function name.
///
/// # Examples
/// ```rust,ignore
/// use syn::parse_quote;
/// let ident: syn::Ident = parse_quote!(user_logs_in);
/// let pattern = infer_pattern_literal(&ident);
/// assert_eq!(pattern.value(), "user logs in");
/// ```
pub(crate) fn infer_pattern_literal(ident: &Ident) -> LitStr {
    let inferred = rstest_bdd_patterns::step_pattern::infer_step_pattern(&ident.to_string());
    LitStr::new(&inferred, ident.span())
}

/// Return the comparison key for a parameter or placeholder name.
///
/// Thin re-export of [`rstest_bdd_patterns::step_pattern::compare_key`]: the
/// shared crate owns the single-leading-underscore rule, and the macro crate
/// borrows it so fixture, header, harness and placeholder comparisons agree.
///
/// # Examples
/// ```rust,ignore
/// assert_eq!(compare_key("_param"), "param");
/// assert_eq!(compare_key("param"), "param");
/// assert_eq!(compare_key("__param"), "_param");
/// ```
pub(crate) use rstest_bdd_patterns::step_pattern::compare_key;

/// Check if an identifier matches a header after normalization.
///
/// Compares the identifier to the header using the shared comparison key. If
/// the ident starts with `_`, compares the suffix to the header; otherwise
/// compares directly.
///
/// # Examples
/// ```rust,ignore
/// use syn::parse_quote;
/// let ident: syn::Ident = parse_quote!(_param);
/// assert!(ident_matches_normalized(&ident, "param"));
/// ```
pub(crate) fn ident_matches_normalized(ident: &Ident, header: &str) -> bool {
    let ident_str = ident.to_string();
    compare_key(&ident_str) == header
}

#[cfg(test)]
mod characterization;
#[cfg(test)]
mod tests;
