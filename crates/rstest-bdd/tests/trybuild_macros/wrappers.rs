//! Wrapper newtypes used by the trybuild macro fixtures and normalizer helpers.
//! They centralize UTF-8 conversions so tests can work with camino paths and
//! expose standard-path views when talking to trybuild.
use std::{borrow::Cow, env, path::Path as StdPath};

use camino::{Utf8Path, Utf8PathBuf};
use the_newtype::Newtype;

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
pub(crate) fn normalize_fixture_paths(input: NormalizerInput<'_>) -> String {
    let text = normalize_target_dir(input);
    map_normalized_lines(NormalizerInput::from(text.as_str()), |line| {
        Cow::Owned(normalize_fixture_path_line(FixturePathLine::from(line)))
    })
}

fn normalize_target_dir(input: NormalizerInput<'_>) -> String {
    let text = input.as_ref();
    env::var_os("CARGO_TARGET_DIR")
        .and_then(|value| value.into_string().ok())
        .map_or_else(
            || text.to_owned(),
            |target_dir| normalize_dir_spelling(text, &target_dir),
        )
}

/// Rewrite a target directory to the shared `$WORKSPACE/target` token.
///
/// Trybuild substitutes its own directory with `$WORKSPACE` before this runs,
/// so the target directory appears in one of several spellings:
///
/// - verbatim, when the value is not under trybuild's directory;
/// - `$WORKSPACE/<value>`, when the value is relative;
/// - `$WORKSPACE/<value relative to the workspace root>`, when the value is absolute and under the
///   root, which is what CI sets.
///
/// Windows also hands the value over with backslashes while the rendered
/// diagnostic uses forward slashes, so every candidate is tried in both
/// separator spellings. The longest candidate is replaced first through a
/// sentinel, so a shorter candidate cannot match text an earlier one
/// produced, and a second pass over normalized text is a no-op.
pub(crate) fn normalize_dir_spelling(text: &str, target_dir: &str) -> String {
    const TOKEN: &str = "$WORKSPACE/target";
    const SENTINEL: char = '\u{0}';
    let candidates = directory_spellings(target_dir);
    // The trybuild form and the verbatim spellings share no prefix, but the
    // verbatim relative spelling can follow a `$WORKSPACE/` prefix, so that
    // form is replaced first and the sentinel protects it from the rest.
    let mut rewritten = text.to_owned();
    for candidate in &candidates {
        if let Some(form) = candidate.strip_prefix("$WORKSPACE/") {
            rewritten = rewritten.replace(&format!("$WORKSPACE/{form}"), &SENTINEL.to_string());
        }
    }
    let mut verbatim: Vec<&String> = candidates
        .iter()
        .filter(|candidate| !candidate.starts_with("$WORKSPACE/"))
        .collect();
    verbatim.sort_by_key(|candidate| std::cmp::Reverse(candidate.len()));
    for candidate in verbatim {
        rewritten = rewritten.replace(candidate.as_str(), &SENTINEL.to_string());
    }
    rewritten.replace(SENTINEL, TOKEN)
}

/// Every spelling of `target_dir` the renderer may produce.
fn directory_spellings(target_dir: &str) -> Vec<String> {
    let value = target_dir.trim_end_matches(['/', '\\']);
    let relative = value.trim_start_matches("./");
    let mut spellings = vec![
        value.to_owned(),
        relative.to_owned(),
        value.replace('\\', "/"),
        value.replace('/', "\\"),
    ];
    // Trybuild renders paths under its own directory relative to `$WORKSPACE`.
    // A relative value appears after the prefix as written; an absolute value
    // under the workspace root appears with the root removed.
    let root = workspace_root();
    for form in spellings.clone() {
        let normalized = form.replace('\\', "/");
        let root_forward = root.replace('\\', "/");
        if let Some(rest) = normalized.strip_prefix(&root_forward) {
            let rest = rest.trim_start_matches('/');
            if !rest.is_empty() {
                spellings.push(format!("$WORKSPACE/{rest}"));
            }
        }
        if !normalized.starts_with('/') && normalized.contains('/') {
            spellings.push(format!("$WORKSPACE/{normalized}"));
        }
    }
    spellings.retain(|spelling| !spelling.is_empty());
    spellings
}

/// The workspace root, two levels above this crate's manifest directory.
fn workspace_root() -> String {
    let manifest = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Utf8Path::parent)
        .map_or_else(|| manifest.to_string(), Utf8Path::to_string)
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
