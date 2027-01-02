//! Wrapper newtypes used by the trybuild macro fixtures and normalizer helpers.
//! They centralize UTF-8 conversions so tests can work with camino paths and
//! expose standard-path views when talking to trybuild.
use std::{borrow::Cow, ffi::OsString, path::Path as StdPath};

use camino::{Utf8Path, Utf8PathBuf};
use the_newtype::Newtype;

#[path = "wrappers/effective_root.rs"]
mod effective_root;
#[path = "wrappers/target_dir.rs"]
mod target_dir;

pub(crate) use effective_root::normalize_effective_target_root;
pub(crate) use target_dir::{normalize_dir_spelling, normalize_target_dir, normalize_target_paths};

macro_rules! owned_str_newtype {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, Newtype, PartialEq)]
        pub(crate) struct $name(pub(crate) String);

        impl ::std::ops::Deref for $name {
            type Target = str;

            fn deref(&self) -> &Self::Target { self.0.as_str() }
        }

        impl ::std::convert::AsRef<str> for $name {
            fn as_ref(&self) -> &str { self.0.as_str() }
        }

        impl<'a> ::std::convert::From<&'a str> for $name {
            fn from(value: &'a str) -> Self { Self(value.to_owned()) }
        }
    };
}

macro_rules! borrowed_str_newtype {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, Newtype, PartialEq)]
        pub(crate) struct $name<'a>(pub(crate) &'a str);

        impl<'a> ::std::ops::Deref for $name<'a> {
            type Target = str;

            fn deref(&self) -> &Self::Target { self.0 }
        }

        impl<'a> ::std::convert::AsRef<str> for $name<'a> {
            fn as_ref(&self) -> &str { self.0 }
        }

        impl<'a> ::std::convert::From<&'a str> for $name<'a> {
            fn from(value: &'a str) -> Self { Self(value) }
        }
    };
}

owned_str_newtype!(MacroFixtureCase);

impl From<MacroFixtureCase> for Utf8PathBuf {
    fn from(value: MacroFixtureCase) -> Self { Self::from(value.0) }
}

impl AsRef<StdPath> for MacroFixtureCase {
    fn as_ref(&self) -> &StdPath { Utf8Path::new(self.0.as_str()).as_std_path() }
}

owned_str_newtype!(UiFixtureCase);

impl From<UiFixtureCase> for Utf8PathBuf {
    fn from(value: UiFixtureCase) -> Self { Self::from(value.0) }
}

impl AsRef<StdPath> for UiFixtureCase {
    fn as_ref(&self) -> &StdPath { Utf8Path::new(self.0.as_str()).as_std_path() }
}

borrowed_str_newtype!(NormalizerInput);

borrowed_str_newtype!(FixturePathLine);

borrowed_str_newtype!(FixtureTestPath);

borrowed_str_newtype!(FixtureStderr);

/// Joins `map` over every line of `text`, preserving a trailing newline.
fn map_normalized_lines(text: NormalizerInput<'_>, map: impl Fn(&str) -> Cow<'_, str>) -> String {
    let value = text.as_ref();
    let mut normalized = value.lines().map(map).collect::<Vec<_>>().join("\n");
    if value.ends_with('\n') {
        normalized.push('\n');
    }
    normalized
}

/// Normalizes fixture paths in trybuild error output by stripping directory
/// prefixes, making assertions platform-independent.
///
/// `target_dir` is the injected `CARGO_TARGET_DIR` value; pass `None` when it
/// is unset or not Unicode. The trybuild runner supplies it at its
/// composition boundary so this function never reads the environment itself.
pub(crate) fn normalize_fixture_paths(
    input: NormalizerInput<'_>,
    target_dir: Option<OsString>,
) -> String {
    let text = normalize_target_dir(input, target_dir);
    map_normalized_lines(NormalizerInput::from(text.as_str()), |line| {
        Cow::Owned(normalize_fixture_path_line(FixturePathLine::from(line)))
    })
}

fn normalize_fixture_path_line(line: FixturePathLine<'_>) -> String {
    const ARROW: &str = "-->";
    let value = line.as_ref();
    let Some((prefix, remainder)) = value.split_once(ARROW) else {
        return value.to_owned();
    };
    let trimmed = remainder.trim_start();
    if trimmed.is_empty() || !trimmed.contains(".rs") {
        return value.to_owned();
    }
    let mut parts = trimmed.splitn(2, ':');
    let path = parts.next().unwrap_or(trimmed);
    let suffix = parts.next();
    let file_name = Utf8Path::new(path).file_name().unwrap_or(path);
    let mut rebuilt = format!("{prefix}{ARROW} ");
    rebuilt.push('$');
    rebuilt.push_str("DIR/");
    rebuilt.push_str(file_name);
    if let Some(rest) = suffix
        && !rest.is_empty()
    {
        rebuilt.push(':');
        rebuilt.push_str(rest);
    }
    rebuilt
}

/// One rendered line of compiler output.
#[derive(Clone, Copy)]
struct OutputLine<'a>(&'a str);

/// The rendered body of a debug-formatted set.
#[derive(Clone, Copy)]
struct DebugSet<'a>(&'a str);

/// Canonicalizes the expected-token set of a Gherkin parse error.
///
/// `gherkin::ParseError` keeps its expected tokens in a `HashSet` and renders
/// them in hash order, which varies between calls. Sorting the rendered
/// tokens keeps snapshots stable whilst retaining the diagnostic text.
pub(crate) fn normalize_gherkin_expected_tokens(input: NormalizerInput<'_>) -> String {
    map_normalized_lines(input, |line| {
        normalize_expected_token_line(OutputLine(line))
    })
}

fn normalize_expected_token_line(line: OutputLine<'_>) -> Cow<'_, str> {
    const MARKER: &str = ": Error at ";
    let OutputLine(text) = line;
    let Some((prefix, rest)) = text.split_once(MARKER) else {
        return Cow::Borrowed(text);
    };
    let Some((position, expected)) = rest.split_once(": {") else {
        return Cow::Borrowed(text);
    };
    let Some(tokens) = expected.strip_suffix('}') else {
        return Cow::Borrowed(text);
    };
    let mut parts = split_expected_tokens(DebugSet(tokens));
    if parts.len() < 2 {
        return Cow::Borrowed(text);
    }
    // Sort on the decoded token text so the order is one the Gherkin parser
    // itself would agree with, rather than one that depends on how the
    // rendering happened to escape a quote.
    parts.sort_unstable_by_key(|left| decoded_token(left));
    Cow::Owned(format!(
        "{prefix}{MARKER}{position}: {{{}}}",
        parts.join(", ")
    ))
}

/// Split a rendered debug set on commas outside string literals.
fn split_expected_tokens(tokens: DebugSet<'_>) -> Vec<&str> {
    let mut splitter = TokenSplitter::default();
    for (index, character) in tokens.0.char_indices() {
        splitter.advance(index, character);
    }
    splitter.finish(tokens)
}

/// Tracks quote state while splitting a rendered debug set on commas.
#[derive(Default)]
struct TokenSplitter {
    start: usize,
    in_string: bool,
    is_escaped: bool,
    parts: Vec<(usize, usize)>,
}

impl TokenSplitter {
    /// Note one character of the set.
    fn advance(&mut self, index: usize, character: char) {
        if self.is_escaped {
            self.is_escaped = false;
            return;
        }
        match character {
            '\\' => self.mark_escape(),
            '"' => self.in_string = !self.in_string,
            ',' => self.split_at(index),
            _ => {}
        }
    }

    /// Start an escape sequence only inside a quoted token.
    fn mark_escape(&mut self) {
        if self.in_string {
            self.is_escaped = true;
        }
    }

    /// End the current part at a comma outside a quoted token.
    fn split_at(&mut self, index: usize) {
        if !self.in_string {
            self.parts.push((self.start, index));
            self.start = index + 1;
        }
    }

    /// Return the trimmed parts, including the final one.
    fn finish(mut self, tokens: DebugSet<'_>) -> Vec<&str> {
        self.parts.push((self.start, tokens.0.len()));
        self.parts
            .into_iter()
            .filter_map(|(start, end)| tokens.0.get(start..end))
            .map(str::trim)
            .collect()
    }
}

/// Strips nightly-only macro backtrace hints from compiler output.
pub(crate) fn strip_nightly_macro_backtrace_hint(input: NormalizerInput<'_>) -> String {
    input.as_ref().replace(
        " (in Nightly builds, run with -Z macro-backtrace for more info)",
        "",
    )
}

/// Collapses a caret underline to a single marker.
///
/// Compiler output underlines an error span with one `^` per column. The
/// number of columns a span covers is a rendering detail: a proc-macro span
/// derived from a parsed token or a call site reports a different extent under
/// Windows than under Linux, and a change to the annotated tokens moves it
/// too. The diagnostic contract is the message and the location, not the
/// width of its underline, so every run of carets becomes one `^`.
pub(crate) fn normalize_caret_underline(input: NormalizerInput<'_>) -> String {
    let text = input.as_ref();
    let mut output = String::with_capacity(text.len());
    let mut in_carets = false;
    for character in text.chars() {
        if character == '^' {
            if !in_carets {
                output.push('^');
                in_carets = true;
            }
        } else {
            in_carets = false;
            output.push(character);
        }
    }
    output
}

/// Replaces the byte counts in source-admission diagnostics with placeholders.
///
/// The compile-fail snapshot for an oversized feature must not encode the
/// current `MAX_FEATURE_RAW_BYTES` value, because a limit change would break
/// the snapshot even though the diagnostic contract is unchanged. Only the
/// concrete numbers are hidden; exact-value assertions live in the macro unit
/// tests.
pub(crate) fn normalize_source_size_limits(input: NormalizerInput<'_>) -> String {
    map_normalized_lines(input, |line| {
        normalize_source_size_limit_line(line).map_or(Cow::Borrowed(line), Cow::Owned)
    })
}

fn normalize_source_size_limit_line(line: &str) -> Option<String> {
    const MARKER: &str = "source is too large: ";
    const LIMIT_MARKER: &str = " bytes exceeds the raw limit ";
    let start = line.find(MARKER)?;
    let after_marker = start + MARKER.len();
    let rest = line.get(after_marker..)?;
    let (len, after_len) = rest.split_once(LIMIT_MARKER)?;
    if len.is_empty() || !len.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let limit_len = after_len.bytes().take_while(u8::is_ascii_digit).count();
    if limit_len == 0 {
        return None;
    }
    let suffix = after_len.get(limit_len..)?;
    let prefix = line.get(..start)?;
    Some(format!(
        "{prefix}{MARKER}<len>{LIMIT_MARKER}<limit>{suffix}"
    ))
}

/// Normalizes stable compiler wording for conditional trait implementations.
pub(crate) fn normalize_conditional_trait_help(input: NormalizerInput<'_>) -> String {
    let text = input.as_ref();
    let mut lines = text.lines().peekable();
    let mut normalized = Vec::new();
    while let Some(line) = lines.next() {
        if should_discard_conditional_trait_help_line(line, lines.peek().copied()) {
            continue;
        }
        normalized.push(normalize_conditional_trait_help_line(line));
    }
    let mut normalized = normalized.join("\n");
    if text.ends_with('\n') {
        normalized.push('\n');
    }
    normalized
}

fn should_discard_conditional_trait_help_line(line: &str, next_line: Option<&str>) -> bool {
    line_contains_stable_requirement(line)
        || (is_requirement_connector(line)
            && next_line.is_some_and(line_contains_stable_requirement))
}

fn line_contains_stable_requirement(line: &str) -> bool {
    line.contains("unsatisfied requirement introduced here:")
}

fn is_requirement_connector(line: &str) -> bool {
    line.trim()
        .strip_prefix('|')
        .and_then(|line| line.strip_suffix('|'))
        .is_some_and(|contents| contents.trim().is_empty())
}

fn normalize_conditional_trait_help_line(line: &str) -> String {
    let normalized = line.replace(
        "StepReturnNormalize<Result<T, E>>` is conditionally implemented for",
        "StepReturnNormalize<Result<T, E>>` is implemented for",
    );
    if normalized.contains("^^^^^^^^") && normalized.contains("--------") {
        normalized.replace('-', "^")
    } else {
        normalized
    }
}

/// The token text with its Rust string escapes resolved.
fn decoded_token(token: &str) -> String {
    let mut decoded = String::with_capacity(token.len());
    let mut characters = token.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            decoded.push(character);
            continue;
        }
        match characters.next() {
            Some('"') => decoded.push('"'),
            // A literal backslash, and a trailing one with nothing left to
            // escape, both decode to a single backslash.
            Some('\\') | None => decoded.push('\\'),
            Some(other) => {
                decoded.push('\\');
                decoded.push(other);
            }
        }
    }
    decoded
}
