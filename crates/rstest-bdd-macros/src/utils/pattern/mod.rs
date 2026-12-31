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

/// Infer a step pattern from a function identifier by replacing underscores with spaces.
///
/// # Examples
/// ```rust,ignore
/// use syn::parse_quote;
/// let ident: syn::Ident = parse_quote!(user_logs_in);
/// let pattern = infer_pattern(&ident);
/// assert_eq!(pattern.value(), "user logs in");
/// ```
pub(crate) fn infer_pattern(ident: &Ident) -> LitStr {
    // Strip raw identifier prefix if present to avoid `r#` in user-visible patterns.
    let mut name = ident.to_string();
    if let Some(stripped) = name.strip_prefix("r#") {
        name = stripped.to_owned();
    }
    let inferred = name.replace('_', " ");
    LitStr::new(&inferred, ident.span())
}

/// Strip a single leading underscore from a parameter name for matching.
///
/// This enables idiomatic Rust unused parameter marking: `_param` matches
/// placeholder `param`. Only one underscore is stripped (`__param` becomes
/// `_param`) to preserve Rust's double-underscore convention.
///
/// # Examples
/// ```rust,ignore
/// assert_eq!(normalize_param_name("_param"), "param");
/// assert_eq!(normalize_param_name("param"), "param");
/// assert_eq!(normalize_param_name("__param"), "_param");
/// ```
pub(crate) fn normalize_param_name(name: &str) -> &str { name.strip_prefix('_').unwrap_or(name) }

/// Check if an identifier matches a header after normalization.
///
/// Compares the identifier to the header, applying the same underscore-stripping
/// logic as [`normalize_param_name`]. If the ident starts with `_`, compares the
/// suffix to the header; otherwise compares directly.
///
/// # Examples
/// ```rust,ignore
/// use syn::parse_quote;
/// let ident: syn::Ident = parse_quote!(_param);
/// assert!(ident_matches_normalized(&ident, "param"));
/// ```
pub(crate) fn ident_matches_normalized(ident: &Ident, header: &str) -> bool {
    // Check for leading underscore and compare normalized form to header.
    // This still requires to_string(), but consolidates the logic for matching.
    let ident_str = ident.to_string();
    normalize_param_name(&ident_str) == header
}

#[cfg(test)]
mod characterization;
#[cfg(test)]
mod tests;
