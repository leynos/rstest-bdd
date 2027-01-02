//! Verus proof root for the step-pattern placeholder scan kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd-patterns` ships. `spec.rs`
//! defines the scan contract and the reference scanner; `projection_spec.rs`
//! defines the occurrence projection contract; `kernel_lemmas.rs` and
//! `projection_lemmas.rs` hold the lemmas the kernel and projection bodies
//! use; `utf8_spec.rs` relates the byte boundaries to UTF-8 character
//! boundaries; and `witnesses.rs` instantiates the contracts on witness
//! inputs.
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
mod projection_spec;
mod run_lemmas;
mod spec;
mod utf8_spec;
mod witnesses;

fn main() {}
