//! Seeded negative control N3: the hint scan reports an off-by-one close.
//!
//! Copies the real verified scan twin and reports `close` one byte past the
//! closing brace in the hint branch. The reported boundary then names a byte
//! that is not `}` (or is out of bounds), so `scan_contract` fails.

use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec};
use vstd::view::View;

verus! {

/// Byte value of an opening brace.
const OPEN_BRACE: u8 = b'{';
/// Byte value of a closing brace.
const CLOSE_BRACE: u8 = b'}';
/// Byte value separating a placeholder name from its type hint.
const COLON: u8 = b':';
/// Byte value of an ASCII backslash.
const BACKSLASH: u8 = b'\\';

pub use crate::kernel::PlaceholderScan;

pub use crate::kernel::HintScan;

/// Return whether `byte` may continue a placeholder name.
pub fn is_name_byte(byte: u8) -> (result: bool)
    ensures
        result == ((b'A' <= byte && byte <= b'Z')
            || (b'a' <= byte && byte <= b'z')
            || (b'0' <= byte && byte <= b'9')
            || byte == b'_'),
{
    (b'A'..=b'Z').contains(&byte)
        || (b'a'..=b'z').contains(&byte)
        || (b'0'..=b'9').contains(&byte)
        || byte == b'_'
}

/// Return whether `byte` is ASCII whitespace.
pub fn is_ascii_whitespace(byte: u8) -> (result: bool)
    ensures
        result == (byte == b' '
            || byte == b'\t'
            || byte == b'\n'
            || byte == 0x0c
            || byte == b'\r'),
{
    byte == b' ' || byte == b'\t' || byte == b'\n' || byte == 0x0c || byte == b'\r'
}

/// Advance past the name run that starts after `start`.
pub fn scan_name(bytes: &[u8], start: usize) -> (result: usize)
    requires (start as int) < (bytes@.len() as int),
    ensures crate::spec::scan_name_contract(bytes@, start as int, result as int),
{
    proof! {
        let n: int = bytes@.len() as int;
        assert(n == bytes.len() as int);
        assert(n <= usize::MAX as int);
        let s0: int = start as int;
        assert(s0 < n);
        assert(s0 < usize::MAX as int);
        assert(start < usize::MAX);
    }
    let mut index = start.saturating_add(1);
    proof! {
        assert(index == start + 1);
        assert(start < usize::MAX);
        assert((start as int) < (index as int));
        crate::spec::braces_absent_init(bytes@, start as int);
        crate::spec::name_prefix_init(bytes@, start as int);
    }
    #[verus_spec(
        invariant
            (start as int) < (index as int),
            (index as int) <= (bytes@.len() as int),
            crate::spec::scan_name_prefix(bytes@, start as int, index as int),
            crate::spec::braces_absent(bytes@, start as int, index as int),
        decreases bytes.len() - index,
    )]
    while index < bytes.len() && is_name_byte(bytes[index]) {
        proof! {
            assert((index as int) < (bytes@.len() as int));
            assert(index < usize::MAX);
            crate::kernel_lemmas::lemma_scan_name_prefix_step(bytes@, start as int, index as int);
        }
        index += 1;
    }
    index
}

/// Skip ASCII whitespace at or after `index`.
pub fn skip_whitespace(bytes: &[u8], index: usize) -> (result: usize)
    requires (index as int) <= (bytes@.len() as int),
    ensures crate::spec::skip_whitespace_contract(bytes@, index as int, result as int),
{
    proof! {
        let n: int = bytes@.len() as int;
        assert(n == bytes.len() as int);
        assert(n <= usize::MAX as int);
        let i0: int = index as int;
        assert(i0 <= n);
    }
    let mut cursor = index;
    #[verus_spec(
        invariant
            (index as int) <= (cursor as int),
            (cursor as int) <= (bytes@.len() as int),
            crate::spec::skip_ws_prefix(bytes@, index as int, cursor as int),
        decreases bytes.len() - cursor,
    )]
    while cursor < bytes.len() && is_ascii_whitespace(bytes[cursor]) {
        proof! {
            assert((cursor as int) < (bytes@.len() as int));
            assert(cursor < usize::MAX);
            crate::kernel_lemmas::lemma_skip_ws_prefix_step(bytes@, index as int, cursor as int);
        }
        cursor += 1;
    }
    cursor
}

/// Scan a colon-led hint that starts just after `colon`.
pub fn scan_hint(bytes: &[u8], colon: usize) -> (result: HintScan)
    requires (colon as int) < (bytes@.len() as int),
    ensures crate::spec::hint_contract(bytes@, colon as int, result),
{
    proof! {
        let n: int = bytes@.len() as int;
        assert(n == bytes.len() as int);
        assert(n <= usize::MAX as int);
        let c0: int = colon as int;
        assert(c0 < n);
        assert(c0 < usize::MAX as int);
    }
    let hint_start = colon.saturating_add(1);
    let mut cursor = hint_start;
    proof! {
        assert((bytes@.len() as int) <= usize::MAX as int);
        assert((colon as int) < (bytes@.len() as int));
        assert(colon < usize::MAX);
        assert(hint_start as int == colon as int + 1);
    }
    #[verus_spec(
        invariant
            (hint_start as int) <= (cursor as int),
            (cursor as int) <= (bytes@.len() as int),
            (hint_start as int) == (colon as int) + 1,
            crate::spec::hint_prefix_clean(bytes@, hint_start as int, cursor as int),
        decreases bytes.len() - cursor,
    )]
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        proof! {
            assert(bytes@[cursor as int] == byte);
        }
        if byte == CLOSE_BRACE {
            return HintScan::Closed {
                start: hint_start,
                close: cursor + 1,
            };
        }
        if byte == OPEN_BRACE {
            proof! {
                crate::kernel_lemmas::lemma_hint_invalid_open(bytes@, hint_start as int, cursor as int);
            }
            return HintScan::Invalid { at: cursor };
        }
        if byte == BACKSLASH
            && matches!(
                bytes.get(cursor.saturating_add(1)),
                Some(&OPEN_BRACE) | Some(&CLOSE_BRACE)
            )
        {
            proof! {
                assert(bytes@[cursor as int] == b'\\');
                let next = bytes@[cursor as int + 1];
                assert(next == b'{' || next == b'}');
                assert(cursor + 1 < bytes.len());
                assert(cursor as int + 1 < bytes@.len() as int);
                crate::kernel_lemmas::lemma_hint_invalid_escape(bytes@, hint_start as int, cursor as int);
            }
            return HintScan::Invalid { at: cursor };
        }
        proof! {
            // The three branches above already proved `byte` is not a brace
            // and not a backslash followed by an open or close brace; any
            // remaining backslash is an ordinary ``\\`` because it cannot
            // precede `{` or `}` in this branch.
            assert(byte != b'\\'
                || cursor + 1 >= bytes.len()
                || (bytes@[cursor as int + 1] != b'{' && bytes@[cursor as int + 1] != b'}'));
            crate::kernel_lemmas::lemma_hint_prefix_clean_step(bytes@, hint_start as int, cursor as int);
            assert(cursor < usize::MAX);
        }
        cursor += 1;
    }
    HintScan::Unterminated
}

/// Find the hint-free body's closing brace, balancing nested `{` and `}`.
pub fn scan_balanced_body(bytes: &[u8], start: usize) -> (result: PlaceholderScan)
    requires (start as int) <= (bytes@.len() as int),
    ensures crate::spec::balanced_contract(bytes@, start as int, result),
{
    let mut cursor = start;
    let mut depth: usize = 0;
    #[verus_spec(
        invariant
            (start as int) <= (cursor as int),
            (cursor as int) <= (bytes@.len() as int),
            (depth as int) == crate::spec::balance(bytes@, start as int, cursor as int),
            crate::spec::balance_nonnegative(bytes@, start as int, cursor as int),
            crate::spec::no_early_close(bytes@, start as int, cursor as int),
        decreases bytes.len() - cursor,
    )]
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        proof! {
            assert((cursor as int) < (bytes@.len() as int));
            assert(cursor < usize::MAX);
            assert((depth as int) == crate::spec::balance(bytes@, start as int, cursor as int));
            crate::kernel_lemmas::lemma_balance_upper(bytes@, start as int, cursor as int);
            assert((depth as int) <= (cursor as int) - (start as int));
            assert((depth as int) < (bytes@.len() as int));
        }
        if byte == OPEN_BRACE {
            proof! {
                crate::kernel_lemmas::lemma_push_open(bytes@, start as int, cursor as int);
            }
            depth = depth.saturating_add(1);
        } else if byte == CLOSE_BRACE {
            if depth == 0 {
                proof! {
                    crate::kernel_lemmas::lemma_close_at_zero(bytes@, start as int, cursor as int);
                }
                return PlaceholderScan::Closed {
                    close: cursor,
                    hint: None,
                };
            }
            proof! {
                assert((cursor as int) < (bytes@.len() as int));
                crate::kernel_lemmas::lemma_push_close_positive(bytes@, start as int, cursor as int);
            }
            depth = depth.saturating_sub(1);
        } else {
            proof! {
                crate::kernel_lemmas::lemma_push_other(bytes@, start as int, cursor as int);
            }
        }
        cursor += 1;
        proof! {
            assert((depth as int) == crate::spec::balance(bytes@, start as int, cursor as int));
        }
    }
    PlaceholderScan::Unterminated
}

/// Locate the closing brace of one placeholder, starting at its opening brace.
pub fn scan_placeholder(bytes: &[u8], start: usize) -> (result: PlaceholderScan)
    requires
        (start as int) < (bytes@.len() as int),
        bytes@[start as int] == b'{',
    ensures crate::spec::scan_contract(bytes@, start as int, result),
{
    let name_end = scan_name(bytes, start);
    let after_whitespace = skip_whitespace(bytes, name_end);
    if bytes.get(after_whitespace).copied() != Some(COLON) {
        let result = scan_balanced_body(bytes, after_whitespace);
        proof! {
            assert((after_whitespace as int) <= (bytes@.len() as int));
            if after_whitespace < bytes.len() {
                assert(bytes@[after_whitespace as int] != b':');
            }
            crate::kernel_lemmas::lemma_prefix_brace_free(bytes@, start as int, name_end as int, after_whitespace as int);
            crate::kernel_lemmas::lemma_body_conjunction(bytes@, start as int, name_end as int, after_whitespace as int, result);
        }
        return result;
    }
    let result = scan_hint(bytes, after_whitespace);
    proof! {
        assert(after_whitespace < bytes.len());
        assert(bytes@[after_whitespace as int] == b':');
        crate::kernel_lemmas::lemma_hint_case(bytes@, start as int, name_end as int, after_whitespace as int, result);
    }
    match result {
        HintScan::Closed { start: hint_start, close } => PlaceholderScan::Closed {
            close,
            hint: Some((hint_start, close)),
        },
        HintScan::Invalid { at } => PlaceholderScan::InvalidHint { at },
        HintScan::Unterminated => PlaceholderScan::Unterminated,
    }
}


}
