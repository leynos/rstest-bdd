//! Negative control: a kernel that accepts a short row.
//!
//! The production model, lemmas, and declarations are reused unchanged. The
//! bad copy changes one condition in `accept_row` so a row narrower than the
//! headers is accepted. This control checks the `accept_row` postcondition; it
//! does not itself render a missing cell as empty text. The postcondition must
//! reject the mutation.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "missing_cell_kernel.rs"]
mod kernel;
#[path = "../lemmas.rs"]
mod lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
