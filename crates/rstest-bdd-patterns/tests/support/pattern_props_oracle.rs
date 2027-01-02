//! Grammar oracle and pattern generator for the property tests.
//!
//! The generator builds trees of pattern segments that cover literals,
//! escapes (including escaped braces), doubled braces, valid and malformed
//! placeholders, nested placeholder bodies, stray balanced brace regions and
//! unmatched braces. The tree interpreter records the expected source,
//! placeholder occurrences and spans, regex source and brace error without
//! calling the production byte scan.

use std::fmt::Write as _;

use proptest::prelude::*;
use rstest_bdd_patterns::{get_type_pattern, pattern::lexer::Token};

#[path = "pattern_props_coverage.rs"]
mod coverage;
#[path = "pattern_props_ranges.rs"]
mod ranges;

pub use self::{
    coverage::Coverage,
    ranges::{TokenCoverage, check_token_coverage},
};

/// A literal character that has no pattern syntax meaning.
pub fn plain_char() -> impl Strategy<Value = char> {
    select_chars(&['a', 'b', ' ', '-', '_', '1', 'é', '日', '🌍', '.', '+'])
}

/// A character that may follow a backslash without changing the oracle facts.
pub fn escape_char() -> impl Strategy<Value = char> {
    select_chars(&['a', 'b', ' ', '_', '1', 'é', '日', '.', '+', '\\'])
}

/// Build a strategy choosing uniformly from a fixed character list.
fn select_chars(chars: &'static [char]) -> impl Strategy<Value = char> {
    prop::sample::select(chars)
}

/// A placeholder name: ASCII letter or underscore then alphanumeric/underscore.
///
/// The fixed `x` and `y` arms keep duplicate-name trees common enough for
/// the generator-coverage test to observe them reliably.
pub fn placeholder_name() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("x".to_owned()),
        Just("y".to_owned()),
        "[A-Za-z_][A-Za-z0-9_]{0,5}".prop_map(String::from),
        Just("_".to_owned()),
        Just("__x".to_owned()),
    ]
}

/// A valid type hint without braces or whitespace.
pub fn type_hint() -> impl Strategy<Value = String> {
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
pub enum Segment {
    /// A literal string (syntax characters already escaped in the source).
    Literal(String),
    /// A placeholder `{name}` or `{name:hint}`.
    Placeholder { name: String, hint: Option<String> },
    /// A hint-free placeholder whose body contains a nested brace group.
    NestedPlaceholder { name: String, inner: String },
    /// A placeholder-shaped fragment with malformed hint or separator syntax.
    MalformedPlaceholder(String),
    /// An escaped character; `None` is a trailing backslash.
    Escape(Option<char>),
    /// An escaped brace, which is literal text in the source.
    EscapedBrace(char),
    /// A doubled brace pair rendering as one literal brace.
    DoubledBrace(char),
    /// A balanced stray-brace region containing literal text.
    StrayRegion { open: bool, text: String },
    /// A stray unmatched brace with no closing partner.
    UnmatchedBrace(char),
}

/// Malformed placeholder fragments that the production grammar rejects.
fn malformed_placeholder() -> impl Strategy<Value = String> {
    prop::sample::select(&[
        "{n:}",
        "{n: u32}",
        "{n:u32 }",
        "{n:u32 extra}",
        "{n:\\}",
        "{n:\\{}",
        "{n:{u32}}",
        "{n :u32}",
        "{n }",
    ])
    .prop_map(str::to_owned)
}

/// Build one generated segment.
pub fn segment() -> impl Strategy<Value = Segment> {
    prop_oneof![
        proptest::collection::vec(plain_char(), 0..6)
            .prop_map(|chars| Segment::Literal(chars.into_iter().collect())),
        (placeholder_name(), proptest::option::of(type_hint()))
            .prop_map(|(name, hint)| { Segment::Placeholder { name, hint } }),
        (placeholder_name(), "[a-z]{1,4}").prop_map(|(name, inner)| Segment::NestedPlaceholder {
            name,
            inner: inner.clone()
        }),
        malformed_placeholder().prop_map(Segment::MalformedPlaceholder),
        escape_char().prop_map(|ch| Segment::Escape(Some(ch))),
        (prop_oneof![Just('{'), Just('}')]).prop_map(Segment::EscapedBrace),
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
        | Segment::NestedPlaceholder { .. }
        | Segment::MalformedPlaceholder(_)
        | Segment::DoubledBrace(_)
        | Segment::StrayRegion { .. }
        | Segment::UnmatchedBrace(_) => true,
        Segment::Literal(text) => text
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_'),
        Segment::Escape(_) | Segment::EscapedBrace(_) => false,
    }
}

/// Separate a raw-brace-ending segment from a following segment that would
/// otherwise merge into a doubled brace or a placeholder opening.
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
/// trailing backslash escape.
pub fn pattern_tree() -> impl Strategy<Value = Vec<Segment>> {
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
pub struct Oracle {
    /// Rendered pattern source.
    pub source: String,
    /// Placeholder names and hints in source order.
    pub placeholders: Vec<(String, Option<String>)>,
    /// Placeholder byte spans `(start, end)` in source order.
    pub spans: Vec<(usize, usize)>,
    /// Literal text segments, in source order.
    pub literals: Vec<String>,
    /// Expected regex source.
    pub regex: String,
    /// Brace depth of stray braces.
    pub stray_depth: isize,
    /// First expected compilation error, if any.
    pub error: Option<&'static str>,
}

/// Apply one brace to the stray-brace depth, recording the first error.
fn apply_brace(out: &mut Oracle, brace: char) {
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

/// Append literal text to the source, regex and literal list.
fn push_literal(out: &mut Oracle, text: &str) {
    out.source.push_str(text);
    record_literal(out, text);
}

/// Record literal text in the regex and literal list only.
fn record_literal(out: &mut Oracle, text: &str) {
    out.regex.push_str(&regex::escape(text));
    out.literals.push(text.to_owned());
}

/// Interpret one placeholder: source, capture group, span and occurrence.
fn apply_placeholder(out: &mut Oracle, name: &str, hint: Option<&str>) {
    let start = out.source.len();
    out.source.push('{');
    out.source.push_str(name);
    if let Some(hint) = hint {
        out.source.push(':');
        out.source.push_str(hint);
    }
    out.source.push('}');
    out.spans.push((start, out.source.len()));
    out.regex.push('(');
    out.regex.push_str(get_type_pattern(hint));
    out.regex.push(')');
    out.placeholders
        .push((name.to_owned(), hint.map(str::to_owned)));
}

/// Interpret one generated segment into the oracle.
fn apply_segment(out: &mut Oracle, segment: &Segment) {
    match segment {
        Segment::Literal(text) => push_literal(out, text),
        Segment::Placeholder { name, hint } => apply_placeholder(out, name, hint.as_deref()),
        Segment::NestedPlaceholder { name, inner } => {
            let start = out.source.len();
            let _ = write!(out.source, "{{{name} {{{inner}}}}}");
            out.spans.push((start, out.source.len()));
            out.regex.push('(');
            out.regex.push_str(get_type_pattern(None));
            out.regex.push(')');
            out.placeholders.push((name.clone(), None));
        }
        Segment::MalformedPlaceholder(text) => {
            out.source.push_str(text);
            if out.error.is_none() {
                out.error = Some("invalid placeholder");
            }
        }
        Segment::Escape(Some(ch)) | Segment::EscapedBrace(ch) => {
            out.source.push('\\');
            out.source.push(*ch);
            record_literal(out, &ch.to_string());
        }
        Segment::Escape(None) => push_literal(out, "\\"),
        Segment::DoubledBrace(ch) => {
            out.source.push(*ch);
            out.source.push(*ch);
            record_literal(out, &ch.to_string());
        }
        Segment::StrayRegion { open, text } => {
            let (first, last) = if *open { ('{', '}') } else { ('}', '{') };
            out.source.push(first);
            out.source.push_str(text);
            out.source.push(last);
            record_literal(out, &first.to_string());
            record_literal(out, text);
            record_literal(out, &last.to_string());
            apply_brace(out, first);
            apply_brace(out, last);
        }
        Segment::UnmatchedBrace(ch) => {
            out.source.push(*ch);
            out.regex.push_str(&regex::escape(&ch.to_string()));
            apply_brace(out, *ch);
        }
    }
}

/// Interpret a segment tree into the expected pattern facts.
pub fn evaluate(tree: &[Segment]) -> Oracle {
    let mut out = Oracle::default();
    out.regex.push('^');
    for segment in tree {
        apply_segment(&mut out, segment);
    }
    if out.error.is_none() && out.stray_depth != 0 {
        out.error = Some("unbalanced braces");
    }
    out.regex.push('$');
    out
}

/// Return placeholder details in token order.
pub fn placeholder_details(tokens: &[Token]) -> Vec<(String, Option<String>, usize, usize)> {
    tokens
        .iter()
        .filter_map(|token| match token {
            Token::Placeholder {
                start,
                end,
                name,
                hint,
            } => Some((name.clone(), hint.clone(), *start, *end)),
            _ => None,
        })
        .collect()
}
