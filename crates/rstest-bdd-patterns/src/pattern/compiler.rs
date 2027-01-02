//! Convert lexed tokens into anchored regular-expression sources.

use super::lexer::{Token, lex_pattern};
use crate::{
    errors::{PatternError, placeholder_error},
    hint::get_type_pattern,
};

/// Process a single token, appending its regex representation to the output.
///
/// Handles brace depth tracking for stray (non-placeholder) braces. Returns an
/// error when an unmatched closing brace is encountered.
fn process_token(
    token: Token,
    regex: &mut String,
    stray_depth: &mut usize,
) -> Result<(), PatternError> {
    match token {
        Token::Literal(text) => regex.push_str(&regex::escape(&text)),
        Token::Placeholder { hint, .. } => {
            regex.push('(');
            regex.push_str(get_type_pattern(hint.as_deref()));
            regex.push(')');
        }
        Token::OpenBrace { .. } => {
            *stray_depth += 1;
            regex.push_str(&regex::escape("{"));
        }
        Token::CloseBrace { index } => {
            *stray_depth = stray_depth
                .checked_sub(1)
                .ok_or_else(|| unmatched_close_brace_error(index))?;
            regex.push_str(&regex::escape("}"));
        }
    }
    Ok(())
}

/// Create an error describing an unmatched closing brace at a byte position.
fn unmatched_close_brace_error(index: usize) -> PatternError {
    placeholder_error("unmatched closing brace '}' in step pattern", index, None)
}

/// Build an anchored regular expression from lexed pattern tokens.
///
/// # Errors
/// Returns [`PatternError`] when the tokens describe malformed placeholders or
/// unbalanced braces.
///
/// # Examples
/// ```ignore
/// # use rstest_bdd_patterns::build_regex_from_pattern;
/// let regex = build_regex_from_pattern("Given {item}")
///     .expect("example ensures fallible call succeeds");
/// assert_eq!(regex, r"^Given (.+?)$");
/// ```
pub fn build_regex_from_pattern(pat: &str) -> Result<String, PatternError> {
    let tokens = lex_pattern(pat)?;
    build_regex_from_tokens(pat, tokens)
}

/// Build the anchored regular expression from an already-lexed token stream.
///
/// The unmatched-brace check stays here: a closing stray brace fails at its
/// own byte offset, and leftover opening depth fails at `pat.len()`.
pub(crate) fn build_regex_from_tokens(
    pat: &str,
    tokens: Vec<Token>,
) -> Result<String, PatternError> {
    let mut regex = String::with_capacity(pat.len().saturating_mul(2) + 2);
    regex.push('^');
    let mut stray_depth = 0usize;

    for token in tokens {
        process_token(token, &mut regex, &mut stray_depth)?;
    }

    if stray_depth != 0 {
        return Err(placeholder_error(
            "unbalanced braces in step pattern",
            pat.len(),
            None,
        ));
    }

    regex.push('$');
    Ok(regex)
}

#[cfg(test)]
mod tests {
    //! Unit tests for pattern-to-regex compilation.

    use super::*;

    #[test]
    fn builds_regex_for_placeholder_patterns() {
        let regex = match build_regex_from_pattern("I have {count:u32} cukes") {
            Ok(regex) => regex,
            Err(err) => panic!("pattern should compile: {err}"),
        };
        assert_eq!(regex, r"^I have (\d+) cukes$");
    }

    #[test]
    fn errors_when_closing_brace_unmatched() {
        let Err(err) = build_regex_from_pattern("broken}") else {
            panic!("should fail");
        };
        assert!(
            err.to_string()
                .contains("unmatched closing brace '}' in step pattern")
        );
    }

    #[test]
    fn errors_when_open_braces_remain() {
        let Err(err) = build_regex_from_pattern("{open") else {
            panic!("should fail");
        };
        assert!(
            err.to_string()
                .contains("missing closing '}' for placeholder")
        );
    }
}
