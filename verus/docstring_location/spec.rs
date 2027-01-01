//! Specifications for the DocString range and splice kernel.
//!
//! Definitions describe the production kernel
//! `crates/rstest-bdd-patterns/src/docstring/kernel.rs`:
//! `clamp_nat` and `range_end_nat` describe `range_bounds`; `disjoint_spec`
//! describes `ranges_disjoint`; `removed_total_spec` and `spliced_contract`
//! describe `spliced_len`. They are independent restatements over `int` and
//! `nat`, not calls into the kernel.

use vstd::prelude::{SpecAdd, SpecEq, SpecOrd, SpecSub, int, nat, verus};
use vstd::seq::Seq;

verus! {

/// Clamp `value` to `limit` over the integers.
pub open spec fn clamp_nat(value: int, limit: int) -> int {
    if value <= limit { value } else { limit }
}

/// Smallest of four integers.
pub open spec fn min4(a: int, b: int, c: int, d: int) -> int {
    let m = if a <= b { a } else { b };
    let m = if c <= m { c } else { m };
    if d <= m { d } else { m }
}

/// The end of a step's DocString search range: the smallest clamped bound,
/// raised to at least the start offset.
pub open spec fn range_end_nat(
    source_len: int,
    step_end: int,
    next_step_start: int,
    table_start: int,
    container_limit: int,
) -> int {
    let start = clamp_nat(step_end, source_len);
    let smallest = min4(
        clamp_nat(container_limit, source_len),
        clamp_nat(next_step_start, source_len),
        clamp_nat(table_start, source_len),
        source_len,
    );
    if smallest < start { start } else { smallest }
}

/// Whether the `(start, end)` pairs are valid and sorted: each pair is not
/// inverted and each pair starts at or after the previous pair's end.
pub open spec fn disjoint_spec(pairs: Seq<(usize, usize)>) -> bool {
    &&& forall|j: int| 0 <= j < pairs.len() ==> #[trigger] pairs[j].0 <= pairs[j].1
    &&& forall|j: int| 0 <= j < pairs.len() - 1
        ==> #[trigger] pairs[j].1 <= pairs[j + 1].0
}

/// Whether the pair at `index` is not inverted and, unless it is the first,
/// starts at or after the previous pair's end. Out-of-range indices are
/// outside the loop's invariant and report `false`.
pub open spec fn pair_starts_after_previous(pairs: Seq<(usize, usize)>, index: int) -> bool {
    0 <= index && index < pairs.len() && pairs[index].0 <= pairs[index].1
        && (index == 0 || pairs[index - 1].1 <= pairs[index].0)
}

/// Whether the pair at `index` starts at or after the previous pair's end.
pub open spec fn pair_does_not_overlap(pairs: Seq<(usize, usize)>, index: int) -> bool {
    0 < index && index < pairs.len() && pairs[index - 1].1 <= pairs[index].0
}

/// Width removed by one `(start, end)` pair; an inverted pair removes
/// nothing.
pub open spec fn pair_width(pair: (usize, usize)) -> int {
    if pair.0 <= pair.1 { pair.1 as int - pair.0 as int } else { 0 }
}

/// Total width removed by the first `count` pairs.
pub open spec fn removed_prefix(pairs: Seq<(usize, usize)>, count: int) -> int
    decreases count,
{
    if count <= 0 {
        0
    } else {
        removed_prefix(pairs, count - 1) + pair_width(pairs[count - 1])
    }
}

/// Total width removed by every pair in the slice.
pub open spec fn removed_total_spec(pairs: Seq<(usize, usize)>) -> int {
    removed_prefix(pairs, pairs.len() as int)
}

/// One prefix step unfolds the removal total by one non-negative width.
pub proof fn lemma_removed_prefix_step(pairs: Seq<(usize, usize)>, count: int)
    requires
        0 <= count < pairs.len(),
    ensures
        removed_prefix(pairs, count + 1) == removed_prefix(pairs, count) + pair_width(pairs[count]),
        removed_prefix(pairs, count + 1) >= removed_prefix(pairs, count),
{
    assert(pair_width(pairs[count]) >= 0);
}

/// Prefix removal totals are monotone: a longer prefix removes at least as
/// much as a shorter one.
pub proof fn lemma_removed_prefix_monotone(pairs: Seq<(usize, usize)>, low: int, high: int)
    requires
        0 <= low <= high <= pairs.len(),
    ensures
        removed_prefix(pairs, low) <= removed_prefix(pairs, high),
    decreases high - low,
{
    if low == high {
    } else {
        lemma_removed_prefix_monotone(pairs, low, high - 1);
        lemma_removed_prefix_step(pairs, high - 1);
    }
}

/// The postcondition of the splice length: `Some(out)` carries the source
/// length minus the removal total, and `None` means the removals exceed the
/// source.
pub open spec fn spliced_contract(
    pairs: Seq<(usize, usize)>,
    source_len: int,
    result: Option<usize>,
) -> bool {
    match result {
        Some(out) => out as int == source_len - removed_total_spec(pairs),
        None => source_len < removed_total_spec(pairs),
    }
}

}
