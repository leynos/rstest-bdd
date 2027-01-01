//! Source-range reconstruction for the lexer's token stream.
//!
//! `Token::Literal` carries only its unescaped text, so this module derives
//! each token's byte range from the lexer's documented rules: a backslash
//! escape maps two source bytes to one literal character, a doubled brace maps
//! two bytes to one literal brace, and a trailing backslash is one literal
//! byte. `check_token_coverage` compares those ranges against the source and
//! reports any gap, overlap, or out-of-bound range, which is what makes token
//! contiguity and source order testable without adding fields to `Token`.

use rstest_bdd_patterns::pattern::lexer::Token;

/// One token with the byte range it was read from.
#[derive(Debug, PartialEq, Eq)]
pub struct LocatedToken {
    /// The lexer's token.
    pub token: Token,
    /// Inclusive start byte offset in the pattern.
    pub start: usize,
    /// Exclusive end byte offset in the pattern.
    pub end: usize,
}

/// A token stream located on its source, with any uncovered byte ranges.
#[derive(Debug, PartialEq, Eq)]
pub struct TokenCoverage {
    /// Each token with the byte range it was read from, in source order.
    pub located: Vec<LocatedToken>,
    /// Byte ranges between tokens that the lexer skipped.
    pub gaps: Vec<(usize, usize)>,
}

/// A failure to place a token on the source.
#[derive(Debug, PartialEq, Eq)]
pub enum RangeError {
    /// A range was empty, reversed, overlapping the previous token, or past
    /// the end of the source.
    BadRange {
        /// Byte offset the range claimed to start at.
        start: usize,
        /// Byte offset the range claimed to end at.
        end: usize,
    },
    /// A literal token's text does not match the source at the cursor or
    /// consumes a brace or backslash the lexer must emit as its own token.
    LiteralUnescaped {
        /// Source byte offset the literal rune was read from.
        at: usize,
        /// The rune that must not appear unescaped in literal text.
        ch: char,
    },
    /// A brace token's index is not a single `{` or `}` byte in the source.
    BadBrace {
        /// Byte offset the token pointed at.
        index: usize,
        /// The source byte found there, if any.
        found: Option<u8>,
    },
}

/// Advance past one literal rune according to the lexer's escaping rules.
///
/// A literal token may only carry a brace as escaped text (`\{`) or as a
/// doubled brace (`{{`); a single unescaped brace must be its own brace token,
/// so this model rejects a misclassified `Token::Literal("{ 1 }")`.
fn consume_one(source: &str, cursor: usize, ch: char) -> Result<usize, RangeError> {
    let rest = source
        .get(cursor..)
        .ok_or(RangeError::LiteralUnescaped { at: cursor, ch })?;
    if ch == '\\' {
        return consume_backslash(rest, cursor, ch);
    }
    if rest.starts_with('\\') {
        return consume_escaped(rest, cursor, ch);
    }
    if ch == '{' || ch == '}' {
        return consume_brace(rest, cursor, ch);
    }
    consume_plain(rest, cursor, ch)
}

/// Advance past a literal backslash: the escape pair `\\` or one trailing
/// backslash at the very end of the pattern.
///
/// A lone backslash before more source text would have escaped the next
/// character in the lexer, so accepting it as literal text would let the
/// model place a misclassified literal such as `\a` from source `\a}`.
fn consume_backslash(rest: &str, cursor: usize, ch: char) -> Result<usize, RangeError> {
    let bytes = rest.as_bytes();
    if bytes.starts_with(b"\\\\") {
        return Ok(cursor + 2);
    }
    let is_trailing = bytes.first() == Some(&b'\\') && bytes.len() == 1;
    if is_trailing {
        Ok(cursor + 1)
    } else {
        Err(RangeError::LiteralUnescaped { at: cursor, ch })
    }
}

/// Advance past an escaped character `\ch`.
fn consume_escaped(rest: &str, cursor: usize, ch: char) -> Result<usize, RangeError> {
    let escaped = rest.get(1..).and_then(|tail| tail.chars().next());
    match escaped {
        Some(next) if next == ch => Ok(cursor + 1 + ch.len_utf8()),
        _ => Err(RangeError::LiteralUnescaped { at: cursor, ch }),
    }
}

/// Advance past a doubled brace; a single unescaped brace is not literal text.
fn consume_brace(rest: &str, cursor: usize, ch: char) -> Result<usize, RangeError> {
    let doubled = rest.as_bytes().starts_with(&[ch as u8, ch as u8]);
    if doubled {
        Ok(cursor + 2)
    } else {
        Err(RangeError::LiteralUnescaped { at: cursor, ch })
    }
}

/// Advance past one plain literal character.
fn consume_plain(rest: &str, cursor: usize, ch: char) -> Result<usize, RangeError> {
    if rest.starts_with(ch) {
        Ok(cursor + ch.len_utf8())
    } else {
        Err(RangeError::LiteralUnescaped { at: cursor, ch })
    }
}

/// A token stream being located on the source, left to right.
struct CoverageScanner<'source> {
    /// The pattern source being located.
    source: &'source str,
    /// Byte offset just past the last accepted token.
    cursor: usize,
    /// Located tokens accepted so far.
    located: Vec<LocatedToken>,
    /// Byte ranges the lexer skipped between accepted tokens.
    gaps: Vec<(usize, usize)>,
}

impl<'source> CoverageScanner<'source> {
    /// Start a scan at the beginning of the source.
    fn new(source: &'source str) -> Self {
        Self {
            source,
            cursor: 0,
            located: Vec::new(),
            gaps: Vec::new(),
        }
    }

    /// Compute the byte range the lexer rule assigns one token.
    fn range_of(&self, token: &Token) -> Result<(usize, usize), RangeError> {
        match token {
            Token::Literal(text) => self.literal_range(text),
            Token::Placeholder { start, end, .. } => Ok((*start, *end)),
            Token::OpenBrace { index } | Token::CloseBrace { index } => {
                let expected = brace_byte(token);
                let found = self.source.as_bytes().get(*index).copied();
                if found != Some(expected) {
                    return Err(RangeError::BadBrace {
                        index: *index,
                        found,
                    });
                }
                Ok((*index, index + 1))
            }
        }
    }

    /// Walk a literal token's runes from the cursor, honouring escapes.
    fn literal_range(&self, text: &str) -> Result<(usize, usize), RangeError> {
        let mut end = self.cursor;
        for ch in text.chars() {
            end = consume_one(self.source, end, ch)?;
        }
        Ok((self.cursor, end))
    }

    /// Accept one token's range, recording any gap before it.
    fn accept(&mut self, token: &Token, start: usize, end: usize) -> Result<(), RangeError> {
        if !is_ordered_range(start, end, self.cursor, self.source.len()) {
            return Err(RangeError::BadRange { start, end });
        }
        if start > self.cursor {
            self.gaps.push((self.cursor, start));
        }
        self.located.push(LocatedToken {
            token: token.clone(),
            start,
            end,
        });
        self.cursor = end;
        Ok(())
    }

    /// Finish the scan, recording a trailing gap and returning the result.
    fn finish(mut self) -> TokenCoverage {
        if self.cursor < self.source.len() {
            self.gaps.push((self.cursor, self.source.len()));
        }
        TokenCoverage {
            located: self.located,
            gaps: self.gaps,
        }
    }
}

/// Return the source byte a brace token must point at.
fn brace_byte(token: &Token) -> u8 {
    if matches!(token, Token::OpenBrace { .. }) {
        b'{'
    } else {
        b'}'
    }
}

/// Return whether a range is non-empty, in bounds and not behind the cursor.
fn is_ordered_range(start: usize, end: usize, cursor: usize, source_len: usize) -> bool {
    start >= cursor && end > start && end <= source_len
}

/// Locate every token on the source and return the gaps between them.
///
/// Returns `Err` on the first token whose recorded range does not match the
/// source, so a caller can assert a specific mismatch rather than only that
/// the gap list is non-empty.
pub fn check_token_coverage(source: &str, tokens: &[Token]) -> Result<TokenCoverage, RangeError> {
    let mut scanner = CoverageScanner::new(source);
    for token in tokens {
        let (start, end) = scanner.range_of(token)?;
        scanner.accept(token, start, end)?;
    }
    Ok(scanner.finish())
}
