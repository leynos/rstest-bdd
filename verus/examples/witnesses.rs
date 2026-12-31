//! Non-vacuity witnesses for the scanner specifications.
//!
//! Each witness unfolds the separator recursion on a concrete row, showing the
//! defined classes are non-empty and the recursion produces the expected
//! separators. The escape-run witnesses cover both odd and even backslash
//! runs, and the multibyte witness covers byte offsets past two-byte scalars.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, verus};
use vstd::seq::seq;

use crate::spec::{
    escaped_at, is_pipe_at, lemma_to_usize, separators_of, separators_prefix, to_usize,
};

verus! {

/// A plain framed row yields exactly its three separators.
proof fn witness_framed_row() {
    let bytes: Seq<u8> = seq![124u8, 32u8, 97u8, 32u8, 124u8, 32u8, 98u8, 32u8, 124u8];
    assert(is_pipe_at(bytes, 0));
    assert(!is_pipe_at(bytes, 1));
    assert(!is_pipe_at(bytes, 2));
    assert(!is_pipe_at(bytes, 3));
    assert(is_pipe_at(bytes, 4));
    assert(!is_pipe_at(bytes, 5));
    assert(!is_pipe_at(bytes, 6));
    assert(!is_pipe_at(bytes, 7));
    assert(is_pipe_at(bytes, 8));
    assert(!escaped_at(bytes, 0));
    assert(!escaped_at(bytes, 4));
    assert(!escaped_at(bytes, 8));
    lemma_to_usize(0);
    lemma_to_usize(4);
    lemma_to_usize(8);
    assert(separators_prefix(bytes, 1)
        == separators_prefix(bytes, 0).push(to_usize(0)));
    assert(separators_prefix(bytes, 2) == separators_prefix(bytes, 1));
    assert(separators_prefix(bytes, 3) == separators_prefix(bytes, 2));
    assert(separators_prefix(bytes, 4) == separators_prefix(bytes, 3));
    assert(separators_prefix(bytes, 5)
        == separators_prefix(bytes, 4).push(to_usize(4)));
    assert(separators_prefix(bytes, 6) == separators_prefix(bytes, 5));
    assert(separators_prefix(bytes, 7) == separators_prefix(bytes, 6));
    assert(separators_prefix(bytes, 8) == separators_prefix(bytes, 7));
    assert(separators_prefix(bytes, 9)
        == separators_prefix(bytes, 8).push(to_usize(8)));
    assert(separators_prefix(bytes, 9).len() == 3);
    assert(separators_prefix(bytes, 9)[0] == to_usize(0));
    assert(separators_prefix(bytes, 9)[1] == to_usize(4));
    assert(separators_prefix(bytes, 9)[2] == to_usize(8));
    assert(separators_of(bytes) =~= seq![0usize, 4usize, 8usize]);
}

/// Odd and even backslash runs invert the parity of the following pipe.
proof fn witness_escape_runs() {
    let odd: Seq<u8> = seq![124u8, 92u8, 124u8, 124u8];
    assert(!escaped_at(odd, 0));
    assert(!escaped_at(odd, 1));
    assert(escaped_at(odd, 2));
    assert(!escaped_at(odd, 3));
    assert(is_pipe_at(odd, 0));
    assert(!is_pipe_at(odd, 1));
    assert(is_pipe_at(odd, 2));
    assert(is_pipe_at(odd, 3));
    lemma_to_usize(0);
    lemma_to_usize(3);
    assert(separators_prefix(odd, 1)
        == separators_prefix(odd, 0).push(to_usize(0)));
    assert(separators_prefix(odd, 2) == separators_prefix(odd, 1));
    assert(separators_prefix(odd, 3) == separators_prefix(odd, 2));
    assert(separators_prefix(odd, 4)
        == separators_prefix(odd, 3).push(to_usize(3)));
    assert(separators_of(odd) =~= seq![0usize, 3usize]);

    let even: Seq<u8> = seq![124u8, 92u8, 92u8, 124u8, 124u8];
    assert(!escaped_at(even, 0));
    assert(!escaped_at(even, 1));
    assert(escaped_at(even, 2));
    assert(!escaped_at(even, 3));
    assert(!escaped_at(even, 4));
    assert(is_pipe_at(even, 0));
    assert(!is_pipe_at(even, 1));
    assert(!is_pipe_at(even, 2));
    assert(is_pipe_at(even, 3));
    assert(is_pipe_at(even, 4));
    lemma_to_usize(0);
    lemma_to_usize(3);
    lemma_to_usize(4);
    assert(separators_prefix(even, 1)
        == separators_prefix(even, 0).push(to_usize(0)));
    assert(separators_prefix(even, 2) == separators_prefix(even, 1));
    assert(separators_prefix(even, 3) == separators_prefix(even, 2));
    assert(separators_prefix(even, 4)
        == separators_prefix(even, 3).push(to_usize(3)));
    assert(separators_prefix(even, 5)
        == separators_prefix(even, 4).push(to_usize(4)));
    assert(separators_of(even) =~= seq![0usize, 3usize, 4usize]);
}

/// Multibyte text is scanned bytewise: a two-byte scalar moves offsets but
/// not the separator count.
proof fn witness_multibyte_row() {
    // "| é |" in UTF-8: pipe, space, C3 A9, space, pipe.
    let bytes: Seq<u8> = seq![124u8, 32u8, 195u8, 169u8, 32u8, 124u8];
    assert(is_pipe_at(bytes, 0));
    assert(!is_pipe_at(bytes, 1));
    assert(!is_pipe_at(bytes, 2));
    assert(!is_pipe_at(bytes, 3));
    assert(!is_pipe_at(bytes, 4));
    assert(is_pipe_at(bytes, 5));
    assert(!escaped_at(bytes, 0));
    assert(!escaped_at(bytes, 5));
    lemma_to_usize(0);
    lemma_to_usize(5);
    assert(separators_prefix(bytes, 1)
        == separators_prefix(bytes, 0).push(to_usize(0)));
    assert(separators_prefix(bytes, 2) == separators_prefix(bytes, 1));
    assert(separators_prefix(bytes, 3) == separators_prefix(bytes, 2));
    assert(separators_prefix(bytes, 4) == separators_prefix(bytes, 3));
    assert(separators_prefix(bytes, 5) == separators_prefix(bytes, 4));
    assert(separators_prefix(bytes, 6)
        == separators_prefix(bytes, 5).push(to_usize(5)));
    assert(separators_prefix(bytes, 6).len() == 2);
    assert(separators_prefix(bytes, 6)[0] == to_usize(0));
    assert(separators_prefix(bytes, 6)[1] == to_usize(5));
    assert(separators_prefix(bytes, 6) =~= seq![0usize, 5usize]);
}

}
