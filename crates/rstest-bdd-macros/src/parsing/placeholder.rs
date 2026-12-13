//! Placeholder substitution for Scenario Outline step text.
//!
//! This module provides utilities for substituting `<placeholder>` tokens in
//! Gherkin step text with values from an Examples table row. This enables the
//! cucumber-rs-style parameterization where `Given I have <count> items` with
//! an Examples row `| count | = | 5 |` becomes `Given I have 5 items`.
//!
//! Only a token that names a declared Examples column is a placeholder. Any
//! other angle-bracket text, such as XML or a generic type, is literal and is
//! left untouched, matching the Cucumber pickle compiler.

use std::sync::LazyLock;

use regex::Regex;

/// Regex pattern matching text shaped like a `<placeholder>` token.
///
/// Captures the name without the angle brackets, including spaces and
/// punctuation commonly used in Gherkin Examples headers. A match says only
/// that the text *could* hold a placeholder; whether it does depends on the
/// declared Examples columns, which [`substitute_placeholders`] consults.
static PLACEHOLDER_RE: LazyLock<Regex> = LazyLock::new(|| {
    // Safe: The regex pattern is a compile-time constant and is valid.
    let Ok(regex) = Regex::new(r"<([^>\s][^>]*)>") else {
        unreachable!("placeholder regex is valid");
    };
    regex
});

/// Substitutes `<placeholder>` tokens in text with values from an Examples row.
///
/// A token is a placeholder only when the text between `<` and the next `>`
/// is exactly a declared column header; it is then replaced by that column's
/// value in `row`. Every other `<...>` sequence is literal text and is copied
/// unchanged, so markup such as `<message>` survives when no `message` column
/// exists. The text is scanned once, left to right, and inserted values are
/// never rescanned: a value that itself looks like a placeholder (for example
/// a cell holding `<b>`) reaches the step verbatim.
///
/// # Arguments
///
/// * `text` - The text containing placeholders to substitute
/// * `headers` - Column headers from the Examples table
/// * `row` - Values for the current row, aligned with headers
///
/// # Returns
///
/// The text with every declared placeholder substituted.
///
/// # Panics
///
/// Panics when `row` is shorter than `headers`; the outline parser guarantees
/// they are aligned, so a mismatch is a parsing bug.
///
/// # Examples
///
/// ```ignore
/// let text = "<note>I have <count> <item></note>";
/// let headers = vec!["count".to_string(), "item".to_string()];
/// let row = vec!["5".to_string(), "<count>".to_string()];
/// assert_eq!(
///     substitute_placeholders(text, &headers, &row),
///     "<note>I have 5 <count></note>",
///     "declared columns are substituted once; other markup is literal",
/// );
/// ```
pub fn substitute_placeholders(text: &str, headers: &[String], row: &[String]) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(open) = rest.find('<') {
        let (literal, candidate) = rest.split_at(open);
        result.push_str(literal);
        if let Some((value, token_len)) = declared_placeholder_at(candidate, headers, row) {
            result.push_str(value);
            rest = candidate.get(token_len..).unwrap_or_default();
        } else {
            // Not a declared placeholder: keep the bracket and resume just
            // after it, so a later `<` in the same span is still considered.
            result.push('<');
            rest = candidate.get(1..).unwrap_or_default();
        }
    }

    result.push_str(rest);
    result
}

/// Resolves a declared placeholder token at the start of `candidate`.
///
/// `candidate` must begin with `<`. Returns the row value for the named
/// column and the byte length of the whole `<name>` token, or `None` when the
/// text up to the next `>` does not name a declared column.
///
/// Scope: private to this module and called only by
/// [`substitute_placeholders`], which owns the single-pass scan.
fn declared_placeholder_at<'a>(
    candidate: &str,
    headers: &[String],
    row: &'a [String],
) -> Option<(&'a str, usize)> {
    let after_open = candidate.strip_prefix('<')?;
    let close = after_open.find('>')?;
    let name = after_open.get(..close)?;
    if !is_placeholder_name(name) {
        return None;
    }
    let index = headers.iter().position(|header| header == name)?;

    // Invariant: headers and row must have equal length; panic if violated.
    let Some(value) = row.get(index) else {
        panic!("row length must match headers length; this indicates a parsing bug");
    };
    // The token spans both brackets and the name between them.
    Some((value, name.len() + 2))
}

/// Returns whether `name` has the shape of a placeholder name.
///
/// A name is non-empty and does not begin with whitespace, so `<>` and
/// `< count>` stay literal even if an Examples header is empty or padded.
fn is_placeholder_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| !first.is_whitespace())
}

/// Checks if a text contains any placeholder-shaped tokens.
///
/// Returns `true` if the text contains at least one `<placeholder>` pattern.
/// This is a superset of the tokens [`substitute_placeholders`] replaces: it
/// does not know the declared columns, so it also reports literal markup.
pub fn contains_placeholders(text: &str) -> bool { PLACEHOLDER_RE.is_match(text) }

/// Extracts all placeholder-shaped names from a text.
///
/// Returns a vector of names (without angle brackets) found in the text,
/// preserving the order of first occurrence.
#[cfg(test)]
fn extract_placeholder_names(text: &str) -> Vec<String> {
    PLACEHOLDER_RE
        .captures_iter(text)
        .map(|cap| cap[1].to_string())
        .collect()
}

#[cfg(test)]
#[path = "placeholder/tests.rs"]
mod tests;
