//! Ordered-splice kernel for Scenario Outline substitution.
//!
//! [`render_active`] is the single executable substitution operation for every
//! text-bearing outline field. It checks the row width before emitting
//! anything, computes the exact emitted byte length with checked arithmetic,
//! reserves the output buffer once from that checked length, and then copies
//! each original gap exactly once and each reference's owning cell once, in
//! source order. Cell text is appended to the output and never scanned, so
//! inserted material is never revisited.
//!
//! # Verification bridge
//!
//! This file is also the unit Verus verifies. The proof root
//! `verus/outline_substitution/main.rs` imports it with `#[path]`, so the
//! function proved there is the function the macro calls. Specifications and
//! proof blocks are attributes and macros gated on `cfg(verus_keep_ghost)`,
//! which the ordinary toolchain erases; the workspace `unexpected_cfgs`
//! configuration names that cfg so the build stays warning-free. The
//! specification functions the attributes refer to live in the proof tree,
//! not in this crate, which is why they appear only inside the gated
//! attributes.
//!
//! The verified contract assumes the matcher produced ordered, in-bounds
//! references on UTF-8 character boundaries whose header indices lie inside
//! the block's declared columns. `find_outline_placeholders` in
//! `rstest-bdd-patterns` maintains those properties; the row width check this
//! function performs establishes that every referenced header selects an
//! owning cell.

#[cfg(verus_keep_ghost)]
use std::ops::Range;

#[path = "kernel/fill.rs"]
mod fill;

/// A reference to a declared Examples header inside outline content.
///
/// The ordinary build uses `rstest_bdd_patterns::OutlinePlaceholder`; the
/// ghost build declares an identical twin so Verus can reason about it. The
/// bridge check `scripts/check_verus_kernel_bridge.py` compares the two
/// declarations.
#[cfg(not(verus_keep_ghost))]
pub(crate) use rstest_bdd_patterns::OutlinePlaceholder;
#[cfg(verus_keep_ghost)]
use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, proof, verus, verus_spec};
#[cfg(verus_keep_ghost)]
use vstd::string::StringSliceAdditionalSpecFns;
#[cfg(verus_keep_ghost)]
use vstd::view::View;

#[cfg(verus_keep_ghost)]
verus! {

broadcast use {
    vstd::slice::axiom_spec_len,
    vstd::utf8::encode_utf8_valid_utf8,
    vstd::utf8::decode_utf8_encode_utf8,
};

/// Ghost twin of `rstest_bdd_patterns::OutlinePlaceholder`.
///
/// The bridge check compares this declaration with the shipped one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlinePlaceholder {
    /// Byte range of the full `<header>` token in the source text.
    pub range: Range<usize>,
    /// Index of the referenced header in the slice supplied to the finder.
    pub header_index: usize,
}

/// Why [`render_active`] refused to render a row.
#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    /// The row supplies a different number of cells than the block declares
    /// columns.
    RowWidth {
        /// Number of cells the row supplies.
        supplied: usize,
        /// Number of columns the block declares.
        expected: usize,
    },
    /// A reference range is reversed.
    MalformedReference,
    /// The emitted text would exceed the addressable byte length.
    LengthOverflow,
}

}

/// Why [`render_active`] refused to render a row.
#[cfg(not(verus_keep_ghost))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RenderError {
    /// The row supplies a different number of cells than the block declares
    /// columns.
    RowWidth {
        /// Number of cells the row supplies.
        supplied: usize,
        /// Number of columns the block declares.
        expected: usize,
    },
    /// A reference range is reversed.
    MalformedReference,
    /// The emitted text would exceed the addressable byte length.
    LengthOverflow,
}

/// Allocate the output buffer for a render whose accepted length is `capacity`.
///
/// The reservation is the one place the verified body and the shipped body
/// differ: Verus has no specification for `String::with_capacity`, so the
/// ghost build starts from an empty buffer. The buffer's contents and the
/// caller's contract are identical in both builds; the row-length check and
/// the two splice loops live in [`fill_output`] and are verified once.
#[cfg(not(verus_keep_ghost))]
fn new_output(capacity: usize) -> String { String::with_capacity(capacity) }

/// Ghost twin of [`new_output`]: an empty buffer without the reservation.
#[cfg(verus_keep_ghost)]
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures result@ == Seq::<char>::empty(),
))]
fn new_output(_capacity: usize) -> String { String::new() }

/// Render a template that references declared headers for one row.
///
/// The row width must equal the declared column count, so every referenced
/// header index selects an owning cell. The emitted byte length is
/// `template.len() - sum(replaced) + sum(inserted)`, evaluated with checked
/// unsigned arithmetic; an overflow rejects the render instead of wrapping.
/// The output buffer is then reserved once and filled by the ordered splice,
/// in a single pass over the original template.
///
/// # Errors
///
/// Returns a [`RenderError`] naming why the row could not be rendered.
///
/// # Examples
///
/// The module tests in `parsing::outline_substitution` exercise this internal
/// function; a title `"Accept <plan>"` rendered with the row `["pro"]` yields
/// `"Accept pro"`.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires
        crate::spec::well_formed(
            template.spec_bytes(),
            references@,
            expected_cells as int,
        ),
    ensures
        match result {
            Ok(out) => crate::spec::emits(
                template.spec_bytes(),
                references@,
                cells@,
                out@,
            ),
            Err(_) => true,
        },
))]
pub(crate) fn render_active(
    template: &str,
    references: &[OutlinePlaceholder],
    cells: &[String],
    expected_cells: usize,
) -> Result<String, RenderError> {
    accept_row(cells, expected_cells)?;
    let total = emitted_length(template, references, cells, expected_cells)?;
    let mut out = new_output(total);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(cells@.len() == expected_cells as int);
    }
    fill::fill_output(template, references, cells, &mut out);
    #[cfg(verus_keep_ghost)]
    proof! {
        crate::lemmas::lemma_full_out_len(template.spec_bytes(), references@, cells@);
    }
    Ok(out)
}

/// Reject a row whose width differs from the block's expected width.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        match result {
            Ok(()) => cells@.len() == expected_cells as int,
            Err(_) => cells@.len() != expected_cells as int,
        },
))]
fn accept_row(cells: &[String], expected_cells: usize) -> Result<(), RenderError> {
    if cells.len() == expected_cells {
        Ok(())
    } else {
        Err(RenderError::RowWidth {
            supplied: cells.len(),
            expected: expected_cells,
        })
    }
}

/// Compute the accepted emitted length with checked arithmetic.
// @codescene(disable:"Large Method") The verified loop keeps its invariant
// and the lemma calls that discharge it beside the checked arithmetic they
// constrain. Extracting the body would state the invariant as an explicit
// contract on a helper and split one Verus loop into two, so the remaining
// length is the verified computation itself (2026-12-31).
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => requires
        crate::spec::well_formed(
            template.spec_bytes(),
            references@,
            expected_cells as int,
        ),
        cells@.len() == expected_cells as int,
    ensures
        match result {
            Ok(length) => length as int == crate::spec::accepted_len(
                template.spec_bytes(),
                references@,
                cells@,
            ),
            Err(_) => true,
        },
))]
fn emitted_length(
    template: &str,
    references: &[OutlinePlaceholder],
    cells: &[String],
    expected_cells: usize,
) -> Result<usize, RenderError> {
    let _ = expected_cells;
    #[expect(
        clippy::needless_as_bytes,
        reason = "the verified contract is stated over the template's byte slice"
    )]
    let mut total: usize = template.as_bytes().len();
    let mut index: usize = 0;
    #[cfg_attr(verus_keep_ghost, verifier::loop_isolation(false))]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            index <= references.len(),
            cells@.len() == expected_cells as int,
            crate::spec::wf_from(
                template.spec_bytes(),
                references@,
                expected_cells as int,
                index as int,
                crate::spec::tail_start(references@, index as int),
            ),
            total as int == crate::spec::total_after(
                template.spec_bytes(),
                references@,
                cells@,
                index as int,
            ),
        decreases references.len() - index,
    ))]
    while index < references.len() {
        #[expect(clippy::indexing_slicing, reason = "`index` is in bounds")]
        let reference = &references[index];
        let start = reference.range.start;
        let end = reference.range.end;
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::lemmas::lemma_wf_unfold(
                template.spec_bytes(),
                references@,
                expected_cells as int,
                index as int,
                crate::spec::tail_start(references@, index as int),
            );
        }
        let replaced = end
            .checked_sub(start)
            .ok_or(RenderError::MalformedReference)?;
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::lemmas::lemma_header_in_bounds(
                template.spec_bytes(),
                references@,
                expected_cells as int,
                index as int,
                crate::spec::tail_start(references@, index as int),
                cells@.len() as int,
            );
        }
        #[expect(
            clippy::indexing_slicing,
            reason = "the row-width check bounds header indices"
        )]
        let cell = cells[reference.header_index].as_str();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(cell@ == cells@[reference.header_index as int]@);
            assert(
                cell.spec_bytes().len() as int
                    == crate::spec::cell_len(cells@, reference.header_index)
            );
        }
        #[expect(
            clippy::needless_as_bytes,
            reason = "the verified contract is stated over the cell's byte slice"
        )]
        let inserted = cell.as_bytes().len();
        total = checked_next(total, replaced, inserted)?;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(total as int == crate::spec::total_after(
                template.spec_bytes(),
                references@,
                cells@,
                (index as int) + 1,
            ));
            assert(
                crate::spec::tail_start(references@, (index as int) + 1) == end as int
            );
        }
        index += 1;
    }
    Ok(total)
}

/// Apply one reference's replacement delta with checked arithmetic.
///
/// A replacement larger than the running total, or a sum beyond
/// `usize::MAX`, refuses the render instead of wrapping. An intermediate sum
/// that overflows refuses conservatively, even though a later replacement
/// could reduce the mathematical final total.
#[cfg_attr(verus_keep_ghost, verus_spec(
    result => ensures
        match result {
            Ok(next) => next as int
                == total as int - replaced as int + inserted as int,
            Err(_) => true,
        },
))]
pub(super) fn checked_next(
    total: usize,
    replaced: usize,
    inserted: usize,
) -> Result<usize, RenderError> {
    let remaining = total
        .checked_sub(replaced)
        .ok_or(RenderError::LengthOverflow)?;
    remaining
        .checked_add(inserted)
        .ok_or(RenderError::LengthOverflow)
}

/// Describe a refused render for the shared diagnostic message.
///
/// The plan appends the field, block, and row context, so the description
/// names only what the kernel itself observed.
pub(crate) fn describe(error: &RenderError) -> String {
    match error {
        RenderError::RowWidth { supplied, expected } => {
            format!("row has {supplied} columns, expected {expected}")
        }
        RenderError::MalformedReference => "reference range is reversed".to_owned(),
        RenderError::LengthOverflow => {
            "outline substitution length overflows the addressable byte length".to_owned()
        }
    }
}
