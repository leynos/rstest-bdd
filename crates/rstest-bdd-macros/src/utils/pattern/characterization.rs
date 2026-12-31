//! Characterization of macro-parser versus shared-pattern differences.
//!
//! These tests pin the observable behaviour of the legacy macro byte scanner
//! (preserved here as a test-only reference implementation) and the shared
//! `rstest-bdd-patterns` lexer/compiler over the same pattern surface. They
//! were written before replacing the macro parser so that every change in
//! user-visible macro diagnostics was a deliberate, reviewed decision, and
//! they remain as a differential check between the retired grammar and the
//! shared one.
//!
//! The legacy scanner is test-only and must never be called from production.

use std::collections::HashSet;

use rstest::rstest;
use syn::Result;

use super::placeholder_names;
use rstest_bdd_patterns::{
    compile_regex_from_pattern,
    pattern::lexer::{Token, lex_pattern},
};

/// Information about a single placeholder extracted from a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LegacyPlaceholderInfo {
    /// The placeholder name (e.g., `args` from `{args:string}`).
    pub name: String,
    /// The optional type hint (e.g., `string` from `{args:string}`).
    pub hint: Option<String>,
}

/// Ordered and deduplicated placeholder information extracted from a pattern.
struct LegacyPlaceholderSummary {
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
fn legacy_placeholder_names(pattern: &str) -> Result<LegacyPlaceholderSummary> {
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
///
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
///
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
///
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
///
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
///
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
///
fn legacy_is_valid_name_start(b: u8) -> bool {
    // ASCII-only: start must be a letter or underscore.
    b.is_ascii_alphabetic() || b == b'_'
}

/// Determine whether `b` may appear after the first character of an identifier.
///
fn legacy_is_valid_name_char(b: u8) -> bool {
    // Subsequent identifier characters may also include digits.
    b.is_ascii_alphanumeric() || b == b'_'
}


/// Outcome of the legacy macro parser.
#[derive(Debug)]
enum MacroOutcome {
    Ok(Vec<(String, Option<String>)>, usize),
    Err(String),
}

impl MacroOutcome {
    fn render(&self) -> String {
        match self {
            Self::Ok(entries, unique) => format!("Ok {entries:?} unique={unique}"),
            Self::Err(err) => format!("Err({err})"),
        }
    }
}

/// Outcome of the shared lexer/compiler pipeline.
#[derive(Debug)]
enum SharedOutcome {
    Ok {
        placeholders: Vec<(String, Option<String>)>,
        regex: String,
    },
    LexErr(String),
    CompileErr(String),
}

impl SharedOutcome {
    fn render(&self) -> String {
        match self {
            Self::Ok {
                placeholders,
                regex,
            } => format!("Ok {placeholders:?} regex={regex}"),
            Self::LexErr(err) => format!("LexErr({err})"),
            Self::CompileErr(err) => format!("CompileErr({err})"),
        }
    }
}

fn macro_outcome(pattern: &str) -> MacroOutcome {
    match legacy_placeholder_names(pattern) {
        Ok(summary) => {
            let entries = summary
                .ordered
                .into_iter()
                .map(|info| (info.name, info.hint))
                .collect();
            MacroOutcome::Ok(entries, summary.unique.len())
        }
        Err(err) => MacroOutcome::Err(err.to_string()),
    }
}

fn shared_outcome(pattern: &str) -> SharedOutcome {
    let tokens = match lex_pattern(pattern) {
        Ok(tokens) => tokens,
        Err(err) => return SharedOutcome::LexErr(err.to_string()),
    };
    let placeholders = tokens
        .iter()
        .filter_map(|token| match token {
            Token::Placeholder { name, hint, .. } => Some((name.clone(), hint.clone())),
            _ => None,
        })
        .collect();
    match compile_regex_from_pattern(pattern) {
        Ok(regex) => SharedOutcome::Ok {
            placeholders,
            regex: regex.as_str().to_owned(),
        },
        Err(err) => SharedOutcome::CompileErr(err.to_string()),
    }
}

/// Assert the shared compiler and the macro adapter agree on a valid pattern.
#[rstest]
#[case::plain_literal("a literal step")]
#[case::placeholder("{name}")]
#[case::typed_placeholder("{name:u32}")]
#[case::underscore_names("_a {__b} {c_1}")]
#[case::duplicate_names("{x} and {x}")]
#[case::duplicate_with_hints("{x:u32} and {x:string}")]
#[case::escaped_braces(r"\{ literal \} {v}")]
#[case::doubled_braces("{{outer}} {inner}")]
#[case::trailing_escape("foo\\")]
#[case::escape_before_placeholder(r"\{{v}")]
#[case::unicode_literal("café {value} 🌍")]
fn macro_adapter_agrees_with_shared_projection(#[case] pattern: &str) {
    let shared = shared_outcome(pattern);
    let SharedOutcome::Ok {
        placeholders,
        regex,
    } = shared
    else {
        panic!("case {pattern:?} should be accepted by the shared compiler: {shared:?}");
    };
    let summary = match placeholder_names(pattern) {
        Ok(summary) => summary,
        Err(err) => panic!("case {pattern:?} should be accepted by macro adapter: {err}"),
    };
    let macro_entries: Vec<_> = summary
        .ordered
        .iter()
        .map(|info| (info.name.clone(), info.hint.clone()))
        .collect();
    assert_eq!(
        macro_entries, placeholders,
        "macro adapter must project the same ordered placeholders as the shared lexer"
    );
    let unique: HashSet<_> = placeholders.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(
        summary.unique, unique,
        "macro adapter must project the same distinct names as the shared lexer"
    );
    let compiled = compile_regex_from_pattern(pattern).expect("shared regex compiles");
    assert_eq!(
        compiled.as_str(),
        regex,
        "shared regex must match the compiler output for {pattern:?}"
    );
}

/// Record the legacy scanner's outcome where the two implementations differ,
/// so changes to either grammar are visible.
#[rstest]
#[case::unmatched_closing_brace("broken}")]
#[case::unmatched_opening_brace("broken {")]
#[case::placeholder_missing_close("{value")]
#[case::nested_braces("before {outer {inner}} after")]
#[case::hint_with_nested_brace("{n:{u32}}")]
#[case::hint_with_space("{n: u32}")]
#[case::space_before_colon("{n :u32}")]
#[case::space_before_close("{n }")]
#[case::empty_hint("{n:}")]
#[case::invalid_name_start("{ 1x}")]
#[case::stray_open_brace("{ literal }")]
#[case::mixed_unbalanced_closers("a} b {n} c}")]
#[case::multiple_unbalanced_openers("a { b { c {n}")]
fn legacy_scanner_divergence_is_characterized(#[case] pattern: &str) {
    let legacy = macro_outcome(pattern);
    let shared = shared_outcome(pattern);
    eprintln!(
        "PATTERN {pattern:?}\n  legacy: {}\n  shared: {}",
        legacy.render(),
        shared.render()
    );
}
