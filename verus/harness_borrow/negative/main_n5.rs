//! Negative control N5: one seeded fault in the borrow-state model.
//!
//! The real specifications are re-exported, and the bad module replaces only
//! the exclusive transition and the fold that uses it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd-macros/src/codegen/wrapper/args/harness_borrow/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod real_spec;
#[path = "n5_spec.rs"]
mod spec;

fn main() {}
