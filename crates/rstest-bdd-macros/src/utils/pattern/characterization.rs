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
use rstest_bdd_patterns::{
    compile_regex_from_pattern,
    pattern::lexer::{Token, lex_pattern},
};

use super::placeholder_names;

#[path = "characterization/legacy.rs"]
mod legacy;

use legacy::legacy_placeholder_names;

/// Outcome of the legacy macro parser.
#[derive(Debug)]
enum MacroOutcome {
    /// The legacy scanner accepted the pattern, with its ordered placeholders
    /// and the count of unique names.
    Ok {
        /// Ordered `(name, hint)` pairs, duplicates preserved.
        entries: Vec<(String, Option<String>)>,
        /// Number of distinct placeholder names.
        unique: usize,
    },
    /// The legacy scanner rejected the pattern with this message.
    Err(String),
}

impl MacroOutcome {
    /// Render the outcome as a single line for diagnostics and assertions.
    fn render(&self) -> String {
        match self {
            Self::Ok { entries, unique } => format!("Ok {entries:?} unique={unique}"),
            Self::Err(err) => format!("Err({err})"),
        }
    }
}

/// Outcome of the shared lexer/compiler pipeline.
#[derive(Debug)]
enum SharedOutcome {
    /// The shared pipeline accepted the pattern.
    Ok {
        /// Ordered `(name, hint)` pairs, duplicates preserved.
        placeholders: Vec<(String, Option<String>)>,
        /// Emitted anchored regex source.
        regex: String,
    },
    /// Lexing rejected the pattern.
    LexErr(String),
    /// Lexing succeeded but regex compilation rejected the pattern.
    CompileErr(String),
}

impl SharedOutcome {
    /// Render the outcome as a single line for diagnostics and assertions.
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

/// Run the legacy reference scanner on `pattern` and classify its outcome.
fn macro_outcome(pattern: &str) -> MacroOutcome {
    match legacy_placeholder_names(pattern) {
        Ok(summary) => {
            let entries = summary
                .ordered
                .into_iter()
                .map(|info| (info.name, info.hint))
                .collect();
            MacroOutcome::Ok {
                entries,
                unique: summary.unique.len(),
            }
        }
        Err(err) => MacroOutcome::Err(err.to_string()),
    }
}

/// Run the shared lexer and compiler on `pattern` and classify the outcome.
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

/// Record and assert the legacy scanner's outcome where the two
/// implementations differ, so changes to either grammar fail this test.
///
/// `shared_marker` is a substring the shared outcome must contain; the
/// assertion also requires the legacy and shared outcomes to differ, so a
/// change that made either side accept or reject everything cannot pass.
#[rstest]
#[case::unmatched_closing_brace("broken}", "unmatched closing brace '}' in step pattern at byte 6")]
#[case::unmatched_opening_brace("broken {", "unbalanced braces in step pattern at byte 8")]
#[case::placeholder_missing_close("{value", "missing closing '}' for placeholder")]
#[case::nested_braces(
    "before {outer {inner}} after",
    "Ok [(\"outer\", None)] regex=^before (.+?) after$"
)]
#[case::hint_with_nested_brace("{n:{u32}}", "invalid placeholder in step pattern")]
#[case::hint_with_space("{n: u32}", "invalid placeholder in step pattern")]
#[case::space_before_colon("{n :u32}", "invalid placeholder in step pattern")]
#[case::space_before_close("{n }", "invalid placeholder in step pattern")]
#[case::empty_hint("{n:}", "invalid placeholder in step pattern")]
#[case::invalid_name_start("{ 1x}", "Ok [] regex=^\\{ 1x\\}$")]
#[case::stray_open_brace("{ literal }", "Ok [] regex=^\\{ literal \\}$")]
#[case::mixed_unbalanced_closers(
    "a} b {n} c}",
    "unmatched closing brace '}' in step pattern at byte 1"
)]
#[case::multiple_unbalanced_openers(
    "a { b { c {n}",
    "unbalanced braces in step pattern at byte 13"
)]
fn legacy_scanner_divergence_is_characterized(#[case] pattern: &str, #[case] shared_marker: &str) {
    let legacy = macro_outcome(pattern);
    let shared = shared_outcome(pattern);
    eprintln!(
        "PATTERN {pattern:?}\n  legacy: {}\n  shared: {}",
        legacy.render(),
        shared.render()
    );
    assert_ne!(
        legacy.render(),
        shared.render(),
        "case {pattern:?} is listed as divergent but both parsers agree"
    );
    assert!(
        shared.render().contains(shared_marker),
        "shared outcome for {pattern:?} should contain {shared_marker:?}, got {}",
        shared.render()
    );
}
