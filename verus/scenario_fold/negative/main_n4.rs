//! Negative control N4: one seeded fault in `fold_harness_result`.
//!
//! The real specifications are present and the bad kernel replaces only
//! `fold_harness_result`, checking the forced skip before the empty plan.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod real_kernel;
#[path = "n4_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
