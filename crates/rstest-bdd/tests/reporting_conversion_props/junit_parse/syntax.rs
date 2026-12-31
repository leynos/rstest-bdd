//! Tokenizer for the `JUnit` documents the production writer emits.
//!
//! Split from the parser so each file stays inside the repository's source
//! budget. The writer escapes `<` and `>` inside text and attributes, so
//! neither character can appear in content and tokenizing on them is exact for
//! this writer's output.

/// A lexical token of the emitted XML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Token<'a> {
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

/// A child element the parser reads inside a `<testcase>`.
///
/// Passing the element rather than its name keeps every closing tag paired
/// with the opening tag that introduced it by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Element {
    /// A `<skipped>` child.
    Skipped,
    /// A `<failure>` child.
    Failure,
}

impl Element {
    /// The tokenizer's closing-tag spelling for this element.
    pub(super) fn closing(self) -> &'static str {
        match self {
            Self::Skipped => "/skipped",
            Self::Failure => "/failure",
        }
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
pub(super) fn tokenize(document: &str) -> Vec<Token<'_>> {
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
