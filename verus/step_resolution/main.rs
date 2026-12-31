//! Verus proof root for the shared step-candidate resolution operation.
//!
//! The proof imports the production `score.rs` and `resolution.rs` with
//! `#[path]`, so the functions verified here are the functions
//! `rstest-bdd-patterns` ships. `spec.rs` defines the score order, candidate
//! rank order, `max_indices` record model and the `is_resolution_of`
//! postcondition; `order_lemmas.rs`, `fold_lemmas.rs`,
//! `max_indices_lemmas.rs` and `contract_lemmas.rs` prove the fold's loops meet
//! that postcondition; `witnesses.rs` instantiates the contract on concrete
//! inputs to show it is not vacuous.
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-patterns/src/resolution.rs"]
mod resolution;
#[path = "../../crates/rstest-bdd-patterns/src/score.rs"]
mod score;

mod contract_lemmas;
mod fold_lemmas;
mod max_indices_lemmas;
mod order_lemmas;
mod spec;
mod witnesses;

fn main() {}
