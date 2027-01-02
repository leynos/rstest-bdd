//! Verus proof root for the DocString range and splice arithmetic kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd-patterns` ships. `spec.rs`
//! restates the three contracts independent of the kernel body. `witnesses.rs`
//! instantiates the contracts on concrete inputs.
//!
//! The crate-level `proc_macro_hygiene` feature lets `verus_spec` annotate loop
//! expressions; it is gated on `verus_keep_ghost` so ordinary Rust never sees
//! it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-patterns/src/docstring/kernel.rs"]
mod kernel;
mod spec;
mod witnesses;

fn main() {}
