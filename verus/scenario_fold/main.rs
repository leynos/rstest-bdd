//! Verus proof root for the scenario outcome fold.
//!
//! The proof imports the production kernel with `#[path]`, so the functions
//! verified here are the functions `rstest-bdd` ships. The kernel file is the
//! single definition of the explicit skip policy, the terminal test, the
//! first-terminal scan, and the harness fold; `spec.rs` states the contracts
//! and the driver model, `model_lemmas.rs` and `fold_lemmas.rs` prove the
//! driver, fold, and policy theorems, and `witnesses.rs` shows the contracts
//! are satisfiable.
//!
//! The crate-level `proc_macro_hygiene` feature is what lets `verus_spec`
//! annotate loop expressions. It is gated on `verus_keep_ghost`, so ordinary
//! Rust never sees it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod kernel;
mod fold_lemmas;
mod model_lemmas;
mod spec;
#[path = "witnesses.rs"]
mod proof_witnesses;

fn main() {}
