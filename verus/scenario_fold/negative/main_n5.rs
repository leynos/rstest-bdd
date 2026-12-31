//! Negative control N5: one seeded fault in the driver model.
//!
//! The real kernel and specifications are present and the bad model replaces
//! only `expected_prefix`, marking every invocation before the stop as
//! bypassed too.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod real_spec;
#[path = "n5_spec.rs"]
mod spec;

fn main() {}
