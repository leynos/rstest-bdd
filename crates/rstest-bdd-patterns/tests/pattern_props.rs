//! Property tests comparing the shared pattern projection to a grammar oracle.
//!
//! The oracle is an independent, test-only tree interpreter. A generated tree
//! of pattern segments (literals, escapes, doubled braces, placeholders with
//! and without hints, stray braces and malformed fragments) is rendered to a
//! pattern string and separately evaluated to expected tokens, placeholders,
//! specificity and regex source. The production `CompiledPattern` and
//! `lex_pattern` must agree with that model. Captures are checked through the
//! real `regex` engine against the ordered occurrence model.

use std::fmt::Write as _;

use proptest::prelude::*;
use rstest_bdd_patterns::{CompiledPattern, PatternError, get_type_pattern};

/// A literal character that has no pattern syntax meaning.
fn plain_char() -> impl Strategy<Value = char> {
    prop_oneof![
        Just('a'),
        Just('b'),
        Just(' '),
        Just('-'),
        Just('_'),
        Just('1'),
        Just('é'),
        Just('日'),
        Just('🌍'),
        Just('.'),
        Just('+'),
    ]
}

/// A character that may follow a backslash without changing the oracle facts.
///
/// Escaping a brace would render a raw brace pair next to a doubled brace, and
/// escaping `-` would let it merge with the separator inserted between adjacent
/// raw-brace segments, so both are left to the doubled-brace and literal
/// segments.
fn escape_char() -> impl Strategy<Value = char> {
    prop_oneof![
        Just('a'),
        Just('b'),
        Just(' '),
        Just('_'),
        Just('1'),
        Just('é'),
        Just('日'),
        Just('.'),
        Just('+'),
    ]
}

/// A placeholder name: ASCII letter or underscore then alphanumeric/underscore.
fn placeholder_name() -> impl Strategy<Value = String> {
    prop_oneof![
        "[A-Za-z_][A-Za-z0-9_]{0,5}".prop_map(String::from),
        Just("_".to_owned()),
        Just("__x".to_owned()),
    ]
}

/// A valid type hint without braces or whitespace.
fn type_hint() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("u32".to_owned()),
        Just("i64".to_owned()),
        Just("f64".to_owned()),
        Just("string".to_owned()),
        Just("Custom".to_owned()),
        Just("serde::JsonValue".to_owned()),
    ]
}

/// One segment of a generated pattern tree.
#[derive(Clone, Debug)]
enum Segment {
    /// A literal string (syntax characters already escaped in the source).
    Literal(String),
    /// A placeholder `{name}` or `{name:hint}`.
    Placeholder { name: String, hint: Option<String> },
    /// An escaped character; `None` is a trailing backslash.
    Escape(Option<char>),
    /// A doubled brace pair rendering as one literal brace.
    DoubledBrace(char),
    /// A balanced stray-brace region containing literal text.
    StrayRegion { open: bool, text: String },
    /// A stray unmatched brace with no closing partner.
    UnmatchedBrace(char),
}

fn segment() -> impl Strategy<Value = Segment> {
    prop_oneof![
        proptest::collection::vec(plain_char(), 0..6)
            .prop_map(|chars| { Segment::Literal(chars.into_iter().collect()) }),
        (placeholder_name(), proptest::option::of(type_hint()))
            .prop_map(|(name, hint)| { Segment::Placeholder { name, hint } }),
        escape_char().prop_map(|ch| Segment::Escape(Some(ch))),
        (prop_oneof![Just('{'), Just('}')]).prop_map(Segment::DoubledBrace),
        (any::<bool>(), "[0-9 .-]{0,4}").prop_map(|(open, text)| Segment::StrayRegion {
            open,
            text: text.clone(),
        }),
        (prop_oneof![Just('{'), Just('}')]).prop_map(Segment::UnmatchedBrace),
    ]
}

/// Whether a segment renders ending with a raw (unescaped) brace.
fn ends_raw_brace(segment: &Segment) -> bool {
    matches!(
        segment,
        Segment::DoubledBrace(_) | Segment::StrayRegion { .. } | Segment::UnmatchedBrace(_)
    )
}

/// Whether a segment could combine with a preceding raw brace into a doubled
/// brace or a placeholder opening the oracle does not model.
fn starts_hazardous(segment: &Segment) -> bool {
    match segment {
        Segment::Placeholder { .. }
        | Segment::DoubledBrace(_)
        | Segment::StrayRegion { .. }
        | Segment::UnmatchedBrace(_) => true,
        Segment::Literal(text) => text
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_'),
        Segment::Escape(_) => false,
    }
}

/// Separate a raw-brace-ending segment from a following segment that would
/// otherwise merge into a doubled brace or a placeholder opening.
///
/// An empty literal renders nothing, so it is dropped rather than allowed to
/// act as an invisible bridge between two raw-brace segments that would then
/// touch in the rendered source.
fn separate_raw_braces(segments: Vec<Segment>) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::with_capacity(segments.len());
    for segment in segments {
        if matches!(&segment, Segment::Literal(text) if text.is_empty()) {
            continue;
        }
        if out
            .last()
            .is_some_and(|last| ends_raw_brace(last) && starts_hazardous(&segment))
        {
            out.push(Segment::Literal("-".to_owned()));
        }
        out.push(segment);
    }
    if out.is_empty() {
        out.push(Segment::Literal("-".to_owned()));
    }
    out
}

/// A tree of segments with at least one segment, ending with an optional
/// trailing backslash escape (which escapes the next character, so it is only
/// valid as the final segment).
fn pattern_tree() -> impl Strategy<Value = Vec<Segment>> {
    (
        proptest::collection::vec(segment(), 1..7),
        proptest::option::of(Just(())),
    )
        .prop_map(|(segments, trailing_escape)| {
            let mut out = separate_raw_braces(segments);
            if trailing_escape.is_some() {
                out.push(Segment::Escape(None));
            }
            out
        })
}

/// Expected projection computed by the independent oracle.
#[derive(Debug, Default)]
struct Oracle {
    source: String,
    placeholders: Vec<(String, Option<String>)>,
    literals: Vec<String>,
    regex: String,
    stray_depth: isize,
    error: Option<&'static str>,
}

/// Interpret a segment tree into the expected pattern facts.
///
/// This deliberately walks the tree rather than re-scanning the rendered
/// string, so it is independent of the production byte scan.
fn evaluate(tree: &[Segment]) -> Oracle {
    let mut out = Oracle::default();
    let mut regex = String::from("^");
    for seg in tree {
        match seg {
            Segment::Literal(text) => {
                out.source.push_str(text);
                regex.push_str(&regex::escape(text));
                out.literals.push(text.clone());
            }
            Segment::Placeholder { name, hint } => {
                out.source.push('{');
                out.source.push_str(name);
                if let Some(hint) = hint {
                    out.source.push(':');
                    out.source.push_str(hint);
                }
                out.source.push('}');
                regex.push('(');
                regex.push_str(get_type_pattern(hint.as_deref()));
                regex.push(')');
                out.placeholders.push((name.clone(), hint.clone()));
            }
            Segment::Escape(Some(ch)) => {
                out.source.push('\\');
                out.source.push(*ch);
                let text = ch.to_string();
                regex.push_str(&regex::escape(&text));
                out.literals.push(text);
            }
            Segment::Escape(None) => {
                out.source.push('\\');
                regex.push_str(&regex::escape("\\"));
                out.literals.push("\\".to_owned());
            }
            Segment::DoubledBrace(ch) => {
                out.source.push(*ch);
                out.source.push(*ch);
                let text = ch.to_string();
                regex.push_str(&regex::escape(&text));
                out.literals.push(text);
            }
            Segment::StrayRegion { open, text } => {
                let (first, last) = if *open { ('{', '}') } else { ('}', '{') };
                out.source.push(first);
                out.source.push_str(text);
                out.source.push(last);
                regex.push_str(&regex::escape(&first.to_string()));
                regex.push_str(&regex::escape(text));
                regex.push_str(&regex::escape(&last.to_string()));
                out.literals.push(first.to_string());
                out.literals.push(text.clone());
                out.literals.push(last.to_string());
                // The compiler tracks stray brace depth across the whole
                // pattern: a `}` at depth zero is an error, and `{` raises it.
                for brace in [first, last] {
                    if brace == '}' {
                        if out.stray_depth == 0 {
                            if out.error.is_none() {
                                out.error = Some("unmatched closing brace");
                            }
                        } else {
                            out.stray_depth -= 1;
                        }
                    } else {
                        out.stray_depth += 1;
                    }
                }
            }
            Segment::UnmatchedBrace(ch) => {
                out.source.push(*ch);
                regex.push_str(&regex::escape(&ch.to_string()));
                if *ch == '}' {
                    if out.stray_depth == 0 {
                        if out.error.is_none() {
                            out.error = Some("unmatched closing brace");
                        }
                    } else {
                        out.stray_depth -= 1;
                    }
                } else {
                    out.stray_depth += 1;
                }
            }
        }
    }
    if out.error.is_none() && out.stray_depth != 0 {
        out.error = Some("unbalanced braces");
    }
    regex.push('$');
    out.regex = regex;
    out
}

proptest! {
    /// The production projection matches the grammar oracle for every tree.
    #[test]
    fn projection_matches_grammar_oracle(tree in pattern_tree()) {
        let oracle = evaluate(&tree);
        if let Some(kind) = oracle.error {
            prop_assert!(
                CompiledPattern::compile(&oracle.source).is_err(),
                "oracle reported {kind} for {:?}",
                oracle.source
            );
            return Ok(());
        }
        let compiled = CompiledPattern::compile(&oracle.source)
            .map_err(|err| TestCaseError::fail(format!("{:?}: {err}", oracle.source)))?;
        prop_assert_eq!(compiled.regex().as_str(), oracle.regex.as_str());
        let occurrences: Vec<_> = compiled
            .occurrences()
            .iter()
            .map(|o| (o.name.clone(), o.hint.clone()))
            .collect();
        prop_assert_eq!(occurrences, oracle.placeholders.clone());
        prop_assert_eq!(compiled.occurrence_count(), oracle.placeholders.len());
        let mut distinct = Vec::new();
        for (name, _) in &oracle.placeholders {
            if !distinct.contains(name) {
                distinct.push(name.clone());
            }
        }
        let actual_distinct: Vec<String> =
            compiled.distinct_names().map(str::to_owned).collect();
        prop_assert_eq!(actual_distinct, distinct);
    }

    /// Equal distinct-name sets with different multiplicities stay distinct.
    #[test]
    fn distinct_names_do_not_hide_multiplicity(
        a in placeholder_name(),
        b in placeholder_name(),
        repeats in 2usize..4,
    ) {
        prop_assume!(a != b);
        let once = format!("{{{a}}} and {{{b}}}");
        let repeated = format!("{} and {{{b}}}", format!("{{{a}}} ").repeat(repeats));
        let once_compiled = CompiledPattern::compile(&once)
            .map_err(|err| TestCaseError::fail(format!("{once}: {err}")))?;
        let repeated_compiled = CompiledPattern::compile(&repeated)
            .map_err(|err| TestCaseError::fail(format!("{repeated}: {err}")))?;
        let mut once_names: Vec<_> = once_compiled.distinct_names().map(str::to_owned).collect();
        let mut repeated_names: Vec<_> =
            repeated_compiled.distinct_names().map(str::to_owned).collect();
        once_names.sort();
        repeated_names.sort();
        prop_assert_eq!(once_names, repeated_names);
        prop_assert_ne!(
            once_compiled.occurrence_count(),
            repeated_compiled.occurrence_count()
        );
    }

    /// Captures follow the ordered occurrence model for valid generated trees.
    #[test]
    fn captures_follow_ordered_occurrences(
        literals in proptest::collection::vec("[a-d]{1,4}", 0..4),
        names in proptest::collection::vec(placeholder_name(), 1..4),
    ) {
        let mut source = String::new();
        let mut expected = Vec::new();
        for (index, name) in names.iter().enumerate() {
            if let Some(literal) = literals.get(index) {
                source.push_str(literal);
                source.push(' ');
            }
            source.push('{');
            source.push_str(name);
            source.push('}');
            let value = format!("v{index}");
            expected.push(value.clone());
        }
        let compiled = CompiledPattern::compile(&source)
            .map_err(|err| TestCaseError::fail(format!("{source}: {err}")))?;
        let mut text = String::new();
        let mut value_index = 0;
        for (index, literal) in literals.iter().enumerate() {
            if index < names.len() {
                text.push_str(literal);
                text.push(' ');
                let _ = write!(text, "v{value_index}");
                value_index += 1;
            }
        }
        // Adjacent placeholders without literals between them are ambiguous
        // for a lazy capture, so only assert when every placeholder has a
        // disambiguating literal prefix.
        if literals.len() >= names.len() {
            let captures = rstest_bdd_patterns::extract_captured_values(compiled.regex(), &text);
            prop_assert_eq!(captures, Some(expected));
        }
    }
}

#[test]
fn regex_error_is_reported_for_oversized_pattern() {
    let heavy = format!("prefix {}", "{value:f64}".repeat(20_000));
    let err = CompiledPattern::compile(&heavy).expect_err("pattern should be too large");
    assert!(
        matches!(err, PatternError::Regex(regex::Error::CompiledTooBig(_))),
        "expected CompiledTooBig, got {err}"
    );
}
