//! Loop-step lemmas for the escape-aware scanner.
//!
//! Each lemma is the step case of the `escaped_at` and `separators_prefix`
//! definitions for one byte classification. The production scanner's loop
//! body calls them, so the loop invariant `escaped == escaped_at(...)` and
//! `separators_match(...)` hold after every iteration.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, verus};

use crate::spec::{
    escaped_at, is_pipe_at, lemma_to_usize, separators_match, separators_of, separators_prefix,
    strictly_ascending, to_usize, within_row,
};

verus! {

/// An escaped byte clears the parity and adds no separator.
pub proof fn lemma_escaped_true_step(bytes: Seq<u8>, i: int, recorded: Seq<usize>)
    requires
        0 <= i < bytes.len(),
        escaped_at(bytes, i),
        separators_match(bytes, i, recorded),
    ensures
        !escaped_at(bytes, i + 1),
        separators_match(bytes, i + 1, recorded),
{
    // `escaped_at(bytes, i)` means the previous byte was a backslash, so the
    // byte at `i` is consumed as an escape and cannot be a real separator.
    assert(!is_pipe_at(bytes, i) || escaped_at(bytes, i));
    assert(separators_prefix(bytes, i + 1) == separators_prefix(bytes, i));
}

/// A backslash sets the parity and adds no separator.
pub proof fn lemma_backslash_step(bytes: Seq<u8>, i: int, recorded: Seq<usize>)
    requires
        0 <= i < bytes.len(),
        bytes[i] == 92u8,
        !escaped_at(bytes, i),
        separators_match(bytes, i, recorded),
    ensures
        escaped_at(bytes, i + 1),
        separators_match(bytes, i + 1, recorded),
{
    assert(separators_prefix(bytes, i + 1) == separators_prefix(bytes, i));
}

/// An unescaped pipe clears the parity and appends itself.
pub proof fn lemma_pipe_step(bytes: Seq<u8>, i: int, recorded: Seq<usize>)
    requires
        0 <= i < bytes.len(),
        bytes[i] == 124u8,
        !escaped_at(bytes, i),
        separators_match(bytes, i, recorded),
    ensures
        !escaped_at(bytes, i + 1),
        separators_match(bytes, i + 1, recorded.push(to_usize(i))),
{
    assert(separators_prefix(bytes, i + 1)
        == separators_prefix(bytes, i).push(to_usize(i)));
}

/// Any other byte clears the parity and adds no separator.
pub proof fn lemma_other_step(bytes: Seq<u8>, i: int, recorded: Seq<usize>)
    requires
        0 <= i < bytes.len(),
        bytes[i] != 92u8,
        bytes[i] != 124u8,
        !escaped_at(bytes, i),
        separators_match(bytes, i, recorded),
    ensures
        !escaped_at(bytes, i + 1),
        separators_match(bytes, i + 1, recorded),
{
    assert(separators_prefix(bytes, i + 1) == separators_prefix(bytes, i));
}

/// The recorded separator list is no longer than the prefix visited so far.
pub proof fn lemma_prefix_len(bytes: Seq<u8>, i: int)
    requires
        0 <= i <= bytes.len(),
    ensures
        separators_prefix(bytes, i).len() <= i,
    decreases i,
{
    if i > 0 {
        lemma_prefix_len(bytes, i - 1);
        let earlier = separators_prefix(bytes, i - 1);
        let next = separators_prefix(bytes, i);
        if is_pipe_at(bytes, i - 1) && !escaped_at(bytes, i - 1) {
            assert(next == earlier.push(to_usize(i - 1)));
        } else {
            assert(next == earlier);
        }
    }
}

/// The recorded separator list is strictly ascending and in bounds.
pub proof fn lemma_prefix_properties(bytes: Seq<u8>, i: int)
    requires
        0 <= i <= bytes.len(),
        bytes.len() <= usize::MAX as int,
    ensures
        strictly_ascending(separators_prefix(bytes, i)),
        within_row(separators_prefix(bytes, i), i),
    decreases i,
{
    if i > 0 {
        lemma_prefix_properties(bytes, i - 1);
        lemma_prefix_len(bytes, i - 1);
        let earlier = separators_prefix(bytes, i - 1);
        let next = separators_prefix(bytes, i);
        if is_pipe_at(bytes, i - 1) && !escaped_at(bytes, i - 1) {
            lemma_to_usize(i - 1);
            assert(next == earlier.push(to_usize(i - 1)));
            assert(next.len() == earlier.len() + 1);
            assert((to_usize(i - 1) as int) == i - 1);
            let last: int = earlier.len() as int;
            if last > 0 {
                assert((earlier[last - 1] as int) < ((i - 1) as int));
            }
            assert forall|k: int| 0 <= k < next.len() - 1
                implies (#[trigger] next[k] as int) < (next[k + 1] as int) by {
                if k < earlier.len() - 1 {
                    assert(next[k] == earlier[k]);
                    assert(next[k + 1] == earlier[k + 1]);
                } else if k == earlier.len() - 1 {
                    assert(next[k] == earlier[k]);
                    assert(next[k + 1] == to_usize(i - 1));
                }
            }
            assert forall|k: int| 0 <= k < next.len()
                implies 0 <= (#[trigger] next[k] as int) < i by {
                if k < earlier.len() {
                    assert(next[k] == earlier[k]);
                } else {
                    assert(next[k] == to_usize(i - 1));
                }
            }
        } else {
            assert(next == earlier);
        }
    }
}

/// A row's separator count never exceeds its byte length.
pub proof fn lemma_separator_bound(bytes: Seq<u8>)
    requires
        bytes.len() <= usize::MAX as int,
    ensures
        separators_of(bytes).len() <= bytes.len() as int,
{
    lemma_prefix_len(bytes, bytes.len() as int);
}

}
