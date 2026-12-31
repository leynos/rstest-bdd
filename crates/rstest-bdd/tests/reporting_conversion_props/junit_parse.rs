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
//! the tokenizer is exact for this writer's output.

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

/// A lexical token of the emitted XML.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token<'a> {
    /// A tag: its name (without `/`), attribute text, and whether it closed
    /// itself.
    Tag {
        /// The tag name as written, including a leading `/` for a closing tag.
        name: &'a str,
        /// The attribute text after the name, with any trailing `/` stripped.
        attributes: &'a str,
        /// Whether the tag ended with `/>`.
        self_closing: bool,
    },
    /// Character data between tags.
    Text(&'a str),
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

/// A child element the parser reads inside a `<testcase>`.
///
/// Passing the element rather than its name keeps every closing tag paired
/// with the opening tag that introduced it by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Element {
    /// A `<skipped>` child.
    Skipped,
    /// A `<failure>` child.
    Failure,
}

impl Element {
    /// The tokenizer's closing-tag spelling for this element.
    fn closing(self) -> &'static str {
        match self {
            Self::Skipped => "/skipped",
            Self::Failure => "/failure",
        }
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

/// Skip an XML declaration when present, returning the remaining document.
fn skip_declaration(document: &str) -> &str {
    let rest = document.trim_start();
    let Some(after) = rest.strip_prefix("<?xml") else {
        return rest;
    };
    let Some(end) = after.find("?>") else {
        panic!("unterminated XML declaration");
    };
    let Some(remaining) = after.get(end + 2..) else {
        panic!("XML declaration ends past the document");
    };
    remaining.trim_start()
}

/// Consume one token from the front of `rest`, returning what follows it.
fn next_token<'a>(rest: &'a str, tokens: &mut Vec<Token<'a>>) -> &'a str {
    if let Some(after) = rest.strip_prefix('<') {
        take_tag(rest, after, tokens)
    } else {
        take_text(rest, tokens)
    }
}

/// Tokenize a tag starting at `<`, returning the text after its `>`.
fn take_tag<'a>(whole: &'a str, after: &'a str, tokens: &mut Vec<Token<'a>>) -> &'a str {
    let Some(end) = after.find('>') else {
        panic!("unterminated tag: {whole:?}");
    };
    let Some(body) = after.get(..end) else {
        panic!("tag ends past the document: {whole:?}");
    };
    let Some(remaining) = after.get(end + 1..) else {
        panic!("tag ends past the document: {whole:?}");
    };
    tokens.push(tag_token(body));
    remaining.trim_start()
}

/// Tokenize character data up to the next `<`, returning the text from it.
fn take_text<'a>(rest: &'a str, tokens: &mut Vec<Token<'a>>) -> &'a str {
    let end = rest.find('<').unwrap_or(rest.len());
    let Some(text) = rest.get(..end) else {
        panic!("text ends past the document: {rest:?}");
    };
    tokens.push(Token::Text(text));
    let Some(remaining) = rest.get(end..) else {
        panic!("text ends past the document: {rest:?}");
    };
    remaining
}

/// Split the document into tags and character data.
fn tokenize(document: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = skip_declaration(document);
    while !rest.is_empty() {
        rest = next_token(rest, &mut tokens);
    }
    tokens
}

/// Build the tag token for the body between `<` and `>`.
fn tag_token(body: &str) -> Token<'_> {
    let self_closing = body.ends_with('/');
    let body = body.strip_suffix('/').unwrap_or(body).trim_end();
    let (name, attributes) = match body.split_once(char::is_whitespace) {
        Some((name, rest)) => (name, rest.trim()),
        None => (body, ""),
    };
    Token::Tag {
        name,
        attributes,
        self_closing,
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
