//! Verus proof root for the shared deterministic name-allocation kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd-macros` ships. `spec.rs` defines
//! the decimal rendering, the allocator invariant, the least-free-suffix
//! predicate, the allocation contract, and the walk, combination, and
//! rendering lemmas the kernel body uses; `witnesses.rs` instantiates the
//! contract on concrete states.
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-macros/src/utils/name_allocation/kernel.rs"]
mod kernel;
mod preserve;
mod spec;
mod witnesses;

fn main() {}
