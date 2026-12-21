//! Verus proof root for the harness-borrow compatibility kernel.
//!
//! The proof imports the production kernel with `#[path]`, so the function
//! verified here is the function `rstest-bdd-macros` ships. `spec.rs` defines
//! the counting rule, the modelled `RefCell` transition system, and the kernel
//! contract; `kernel_lemmas.rs` holds the count and sequence lemmas the kernel
//! body uses; `model_lemmas.rs` proves T1 and T2; `neutrality_lemmas.rs`
//! proves T3; `witnesses.rs` instantiates the contract on concrete signatures.
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"]
mod kernel;
mod kernel_lemmas;
mod model_lemmas;
mod neutrality_lemmas;
mod spec;
mod witnesses;

fn main() {}
