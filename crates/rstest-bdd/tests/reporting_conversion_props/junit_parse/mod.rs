//! A minimal parser for the `JUnit` documents the production writer emits.
//!
//! The suite parses the written XML rather than matching substrings, so the
//! assertions are about the document structure a consumer reads: the suite
//! totals, each testcase's attributes, and whether it carries a `<failure>` or
//! `<skipped>` child with the expected content. The parser understands only
//! the subset the writer emits — one `<testsuite>`, `<testcase>` elements with
//! optional `<skipped>` and `<failure>` children — and panics on anything else
//! so a malformed document fails loudly.
//!
//! A handwritten parser avoids adding an XML dependency to the workspace for
//! a test-only reader. It tokenizes on `<` and `>`; the writer escapes both
//! inside text and attributes, so neither character can appear in content and
//! the tokenizer is exact for this writer's output. The tokenizer itself lives
//! in the `syntax` child module.

mod syntax;

use syntax::{Element, Token, tokenize};

/// One parsed `<testsuite>` document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Suite {
    /// The `tests` attribute.
    pub(crate) tests: usize,
    /// The `failures` attribute.
    pub(crate) failures: usize,
    /// The `skipped` attribute.
    pub(crate) skipped: usize,
    /// The parsed `<testcase>` children, in document order.
    pub(crate) cases: Vec<Case>,
}

/// One parsed `<testcase>` element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Case {
    /// The unescaped `name` attribute.
    pub(crate) name: String,
    /// The unescaped `classname` attribute.
    pub(crate) classname: String,
    /// The parsed `<failure>` child, when present.
    pub(crate) failure: Option<Failure>,
    /// The parsed `<skipped>` child, when present.
    pub(crate) skipped: Option<Skipped>,
}

/// The parsed `<failure>` child of a testcase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    /// The `type` attribute.
    pub(crate) kind: String,
    /// The unescaped element text.
    pub(crate) text: String,
}

/// The parsed `<skipped>` child of a testcase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Skipped {
    /// The unescaped optional `message` attribute.
    pub(crate) message: Option<String>,
}

/// Parse a `JUnit` document emitted by the production writer.
///
/// # Panics
///
/// Panics when the document is malformed or contains an element the writer
/// does not emit.
pub(crate) fn parse_junit(document: &str) -> Suite {
    let tokens = tokenize(document);
    let mut iter = tokens.into_iter();
    let header = match iter.next() {
        Some(Token::Tag {
            name: "testsuite",
            attributes,
            self_closing: false,
        }) => attributes,
        other => panic!("expected a testsuite opening tag, got {other:?}"),
    };
    let (tests, failures, skipped) = suite_totals(&parse_attributes(header));
    let mut cases = Vec::new();
    while let Some(token) = iter.next() {
        match token {
            Token::Tag {
                name: "/testsuite", ..
            } => break,
            Token::Tag {
                name: "testcase",
                attributes,
                self_closing,
            } => {
                let (name, classname) = testcase_attributes(&parse_attributes(attributes));
                let mut case = Case {
                    name,
                    classname,
                    failure: None,
                    skipped: None,
                };
                if !self_closing {
                    parse_testcase_children(&mut iter, &mut case);
                }
                cases.push(case);
            }
            other => panic!("expected a testcase tag, got {other:?}"),
        }
    }
    Suite {
        tests,
        failures,
        skipped,
        cases,
    }
}

/// Read the children of one `<testcase>` until its closing tag.
fn parse_testcase_children<'a>(iter: &mut impl Iterator<Item = Token<'a>>, case: &mut Case) {
    loop {
        match iter.next() {
            Some(Token::Tag {
                name: "/testcase", ..
            }) => return,
            Some(Token::Tag {
                name: "skipped",
                attributes,
                self_closing,
            }) => record_skipped(iter, attributes, self_closing, case),
            Some(Token::Tag {
                name: "failure",
                attributes,
                self_closing,
            }) => record_failure(iter, attributes, self_closing, case),
            other => panic!("unexpected token inside testcase: {other:?}"),
        }
    }
}

/// Record one `<skipped>` child on `case`.
fn record_skipped<'a>(
    iter: &mut impl Iterator<Item = Token<'a>>,
    attributes: &str,
    self_closing: bool,
    case: &mut Case,
) {
    let message = parse_attributes(attributes)
        .into_iter()
        .find(|(key, _)| key == "message")
        .map(|(_, value)| unescape(&value));
    if !self_closing {
        expect_close(iter, Element::Skipped);
    }
    case.skipped = Some(Skipped { message });
}

/// Record one `<failure>` child on `case`.
fn record_failure<'a>(
    iter: &mut impl Iterator<Item = Token<'a>>,
    attributes: &str,
    self_closing: bool,
    case: &mut Case,
) {
    let kind = unescape(attribute(&parse_attributes(attributes), "type"));
    let text = if self_closing {
        String::new()
    } else {
        unescape(read_text(iter, Element::Failure))
    };
    case.failure = Some(Failure { kind, text });
}

/// Read character data up to the given element's closing tag.
fn read_text<'a>(iter: &mut impl Iterator<Item = Token<'a>>, element: Element) -> &'a str {
    let text = match iter.next() {
        Some(Token::Text(text)) => text,
        Some(Token::Tag { name, .. }) if name == element.closing() => return "",
        other => panic!("expected text before {}, got {other:?}", element.closing()),
    };
    expect_close(iter, element);
    text
}

/// Consume and verify a closing tag.
fn expect_close<'a>(iter: &mut impl Iterator<Item = Token<'a>>, element: Element) {
    match iter.next() {
        Some(Token::Tag { name, .. }) if name == element.closing() => {}
        other => panic!("expected closing tag {}, got {other:?}", element.closing()),
    }
}

/// Parse one `key="value"` pair from the front of `rest`, returning the key,
/// value and the remaining text.
fn next_attribute<'a>(rest: &'a str, whole: &str) -> (String, String, &'a str) {
    let Some(equals) = rest.find('=') else {
        panic!("malformed attribute list: {whole:?}");
    };
    let Some((key, after_equals)) = rest.split_at_checked(equals) else {
        panic!("attribute split is valid: {whole:?}");
    };
    let key = key.trim().to_owned();
    let after = after_equals.get(1..).unwrap_or_default().trim_start();
    let Some(quote) = after.chars().next() else {
        panic!("attribute {key} has no value: {whole:?}");
    };
    assert!(
        quote == '"' || quote == '\'',
        "attribute {key} must be quoted: {whole:?}",
    );
    let Some(value_and_rest) = after.get(1..) else {
        panic!("attribute {key} is unterminated: {whole:?}");
    };
    let Some(value_end) = value_and_rest.find(quote) else {
        panic!("attribute {key} is unterminated: {whole:?}");
    };
    let Some((value, after_value)) = value_and_rest.split_at_checked(value_end) else {
        panic!("attribute value split is valid: {whole:?}");
    };
    let remaining = after_value.get(1..).unwrap_or_default().trim_start();
    (key, value.to_owned(), remaining)
}

/// Parse `key="value"` pairs out of a tag's attribute text.
fn parse_attributes(text: &str) -> Vec<(String, String)> {
    let mut attributes = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let (key, value, remaining) = next_attribute(rest, text);
        attributes.push((key, value));
        rest = remaining;
    }
    attributes
}

/// Look up an attribute's raw value, panicking when absent.
fn attribute<'a>(attributes: &'a [(String, String)], key: &str) -> &'a str {
    let Some((_, value)) = attributes.iter().find(|(name, _)| name == key) else {
        panic!("missing attribute {key} in {attributes:?}");
    };
    value.as_str()
}

/// Parse a count attribute.
fn count_attribute(attributes: &[(String, String)], key: &str) -> usize {
    let raw = attribute(attributes, key);
    match raw.parse::<usize>() {
        Ok(count) => count,
        Err(error) => panic!("attribute {key}={raw:?} is not a count: {error}"),
    }
}

/// Read the three suite totals.
fn suite_totals(attributes: &[(String, String)]) -> (usize, usize, usize) {
    (
        count_attribute(attributes, "tests"),
        count_attribute(attributes, "failures"),
        count_attribute(attributes, "skipped"),
    )
}

/// Read the two testcase attributes.
fn testcase_attributes(attributes: &[(String, String)]) -> (String, String) {
    (
        unescape(attribute(attributes, "name")),
        unescape(attribute(attributes, "classname")),
    )
}

/// Unescape the XML entities the production writer emits.
fn unescape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('&') {
        let Some((before, from_entity)) = rest.split_at_checked(start) else {
            panic!("entity split is valid: {value:?}");
        };
        output.push_str(before);
        let after = from_entity.get(1..).unwrap_or_default();
        let Some(end) = after.find(';') else {
            panic!("unterminated entity in {value:?}");
        };
        let Some((entity, tail)) = after.split_at_checked(end) else {
            panic!("entity split is valid: {value:?}");
        };
        output.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "#xFFFD" => '\u{FFFD}',
            other => panic!("unexpected entity &{other}; in {value:?}"),
        });
        rest = tail.get(1..).unwrap_or_default();
    }
    output.push_str(rest);
    output
}
