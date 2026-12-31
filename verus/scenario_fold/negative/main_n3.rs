//! Negative control N3: one seeded fault in `resolve_skip_policy`.
//!
//! The real specifications are present and the bad kernel replaces only
//! `resolve_skip_policy`, leaving the effective permission equal to the
//! plan's own flag without folding in `fail_on_skipped`.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../../crates/rstest-bdd/src/runner/engine/fold_kernel.rs"]
mod real_kernel;
#[path = "n3_kernel.rs"]
mod kernel;
#[path = "../model_lemmas.rs"]
mod model_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
