//! Test-only reference implementation of the retired macro byte scanner.
//!
//! This is the legacy scanner kept solely to characterize how the macro parser
//! and the shared `rstest-bdd-patterns` lexer differed before migration. It
//! must never be called from production code.

use std::collections::HashSet;

use syn::Result;

/// Information about a single placeholder extracted from a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LegacyPlaceholderInfo {
    /// The placeholder name (e.g., `args` from `{args:string}`).
    pub name: String,
    /// The optional type hint (e.g., `string` from `{args:string}`).
    pub hint: Option<String>,
}

/// Ordered and deduplicated placeholder information extracted from a pattern.
pub(super) struct LegacyPlaceholderSummary {
    /// Placeholder info in textual order (duplicates preserved).
    pub ordered: Vec<LegacyPlaceholderInfo>,
    /// Unique placeholder names used for parameter classification.
    pub unique: HashSet<String>,
}

/// Extract placeholder identifiers from a pattern string.
///
/// The function scans the pattern for segments of the form `{name}` or
/// `{name:type}` and returns the set of placeholder names. Escaped braces and
/// doubled braces are treated as literals.
///
/// # Errors
/// Returns a [`syn::Error`] when the pattern contains unbalanced or stray
/// braces.
pub(super) fn legacy_placeholder_names(pattern: &str) -> Result<LegacyPlaceholderSummary> {
    let bytes = pattern.as_bytes();
    let mut names = HashSet::new();
    let mut ordered = Vec::new();
    let mut i = 0;

    while let Some(&b) = bytes.get(i) {
        match b {
            b'\\' => i = i.saturating_add(2),
            b'{' => {
                if bytes.get(i + 1) == Some(&b'{') {
                    i += 2;
                    continue;
                }

                let (info, next) = legacy_parse_placeholder(bytes, i)?;
                let _ = names.insert(info.name.clone());
                ordered.push(info);
                i = next;
            }
            b'}' => {
                if bytes.get(i + 1) == Some(&b'}') {
                    i += 2;
                    continue;
                }
                return Err(syn::Error::new(
                    proc_macro2::Span::call_site(),
                    "unmatched '}' in step pattern",
                ));
            }
            _ => i += 1,
        }
    }

    Ok(LegacyPlaceholderSummary {
        ordered,
        unique: names,
    })
}

/// Parse a placeholder starting at `start`, returning the info and the index of
/// the next character after the closing brace.
fn legacy_parse_placeholder(bytes: &[u8], start: usize) -> Result<(LegacyPlaceholderInfo, usize)> {
    let mut j = start + 1;
    j = legacy_parse_placeholder_name(bytes, j)?;
    let name = legacy_extract_placeholder_name(bytes, start + 1, j)?;
    let (hint, j) = legacy_extract_type_hint_if_present(bytes, j)?;
    legacy_validate_closing_brace(bytes, j)?;
    Ok((
        LegacyPlaceholderInfo {
            name: name.to_owned(),
            hint,
        },
        j + 1,
    ))
}

/// Parse the identifier portion of a placeholder, returning the index after the
/// name.
fn legacy_parse_placeholder_name(bytes: &[u8], mut j: usize) -> Result<usize> {
    let first = *bytes.get(j).ok_or_else(|| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "unmatched '{' in step pattern",
        )
    })?;
    if !legacy_is_valid_name_start(first) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "invalid placeholder name start (expected ASCII letter or '_')",
        ));
    }
    j += 1;
    while let Some(&b) = bytes.get(j) {
        if legacy_is_valid_name_char(b) {
            j += 1;
        } else {
            break;
        }
    }
    Ok(j)
}

/// Extract the placeholder name slice and ensure it is valid UTF-8.
fn legacy_extract_placeholder_name(bytes: &[u8], start: usize, end: usize) -> Result<&str> {
    let slice = bytes.get(start..end).ok_or_else(|| {
        syn::Error::new(proc_macro2::Span::call_site(), "invalid placeholder range")
    })?;
    let name = std::str::from_utf8(slice).map_err(|_| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            "placeholder name must be valid UTF-8",
        )
    })?;
    Ok(name)
}

/// Extract an optional `:type` hint, returning the hint value and the index of
/// the closing brace or the character that should be the closing brace.
fn legacy_extract_type_hint_if_present(
    bytes: &[u8],
    mut j: usize,
) -> Result<(Option<String>, usize)> {
    if bytes.get(j) != Some(&b':') {
        return Ok((None, j));
    }

    let hint_start = j + 1;
    j = hint_start;

    while let Some(&b) = bytes.get(j) {
        if b == b'}' {
            break;
        }
        if b == b'{' {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "unmatched '{' in type hint",
            ));
        }
        j += 1;
    }

    let hint_slice = bytes.get(hint_start..j).ok_or_else(|| {
        syn::Error::new(proc_macro2::Span::call_site(), "invalid type hint range")
    })?;
    let hint = std::str::from_utf8(hint_slice)
        .map_err(|_| {
            syn::Error::new(
                proc_macro2::Span::call_site(),
                "type hint must be valid UTF-8",
            )
        })?
        .to_owned();

    // Return None for empty hints (just a trailing colon with no content)
    let hint = if hint.is_empty() { None } else { Some(hint) };
    Ok((hint, j))
}

/// Ensure the placeholder ends with a closing brace.
fn legacy_validate_closing_brace(bytes: &[u8], j: usize) -> Result<()> {
    if bytes.get(j) != Some(&b'}') {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "unbalanced braces in step pattern",
        ));
    }
    Ok(())
}

/// Determine whether `b` may start an identifier.
fn legacy_is_valid_name_start(b: u8) -> bool {
    // ASCII-only: start must be a letter or underscore.
    b.is_ascii_alphabetic() || b == b'_'
}

/// Determine whether `b` may appear after the first character of an identifier.
fn legacy_is_valid_name_char(b: u8) -> bool {
    // Subsequent identifier characters may also include digits.
    b.is_ascii_alphanumeric() || b == b'_'
}
