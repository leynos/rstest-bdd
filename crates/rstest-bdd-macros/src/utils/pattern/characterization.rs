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

/// One pattern on which the legacy scanner and the shared pipeline diverge.
#[derive(Debug, Clone, Copy)]
struct DivergenceCase {
    /// Pattern text exercised by both parsers.
    pattern: &'static str,
    /// Outcome expected from the legacy scanner.
    legacy: LegacyExpectation,
    /// Text expected in the shared pipeline's rendered outcome.
    shared_marker: &'static str,
}

/// Expected legacy scanner outcome for one characterization case.
#[derive(Debug, Clone, Copy)]
enum LegacyExpectation {
    /// The legacy scanner accepted the pattern with these ordered entries and
    /// distinct count.
    Accepts {
        /// Expected `(name, hint)` pairs in source order.
        entries: &'static [(&'static str, Option<&'static str>)],
        /// Expected number of distinct names.
        unique: usize,
    },
    /// The legacy scanner rejected the pattern with a message containing this
    /// text.
    Rejects(&'static str),
}

/// Legacy outcome for a stray or unmatched closing brace.
const LEGACY_UNMATCHED_CLOSE: LegacyExpectation =
    LegacyExpectation::Rejects("unmatched '}' in step pattern");
/// Legacy outcome for an opening brace with no following name.
const LEGACY_UNMATCHED_OPEN: LegacyExpectation =
    LegacyExpectation::Rejects("unmatched '{' in step pattern");
/// Legacy outcome for a placeholder not closed by `}`.
const LEGACY_UNBALANCED: LegacyExpectation =
    LegacyExpectation::Rejects("unbalanced braces in step pattern");
/// Legacy outcome for a `{` inside a type hint.
const LEGACY_UNMATCHED_HINT_OPEN: LegacyExpectation =
    LegacyExpectation::Rejects("unmatched '{' in type hint");
/// Legacy outcome for a placeholder name that starts with a non-name byte.
const LEGACY_INVALID_START: LegacyExpectation =
    LegacyExpectation::Rejects("invalid placeholder name start");
/// Legacy outcome for a hint with a leading space (`{n: u32}`).
const LEGACY_SPACE_HINT: LegacyExpectation = LegacyExpectation::Accepts {
    entries: &[("n", Some(" u32"))],
    unique: 1,
};
/// Legacy outcome for an empty hint (`{n:}`), which it treats as absent.
const LEGACY_EMPTY_HINT: LegacyExpectation = LegacyExpectation::Accepts {
    entries: &[("n", None)],
    unique: 1,
};
/// Legacy outcome for a hint containing a second word (`{n:u32 extra}`).
const LEGACY_MULTIWORD_HINT: LegacyExpectation = LegacyExpectation::Accepts {
    entries: &[("n", Some("u32 extra"))],
    unique: 1,
};

/// Assert the legacy scanner accepted or rejected the case's pattern as expected.
fn assert_legacy_outcome(case: &DivergenceCase, outcome: &MacroOutcome) {
    let pattern = case.pattern;
    match (&case.legacy, outcome) {
        (
            LegacyExpectation::Accepts { entries, unique },
            MacroOutcome::Ok {
                entries: actual,
                unique: actual_unique,
            },
        ) => {
            let expected_entries: Vec<(String, Option<String>)> = entries
                .iter()
                .map(|(name, hint)| ((*name).to_owned(), hint.map(str::to_owned)))
                .collect();
            assert_eq!(
                actual, &expected_entries,
                "legacy entries for {pattern:?} should match"
            );
            assert_eq!(
                actual_unique, unique,
                "legacy distinct name count for {pattern:?} should match"
            );
        }
        (LegacyExpectation::Rejects(marker), MacroOutcome::Err(err)) => {
            assert!(
                err.contains(marker),
                "legacy error for {pattern:?} should contain {marker:?}, got {err:?}"
            );
        }
        _ => panic!(
            "legacy outcome for {pattern:?} did not match {:?}: {outcome:?}",
            case.legacy
        ),
    }
}

/// Assert whether the shared pipeline accepts or rejects the case's pattern.
fn assert_shared_outcome(case: &DivergenceCase, outcome: &SharedOutcome) {
    let pattern = case.pattern;
    let marker = case.shared_marker;
    let rendered = outcome.render();
    assert!(
        rendered.contains(marker),
        "shared outcome for {pattern:?} should contain {marker:?}, got {rendered}"
    );
    let expected_ok = marker.starts_with("Ok ");
    assert_eq!(
        matches!(outcome, SharedOutcome::Ok { .. }),
        expected_ok,
        "shared outcome for {pattern:?} should have acceptance {expected_ok}"
    );
}

/// Record and assert the legacy scanner's outcome where the two
/// implementations differ, so changes to either grammar fail this test.
///
/// Each case pins both the legacy outcome and the shared outcome separately:
/// acceptance or rejection, error text, and placeholder data are all asserted,
/// so an implementation that unconditionally rejected every pattern would not
/// pass.
#[rstest]
#[case::unmatched_closing_brace(DivergenceCase {
    pattern: "broken}",
    legacy: LEGACY_UNMATCHED_CLOSE,
    shared_marker: "unmatched closing brace '}' in step pattern at byte 6",
})]
#[case::unmatched_opening_brace(DivergenceCase {
    pattern: "broken {",
    legacy: LEGACY_UNMATCHED_OPEN,
    shared_marker: "unbalanced braces in step pattern at byte 8",
})]
#[case::placeholder_missing_close(DivergenceCase {
    pattern: "{value",
    legacy: LEGACY_UNBALANCED,
    shared_marker: "missing closing '}' for placeholder",
})]
#[case::nested_braces(DivergenceCase {
    pattern: "before {outer {inner}} after",
    legacy: LEGACY_UNBALANCED,
    shared_marker: "Ok [(\"outer\", None)] regex=^before (.+?) after$",
})]
#[case::hint_with_nested_brace(DivergenceCase {
    pattern: "{n:{u32}}",
    legacy: LEGACY_UNMATCHED_HINT_OPEN,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::hint_with_space(DivergenceCase {
    pattern: "{n: u32}",
    legacy: LEGACY_SPACE_HINT,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::space_before_colon(DivergenceCase {
    pattern: "{n :u32}",
    legacy: LEGACY_UNBALANCED,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::space_before_close(DivergenceCase {
    pattern: "{n }",
    legacy: LEGACY_UNBALANCED,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::empty_hint(DivergenceCase {
    pattern: "{n:}",
    legacy: LEGACY_EMPTY_HINT,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::invalid_name_start(DivergenceCase {
    pattern: "{ 1x}",
    legacy: LEGACY_INVALID_START,
    shared_marker: "Ok [] regex=^\\{ 1x\\}$",
})]
#[case::stray_open_brace(DivergenceCase {
    pattern: "{ literal }",
    legacy: LEGACY_INVALID_START,
    shared_marker: "Ok [] regex=^\\{ literal \\}$",
})]
#[case::mixed_unbalanced_closers(DivergenceCase {
    pattern: "a} b {n} c}",
    legacy: LEGACY_UNMATCHED_CLOSE,
    shared_marker: "unmatched closing brace '}' in step pattern at byte 1",
})]
#[case::digit_led_brace_literal(DivergenceCase {
    pattern: "{1x}",
    legacy: LEGACY_INVALID_START,
    shared_marker: "Ok [] regex=^\\{1x\\}$",
})]
#[case::hint_with_second_word(DivergenceCase {
    pattern: "{n:u32 extra}",
    legacy: LEGACY_MULTIWORD_HINT,
    shared_marker: "invalid placeholder in step pattern",
})]
#[case::name_with_trailing_word(DivergenceCase {
    pattern: "{name extra}",
    legacy: LEGACY_UNBALANCED,
    shared_marker: "Ok [(\"name\", None)] regex=^(.+?)$",
})]
#[case::multiple_unbalanced_openers(DivergenceCase {
    pattern: "a { b { c {n}",
    legacy: LEGACY_INVALID_START,
    shared_marker: "unbalanced braces in step pattern at byte 13",
})]
fn legacy_scanner_divergence_is_characterized(#[case] case: DivergenceCase) {
    let pattern = case.pattern;
    let legacy = macro_outcome(pattern);
    assert_legacy_outcome(&case, &legacy);
    let shared = shared_outcome(pattern);
    assert_ne!(
        legacy.render(),
        shared.render(),
        "case {pattern:?} is listed as divergent but both parsers agree"
    );
    assert_shared_outcome(&case, &shared);
}
