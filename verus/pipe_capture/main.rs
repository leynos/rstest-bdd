//! Verus proof root for the nested-Cargo pipe retention and completion kernel.
//!
//! The proof root imports the production kernel with `#[path]`, so the
//! functions verified here are the functions the collector ships. `spec.rs`
//! defines the independent retention and completion models; `lemmas.rs`
//! proves the arithmetic and sticky-flag consequences over arbitrary traces;
//! `witnesses.rs` instantiates the contract on concrete edge cases.
//!
//! `proc_macro_hygiene` is enabled only for the `verus_keep_ghost`
//! configuration, matching the harness-borrow proof.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-harness/src/nested_cargo/pipe_capture.rs"]
mod kernel;
mod lemmas;
mod spec;
mod witnesses;

fn main() {}
