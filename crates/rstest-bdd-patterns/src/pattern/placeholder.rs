//! Placeholder metadata built from the kernel scan.
//!
//! The boundary decision for one placeholder lives in
//! [`super::kernel::scan_placeholder`]. This module turns the scan's offsets
//! into the placeholder's name, optional hint and byte span, rejecting the
//! shapes the runtime grammar does not admit: a name that does not start with
//! an ASCII letter or underscore, whitespace before `:` or `}`, an empty or
//! whitespace-containing hint, and non-UTF-8 name or hint bytes. Diagnostics
//! keep their byte positions.

use super::kernel::{PlaceholderScan, scan_name, scan_placeholder, skip_whitespace};
use crate::errors::{PatternError, placeholder_error};

/// Parsed placeholder metadata, including its name, hint, and source span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlaceholderSpec {
    /// Placeholder identifier parsed from the pattern.
    pub name: String,
    /// Optional type hint associated with the placeholder.
    pub hint: Option<String>,
    /// Byte offset of the placeholder's opening brace.
    pub start: usize,
    /// Exclusive byte offset after the placeholder's closing brace.
    pub end: usize,
}

/// Parse a placeholder at `start` and return its exclusive end and metadata.
///
/// # Errors
///
/// Returns a [`PatternError`] for an invalid placeholder, a missing closing
/// brace, or a hint containing a brace or escaped brace.
pub(crate) fn parse_placeholder(
    bytes: &[u8],
    start: usize,
) -> Result<(usize, PlaceholderSpec), PatternError> {
    let invalid = |placeholder: Option<&str>| {
        placeholder_error(
            "invalid placeholder in step pattern",
            start,
            placeholder.map(str::to_owned),
        )
    };
    let pattern = std::str::from_utf8(bytes).map_err(|_| invalid(None))?;
    let spec = match scan_placeholder(bytes, start) {
        PlaceholderScan::Closed { close, hint } => {
            build_spec(pattern, bytes, start, close, hint, &invalid)?
        }
        PlaceholderScan::InvalidHint { .. } => {
            let end = scan_name(bytes, start);
            let name = pattern.get(start.saturating_add(1)..end);
            return Err(invalid(name));
        }
        PlaceholderScan::Unterminated => {
            let end = scan_name(bytes, start);
            let name = pattern.get(start.saturating_add(1)..end);
            return Err(placeholder_error(
                "missing closing '}' for placeholder",
                start,
                name.map(str::to_owned),
            ));
        }
    };
    Ok(spec)
}

/// Build the validated placeholder from a closed scan result.
fn build_spec(
    pattern: &str,
    bytes: &[u8],
    start: usize,
    close: usize,
    hint: Option<(usize, usize)>,
    invalid: &impl Fn(Option<&str>) -> PatternError,
) -> Result<(usize, PlaceholderSpec), PatternError> {
    let first = bytes.get(start.saturating_add(1)).copied();
    if !first.is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_') {
        return Err(invalid(None));
    }
    let end = scan_name(bytes, start);
    let Some(name) = pattern.get(start.saturating_add(1)..end) else {
        return Err(invalid(None));
    };
    let after_whitespace = skip_whitespace(bytes, end);
    let trimmed = pattern.get(after_whitespace..close);
    if after_whitespace != end
        && matches!(trimmed, Some(rest) if rest.starts_with(':') || rest.is_empty())
    {
        return Err(invalid(Some(name)));
    }
    let hint = match hint {
        Some((hint_start, hint_end)) => {
            Some(parse_hint(pattern, hint_start, hint_end, name, invalid)?)
        }
        None => None,
    };
    let end = close.saturating_add(1);
    Ok((
        end,
        PlaceholderSpec {
            name: name.to_owned(),
            hint,
            start,
            end,
        },
    ))
}

/// Validate the hint text between `start` and `end`.
fn parse_hint(
    pattern: &str,
    start: usize,
    end: usize,
    name: &str,
    invalid: &impl Fn(Option<&str>) -> PatternError,
) -> Result<String, PatternError> {
    let Some(hint) = pattern.get(start..end) else {
        return Err(invalid(Some(name)));
    };
    if !is_valid_hint_format(hint) {
        return Err(invalid(Some(name)));
    }
    Ok(hint.to_owned())
}

/// Check whether a parsed hint string satisfies formatting rules.
///
/// Valid hints are non-empty, contain no ASCII whitespace, and avoid braces so
/// they can be embedded directly into generated Rust code.
fn is_valid_hint_format(hint: &str) -> bool {
    !hint.is_empty()
        && !hint.chars().any(|c| c.is_ascii_whitespace())
        && !hint.contains('{')
        && !hint.contains('}')
}

#[cfg(test)]
mod tests {
    //! Unit tests for placeholder validation and diagnostics.

    use super::*;
    use crate::pattern::test_support::{parse_err, parse_ok};

    #[test]
    fn parses_basic_placeholder() {
        let pattern = "{value}";
        let (next, spec) = parse_ok(pattern);
        assert_eq!(next, pattern.len());
        assert_eq!(spec.name, "value");
        assert_eq!(spec.hint, None);
    }

    #[test]
    fn parses_placeholder_with_type_hint() {
        let pattern = "{value:u32}";
        let (next, spec) = parse_ok(pattern);
        assert_eq!(next, pattern.len());
        assert_eq!(spec.name, "value");
        assert_eq!(spec.hint.as_deref(), Some("u32"));
    }

    #[test]
    fn parses_placeholder_with_nested_braces() {
        let pattern = "{outer {inner}}";
        let (next, spec) = parse_ok(pattern);
        assert_eq!(next, pattern.len());
        assert_eq!(spec.name, "outer");
        assert_eq!(spec.hint, None);
    }

    #[test]
    fn errors_on_missing_closing_brace() {
        let err = parse_err("{value");
        assert!(err.to_string().contains("missing closing"));
    }

    #[test]
    fn errors_on_whitespace_before_hint() {
        let err = parse_err("{value :u32}");
        assert!(
            err.to_string()
                .contains("invalid placeholder in step pattern")
        );
    }

    #[test]
    fn rejects_every_ascii_whitespace_before_hint_or_close() {
        for whitespace in [' ', '\t', '\n', '\u{0c}', '\r'] {
            for pattern in [
                format!("{{value{whitespace}:u32}}"),
                format!("{{value{whitespace}}}"),
            ] {
                let err = parse_err(&pattern);
                assert!(
                    err.to_string()
                        .contains("invalid placeholder in step pattern"),
                    "pattern {pattern:?} should be rejected, got: {err}"
                );
            }
        }
    }

    #[test]
    fn validates_hint_format_rules() {
        assert!(is_valid_hint_format("u32"));
        assert!(is_valid_hint_format("serde::JsonValue"));
        assert!(!is_valid_hint_format(""));
        assert!(!is_valid_hint_format("bad hint"));
        assert!(!is_valid_hint_format("{bad"));
        assert!(!is_valid_hint_format("bad}"));
    }

    #[test]
    fn errors_on_hint_with_nested_brace() {
        let err = parse_err("{value:Vec<{u32}>}");
        assert!(err.to_string().contains("invalid placeholder"));
    }

    #[test]
    fn errors_on_hint_with_escaped_brace() {
        let pattern = format!("{{value:{esc}{{hint{esc}}}}}", esc = char::from(b'\\'));
        let err = parse_err(&pattern);
        assert!(err.to_string().contains("invalid placeholder"));
    }
}
