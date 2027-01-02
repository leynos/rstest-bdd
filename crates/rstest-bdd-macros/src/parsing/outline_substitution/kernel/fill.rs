//! Ordered splice that fills the output buffer for one rendered template.
//!
//! [`fill_output`] is the verified loop: it walks the references in source
//! order, copies each original gap exactly once, appends each owning cell's
//! text, and finally copies the original tail. Inserted text is never scanned,
//! so material that looks like a reference is never revisited. The loop's
//! contract and invariants live in the `cfg(verus_keep_ghost)` attributes; the
//! proof root `verus/outline_substitution/main.rs` verifies this file as a
//! child module of `kernel`.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{
    Seq,
    SpecAdd,
    SpecEq,
    SpecOrd,
    SpecSub,
    int,
    old,
    proof,
    proof_decl,
    verus,
    verus_spec,
};
#[cfg(verus_keep_ghost)]
use vstd::string::StringSliceAdditionalSpecFns;
#[cfg(verus_keep_ghost)]
use vstd::utf8::encode_utf8;
#[cfg(verus_keep_ghost)]
use vstd::view::View;

use super::OutlinePlaceholder;

/// Fill `out` with the ordered splice of `template` and `cells`.
// @codescene(disable:"Large Method") The verified splice loop keeps its
// invariant, ghost bindings, and lemma calls beside the pushes that advance
// the emitted prefix. Verus checks the invariant at the loop head, so the
// loop body cannot move into a helper without restating the whole invariant
// as that helper's contract (2026-12-31).
#[cfg_attr(verus_keep_ghost, verus_spec(
    out => requires
        crate::spec::well_formed(
            template.spec_bytes(),
            references@,
            cells@.len() as int,
        ),
    ensures
        encode_utf8(final(out)@)
            == encode_utf8(old(out)@)
                + crate::spec::full_out(
                    template.spec_bytes(),
                    references@,
                    cells@,
                ),
))]
#[expect(
    clippy::too_many_lines,
    reason = "the verified loop carries its invariant"
)]
pub(super) fn fill_output(
    template: &str,
    references: &[OutlinePlaceholder],
    cells: &[String],
    out: &mut String,
) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost base: Seq<char> = out@;
    }
    let mut cursor: usize = 0;
    let mut k: usize = 0;
    #[cfg_attr(verus_keep_ghost, verifier::loop_isolation(false))]
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            k <= references.len(),
            cursor as int
                == if k == 0 { 0int } else { references@[k - 1].range.end as int },
            crate::spec::wf_from(
                template.spec_bytes(),
                references@,
                cells@.len() as int,
                k as int,
                cursor as int,
            ),
            encode_utf8(out@)
                == encode_utf8(base)
                    + crate::spec::prefix_out(
                        template.spec_bytes(),
                        references@,
                        cells@,
                        k as int,
                    ),
        decreases references.len() - k,
    ))]
    while k < references.len() {
        #[expect(clippy::indexing_slicing, reason = "`k` is in bounds")]
        let reference = &references[k];
        let start = reference.range.start;
        let end = reference.range.end;
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::lemmas::lemma_wf_unfold(
                template.spec_bytes(),
                references@,
                cells@.len() as int,
                k as int,
                cursor as int,
            );
        }
        let (_, rest) = template.split_at(cursor);
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::lemmas::lemma_boundary_shift(
                template.spec_bytes(),
                cursor as int,
                start as int,
            );
        }
        let gap_len = start - cursor;
        let (gap, _) = rest.split_at(gap_len);
        #[expect(
            clippy::indexing_slicing,
            reason = "the row-width check bounds header indices"
        )]
        let cell = cells[reference.header_index].as_str();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(
                gap.spec_bytes()
                    =~= template.spec_bytes().subrange(cursor as int, start as int)
            );
            assert(cell@ == cells@[reference.header_index as int]@);
            crate::lemmas::lemma_push_step(
                template.spec_bytes(),
                references@,
                cells@,
                cursor as int,
                k as int,
                out@,
                gap@,
                cell@,
                base,
            );
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost before_push: Seq<char> = out@;
        }
        out.push_str(gap);
        out.push_str(cell);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(out@ == before_push + gap@ + cell@);
            crate::lemmas::lemma_after_push(
                template.spec_bytes(),
                references@,
                cells@,
                cursor as int,
                k as int,
                before_push,
                gap@,
                cell@,
                base,
            );
        }
        cursor = end;
        k += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        crate::lemmas::lemma_wf_boundary(
            template.spec_bytes(),
            references@,
            cells@.len() as int,
            k as int,
            cursor as int,
        );
    }
    let (_, tail) = template.split_at(cursor);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(tail.spec_bytes() =~= template.spec_bytes()[(cursor as int)..]);
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost before_tail: Seq<char> = out@;
    }
    out.push_str(tail);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(out@ == before_tail + tail@);
        crate::lemmas::lemma_finish(
            template.spec_bytes(),
            references@,
            cells@,
            cursor as int,
            before_tail,
            tail@,
            base,
            k as int,
        );
        assert(
            encode_utf8(out@)
                == encode_utf8(base)
                    + crate::spec::full_out(template.spec_bytes(), references@, cells@)
        );
        assert(encode_utf8(base) == encode_utf8(old(out)@)) by {
            assert(base == old(out)@);
        };
    }
}
