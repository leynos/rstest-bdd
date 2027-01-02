//! Non-vacuity witnesses for the Scenario Outline ordered-splice kernel.
//!
//! Each witness instantiates the kernel's preconditions and postcondition on
//! concrete templates and shows the model evaluates to the expected bytes.
//! The precondition classes cover an empty template, literal-only text, one
//! reference, adjacent references with zero-length gaps, and UTF-8 text with
//! a multibyte character before a reference.
//!
//! `compute` is only applied to closed expressions written inline: a
//! `let`-bound `Seq` in the enclosing proof context makes the evaluator's
//! symbolic term large and slow, so the concrete template literals appear
//! directly in each `by (compute)` block.

use vstd::prelude::{Seq, SpecAdd, SpecEq, SpecOrd, SpecSub, int, verus};
use vstd::seq::seq;
use vstd::view::View;

use crate::kernel::OutlinePlaceholder;
use crate::spec::{
    accepted_len, cell_bytes, full_out, inserted_bytes, prefix_out, replaced_bytes, wf_from,
    well_formed,
};

verus! {

/// The empty template is well formed and emits nothing.
proof fn witness_empty() {
    assert(well_formed(
        Seq::<u8>::empty(),
        Seq::<OutlinePlaceholder>::empty(),
        0,
    )) by (compute);
    assert(full_out(
        Seq::<u8>::empty(),
        Seq::<OutlinePlaceholder>::empty(),
        Seq::<String>::empty(),
    ) =~= Seq::empty());
    assert(accepted_len(
        Seq::<u8>::empty(),
        Seq::<OutlinePlaceholder>::empty(),
        Seq::<String>::empty(),
    ) == 0);
}

/// Literal-only text with an unknown angle token is accepted and emits as-is.
proof fn witness_literal_only() {
    // "x<y>"
    assert(wf_from(
        seq![120u8, 60u8, 121u8, 62u8],
        Seq::<OutlinePlaceholder>::empty(),
        2,
        0,
        0,
    )) by (compute);
    let template: Seq<u8> = seq![120u8, 60u8, 121u8, 62u8];
    assert(full_out(template, Seq::<OutlinePlaceholder>::empty(), Seq::<String>::empty())
        =~= template) by {
        reveal_with_fuel(prefix_out, 2);
    }
    assert(accepted_len(template, Seq::<OutlinePlaceholder>::empty(), Seq::<String>::empty())
        == 4) by {
        reveal_with_fuel(replaced_bytes, 2);
        reveal_with_fuel(inserted_bytes, 2);
    }
}

/// A single reference emits its cell followed by the original tail.
proof fn witness_one_reference(cells: Seq<String>)
    requires
        cells.len() == 1,
{
    // "<a>!" with one cell
    let template: Seq<u8> = seq![60u8, 97u8, 62u8, 33u8];
    let refs: Seq<OutlinePlaceholder> = seq![OutlinePlaceholder {
        range: 0..3,
        header_index: 0,
    }];
    assert(well_formed(
        seq![60u8, 97u8, 62u8, 33u8],
        seq![OutlinePlaceholder { range: 0..3, header_index: 0 }],
        1,
    )) by (compute);
    assert(prefix_out(template, refs, cells, 1) =~= cell_bytes(cells, 0)) by {
        reveal_with_fuel(prefix_out, 4);
    }
    assert(full_out(template, refs, cells)
        =~= cell_bytes(cells, 0) + template.subrange(3, 4));
    assert(accepted_len(template, refs, cells)
        == 4 - 3 + cell_bytes(cells, 0).len() as int) by {
        reveal_with_fuel(replaced_bytes, 4);
        reveal_with_fuel(inserted_bytes, 4);
    }
}

/// Two adjacent references with a zero-length gap between them are accepted.
proof fn witness_adjacent_references(cells: Seq<String>)
    requires
        cells.len() == 2,
{
    // "<a><b>"
    let template: Seq<u8> = seq![60u8, 97u8, 62u8, 60u8, 98u8, 62u8];
    let refs: Seq<OutlinePlaceholder> = seq![
        OutlinePlaceholder { range: 0..3, header_index: 0 },
        OutlinePlaceholder { range: 3..6, header_index: 1 },
    ];
    assert(well_formed(
        seq![60u8, 97u8, 62u8, 60u8, 98u8, 62u8],
        seq![
            OutlinePlaceholder { range: 0..3, header_index: 0 },
            OutlinePlaceholder { range: 3..6, header_index: 1 },
        ],
        2,
    )) by (compute);
    assert(full_out(template, refs, cells)
        =~= cell_bytes(cells, 0) + cell_bytes(cells, 1)) by {
        reveal_with_fuel(prefix_out, 4);
    }
    assert(accepted_len(template, refs, cells)
        == 6 - 6 + cell_bytes(cells, 0).len() as int
            + cell_bytes(cells, 1).len() as int) by {
        reveal_with_fuel(replaced_bytes, 4);
        reveal_with_fuel(inserted_bytes, 4);
    }
}

/// A multibyte character before a reference is on a character boundary.
proof fn witness_utf8_prefix(cells: Seq<String>)
    requires
        cells.len() == 1,
{
    // "λ<a>" = CE BB 3C 61 3E; the reference is bytes 2..5.
    let template: Seq<u8> = seq![206u8, 187u8, 60u8, 97u8, 62u8];
    let refs: Seq<OutlinePlaceholder> = seq![OutlinePlaceholder {
        range: 2..5,
        header_index: 0,
    }];
    assert(well_formed(
        seq![206u8, 187u8, 60u8, 97u8, 62u8],
        seq![OutlinePlaceholder { range: 2..5, header_index: 0 }],
        1,
    )) by (compute);
    assert(full_out(template, refs, cells)
        =~= template.subrange(0, 2) + cell_bytes(cells, 0)) by {
        reveal_with_fuel(prefix_out, 4);
    }
    assert(accepted_len(template, refs, cells)
        == 5 - 3 + cell_bytes(cells, 0).len() as int) by {
        reveal_with_fuel(replaced_bytes, 4);
        reveal_with_fuel(inserted_bytes, 4);
    }
}

}
