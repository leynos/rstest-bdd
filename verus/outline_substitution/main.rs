//! Verus proof root for the Scenario Outline substitution kernel.
//!
//! `render_active` in
//! `crates/rstest-bdd-macros/src/parsing/outline_substitution/kernel.rs` is the
//! single executable substitution operation for outline titles, step text,
//! DocStrings, and data-table cells. The proof imports that file with
//! `#[path]`, so the loop proved here is the loop the macro ships.
//!
//! `spec.rs` defines the ordered-splice model: the well-formedness of the
//! matcher's references, the byte sequence the ordered splice must emit, and
//! the accepted emitted length. `lemmas.rs` holds the boundary, step, tail,
//! and length lemmas the production body cites. `witnesses.rs` shows the
//! contract is non-vacuous on concrete templates. `negative/` holds seeded
//! sensitivity controls: a kernel that accepts a short row (failing the
//! `accept_row` width postcondition), and a fill loop that emits one extra `!`
//! after a cell beginning with `<` (extra output, not a second placeholder
//! scan).
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-macros/src/parsing/outline_substitution/kernel.rs"]
mod kernel;
mod lemmas;
mod spec;
mod witnesses;

fn main() {}
