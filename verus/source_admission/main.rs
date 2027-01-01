//! Verus proof root for the checked source-admission kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd-patterns` ships. `spec.rs`
//! defines the independent mathematical model of byte admission and the
//! per-function contracts; `kernel_lemmas.rs` proves the arithmetic and
//! transition lemmas; `model_lemmas.rs` proves the count-and-EOF stream-fold
//! theorem from a sequence of read events (counts, not byte sequences);
//! `witnesses.rs` shows the contracts are satisfiable and falsifiable;
//! `negative/` holds seeded faults. `vstd::prelude::*` is not used.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-patterns/src/source/kernel.rs"]
mod kernel;
mod kernel_lemmas;
mod model_lemmas;
mod spec;
mod witnesses;

fn main() {}
