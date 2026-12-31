//! Verus proof root for the step-pattern placeholder scan kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd-patterns` ships. `spec.rs`
//! defines the scan contract and the reference scanner; `kernel_lemmas.rs`
//! holds the lemmas the kernel bodies use; `witnesses.rs` instantiates the
//! contract on concrete patterns.
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

mod balance_spec;
#[path = "../../crates/rstest-bdd-patterns/src/pattern/kernel.rs"]
mod kernel;
mod kernel_lemmas;
mod projection_lemmas;
mod spec;
mod witnesses;

fn main() {}
