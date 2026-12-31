//! Cell-span ordering lemmas for the scanner's `cell_spans` output.
//!
//! The production `cell_spans` output is the trimmed span of the bytes
//! strictly between each adjacent pair of recorded separators. The lemmas
//! here prove a span sits between its separators, so the spans are ordered,
//! disjoint, and inside the row, and relate the number of adjacent pairs to
//! the logical width under framing.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, verus};

use crate::spec::{
    cell_width_from, escaped_at, is_pipe_at, ordered_spans, separators_of, separators_prefix,
    strictly_ascending, within_row,
};

verus! {

/// Whether `bytes[i]` is ASCII space or tab.
pub open spec fn is_padding_at(bytes: Seq<u8>, i: int) -> bool {
    0 <= i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t')
}

/// Skip ASCII space and tab padding from the left of `start..end`.
pub open spec fn trim_left(bytes: Seq<u8>, start: int, end: int) -> int
    decreases end - start,
{
    if start < end && is_padding_at(bytes, start) {
        trim_left(bytes, start + 1, end)
    } else {
        start
    }
}

/// Skip ASCII space and tab padding from the right of `start..end`.
pub open spec fn trim_right(bytes: Seq<u8>, start: int, end: int) -> int
    decreases end - start,
{
    if end > start && is_padding_at(bytes, end - 1) {
        trim_right(bytes, start, end - 1)
    } else {
        end
    }
}

/// Span of the cell between two adjacent separators.
///
/// An empty cell (adjacent separators) collapses onto the closing separator.
/// Otherwise the span is the bytes strictly between the separators, trimmed
/// of ASCII space and tab padding.
pub open spec fn cell_span(bytes: Seq<u8>, left: int, right: int) -> (int, int) {
    if right <= left + 1 {
        (right, right)
    } else {
        let trimmed_left = trim_left(bytes, left + 1, right);
        (trimmed_left, trim_right(bytes, trimmed_left, right))
    }
}

/// Cell spans produced from the first `n` separators of `recorded`.
pub open spec fn spans_up_to(
    bytes: Seq<u8>,
    recorded: Seq<usize>,
    n: int,
) -> Seq<(int, int)>
    decreases n,
{
    if n < 2 {
        Seq::<(int, int)>::empty()
    } else {
        spans_up_to(bytes, recorded, n - 1).push(cell_span(
            bytes,
            recorded[n - 2] as int,
            recorded[n - 1] as int,
        ))
    }
}

/// All cell spans produced from a separator list.
pub open spec fn spans_from(bytes: Seq<u8>, recorded: Seq<usize>) -> Seq<(int, int)> {
    spans_up_to(bytes, recorded, recorded.len() as int)
}

/// Trimming never moves the left boundary past the right one.
pub proof fn lemma_trim_bounds(bytes: Seq<u8>, left: int, right: int)
    requires
        0 <= left <= right <= bytes.len(),
    ensures
        left <= trim_left(bytes, left, right),
        trim_left(bytes, left, right) <= right,
        trim_left(bytes, left, right)
            <= trim_right(bytes, trim_left(bytes, left, right), right),
        trim_right(bytes, trim_left(bytes, left, right), right) <= right,
    decreases right - left,
{
    if left < right && is_padding_at(bytes, left) {
        lemma_trim_bounds(bytes, left + 1, right);
    } else {
        lemma_trim_right_bounds(bytes, left, right);
    }
}

/// Trimming from the right never moves the boundary below the left one.
proof fn lemma_trim_right_bounds(bytes: Seq<u8>, start: int, end: int)
    requires
        0 <= start <= end <= bytes.len(),
    ensures
        start <= trim_right(bytes, start, end),
        trim_right(bytes, start, end) <= end,
    decreases end - start,
{
    if end > start && is_padding_at(bytes, end - 1) {
        lemma_trim_right_bounds(bytes, start, end - 1);
    }
}

/// One cell span between adjacent separators lies between them.
pub proof fn lemma_cell_span_bounds(bytes: Seq<u8>, left: int, right: int)
    requires
        0 <= left < right < bytes.len(),
    ensures
        left <= cell_span(bytes, left, right).0,
        cell_span(bytes, left, right).0 <= cell_span(bytes, left, right).1,
        cell_span(bytes, left, right).1 <= right,
    decreases 0int,
{
    if right <= left + 1 {
        assert(cell_span(bytes, left, right) == (right, right));
    } else {
        lemma_trim_bounds(bytes, left + 1, right);
    }
}

/// The number of spans for the first `n` separators.
pub proof fn lemma_spans_up_to_len(
    bytes: Seq<u8>,
    recorded: Seq<usize>,
    n: int,
)
    requires
        0 <= n <= recorded.len() as int,
    ensures
        spans_up_to(bytes, recorded, n).len() == if n >= 1 { n - 1 } else { 0 },
    decreases n,
{
    if n >= 2 {
        lemma_spans_up_to_len(bytes, recorded, n - 1);
    }
}

/// Two separator sequences with a common prefix of length `m` have the same
/// spans over that prefix.
pub proof fn lemma_spans_up_to_prefix(
    bytes: Seq<u8>,
    recorded: Seq<usize>,
    taken: Seq<usize>,
    m: int,
)
    requires
        0 <= m <= recorded.len() as int,
        taken == recorded.take(m),
    ensures
        spans_up_to(bytes, recorded, m) == spans_up_to(bytes, taken, m),
    decreases m,
{
    if m < 2 {
        assert(spans_up_to(bytes, recorded, m) =~= Seq::<(int, int)>::empty());
        assert(spans_up_to(bytes, taken, m) =~= Seq::<(int, int)>::empty());
    } else {
        let left = spans_up_to(bytes, recorded, m - 1);
        let right = spans_up_to(bytes, taken, m - 1);
        let sub_taken = taken.take(m - 1);
        assert(sub_taken == recorded.take(m - 1));
        lemma_spans_up_to_prefix(bytes, recorded, sub_taken, m - 1);
        lemma_spans_up_to_prefix(bytes, taken, sub_taken, m - 1);
        assert(left == right);
        assert(recorded[m - 2] == taken[m - 2]);
        assert(recorded[m - 1] == taken[m - 1]);
        assert(spans_up_to(bytes, recorded, m)
            == left.push(cell_span(
                bytes,
                recorded[m - 2] as int,
                recorded[m - 1] as int,
            )));
        assert(spans_up_to(bytes, taken, m)
            == right.push(cell_span(
                bytes,
                taken[m - 2] as int,
                taken[m - 1] as int,
            )));
    }
}

/// The `k`th span is the cell between separators `k` and `k + 1`.
pub proof fn lemma_spans_index(
    bytes: Seq<u8>,
    recorded: Seq<usize>,
    k: int,
)
    requires
        0 <= k < recorded.len() - 1,
    ensures
        spans_from(bytes, recorded)[k]
            == cell_span(
                bytes,
                recorded[k] as int,
                recorded[k + 1] as int,
            ),
    decreases recorded.len(),
{
    let n: int = recorded.len() as int;
    lemma_spans_up_to_len(bytes, recorded, n);
    if n == 2 {
        let spans = spans_from(bytes, recorded);
        assert(spans == spans_up_to(bytes, recorded, 1).push(cell_span(
            bytes,
            recorded[0] as int,
            recorded[1] as int,
        )));
        assert(spans_up_to(bytes, recorded, 1) =~= Seq::<(int, int)>::empty());
        assert(spans.len() == 1);
        assert(spans[0] == cell_span(bytes, recorded[0] as int, recorded[1] as int));
    } else {
        assert(n > 2);
        let shorter = recorded.drop_last();
        let spans = spans_from(bytes, recorded);
        let earlier_spans = spans_from(bytes, shorter);
        if k == n - 2 {
            lemma_spans_up_to_len(bytes, recorded, n - 1);
            assert(spans == spans_up_to(bytes, recorded, n - 1).push(cell_span(
                bytes,
                recorded[n - 2] as int,
                recorded[n - 1] as int,
            )));
            assert(spans_up_to(bytes, recorded, n - 1).len() == n - 2);
            assert(spans.len() == n - 1);
            assert(spans[n - 2]
                == cell_span(bytes, recorded[n - 2] as int, recorded[n - 1] as int));
        } else {
            assert(k < n - 2);
            lemma_spans_up_to_len(bytes, recorded, n - 1);
            assert(spans == spans_up_to(bytes, recorded, n - 1).push(cell_span(
                bytes,
                recorded[n - 2] as int,
                recorded[n - 1] as int,
            )));
            assert(spans_up_to(bytes, recorded, n - 1).len() == n - 2);
            assert(spans[k] == spans_up_to(bytes, recorded, n - 1)[k]);
            lemma_spans_up_to_prefix(bytes, recorded, shorter, n - 1);
            assert(shorter == recorded.take(n - 1));
            assert(spans_up_to(bytes, shorter, n - 1) == earlier_spans);
            lemma_spans_index(bytes, shorter, k);
            assert(shorter[k] == recorded[k]);
            assert(shorter[k + 1] == recorded[k + 1]);
        }
    }
}

/// Each span lies between its two separators and is non-empty ordered.
pub proof fn lemma_spans_bounds(bytes: Seq<u8>, recorded: Seq<usize>, k: int)
    requires
        strictly_ascending(recorded),
        within_row(recorded, bytes.len() as int),
        bytes.len() <= usize::MAX as int,
        0 <= k < recorded.len() - 1,
    ensures
        spans_from(bytes, recorded)[k].0 >= recorded[k] as int,
        spans_from(bytes, recorded)[k].1 <= recorded[k + 1] as int,
        spans_from(bytes, recorded)[k].0 <= spans_from(bytes, recorded)[k].1,
{
    assert((recorded[k] as int) < (recorded[k + 1] as int));
    assert((recorded[k] as int) >= 0);
    assert((recorded[k + 1] as int) < bytes.len() as int);
    lemma_spans_index(bytes, recorded, k);
    lemma_cell_span_bounds(
        bytes,
        recorded[k] as int,
        recorded[k + 1] as int,
    );
}

/// The spans from a strictly ascending in-bounds separator list are ordered
/// and disjoint.
pub proof fn lemma_spans_ordered(bytes: Seq<u8>, recorded: Seq<usize>)
    requires
        strictly_ascending(recorded),
        within_row(recorded, bytes.len() as int),
        bytes.len() <= usize::MAX as int,
    ensures
        ordered_spans(spans_from(bytes, recorded)),
{
    if recorded.len() >= 2 {
        lemma_spans_up_to_len(bytes, recorded, recorded.len() as int);
        assert(spans_from(bytes, recorded).len() == recorded.len() - 1);
        assert forall|k: int| 0 <= k < spans_from(bytes, recorded).len()
            implies (#[trigger] spans_from(bytes, recorded)[k].0
                    <= spans_from(bytes, recorded)[k].1
                && (k + 1 < spans_from(bytes, recorded).len()
                    ==> spans_from(bytes, recorded)[k].1
                        <= spans_from(bytes, recorded)[k + 1].0)) by {
            let spans = spans_from(bytes, recorded);
            lemma_spans_bounds(bytes, recorded, k);
            if k + 1 < spans.len() {
                lemma_spans_bounds(bytes, recorded, k + 1);
                assert(spans[k].1 <= recorded[k + 1] as int);
                assert(spans[k + 1].0 >= recorded[k + 1] as int);
            }
        }
    }
}

/// Under framing, the number of adjacent separator pairs is the logical
/// width, the separator count minus one.
pub proof fn lemma_width_under_framing(bytes: Seq<u8>)
    requires
        is_pipe_at(bytes, 0),
        bytes.len() <= usize::MAX as int,
    ensures
        separators_of(bytes).len() >= 1,
        cell_width_from(separators_of(bytes)) == separators_of(bytes).len() as int - 1,
        spans_from(bytes, separators_of(bytes)).len() as int
            == cell_width_from(separators_of(bytes)),
{
    lemma_prefix_nonempty(bytes, bytes.len() as int);
    lemma_spans_size(bytes, separators_of(bytes));
}

/// A row opening with a separator has a non-empty separator list.
proof fn lemma_prefix_nonempty(bytes: Seq<u8>, i: int)
    requires
        is_pipe_at(bytes, 0),
        1 <= i <= bytes.len(),
        bytes.len() <= usize::MAX as int,
    ensures
        separators_prefix(bytes, i).len() >= 1,
    decreases i,
{
    if i > 1 {
        lemma_prefix_nonempty(bytes, i - 1);
        let earlier = separators_prefix(bytes, i - 1);
        let next = separators_prefix(bytes, i);
        if is_pipe_at(bytes, i - 1) && !escaped_at(bytes, i - 1) {
            assert(next == earlier.push(separators_prefix(bytes, i).last()));
            // Push only grows a non-empty list, so `next` is non-empty.
            assert(earlier.len() >= 1);
            assert(next.len() == earlier.len() + 1);
        } else {
            assert(next == earlier);
        }
    } else {
        assert(separators_prefix(bytes, 1)
            == separators_prefix(bytes, 0).push(crate::spec::to_usize(0)));
    }
}

/// The span count is the separator count minus one once there is a pair.
pub proof fn lemma_spans_size(bytes: Seq<u8>, recorded: Seq<usize>)
    ensures
        spans_from(bytes, recorded).len() == if recorded.len() >= 1 {
            (recorded.len() - 1) as int
        } else {
            0
        },
{
    lemma_spans_up_to_len(bytes, recorded, recorded.len() as int);
}

}
