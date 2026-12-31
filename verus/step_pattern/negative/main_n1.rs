//! Negative control N1: the projection loses a duplicate occurrence.
//!
//! The real scan kernel and specifications are present; the faulty projection
//! replaces only `placeholder_indices`.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../balance_spec.rs"]
mod balance_spec;
#[path = "../../../crates/rstest-bdd-patterns/src/pattern/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "n1_projection.rs"]
mod projection_twin;
#[path = "../projection_lemmas.rs"]
mod projection_lemmas;
#[path = "../spec.rs"]
mod spec;

use crate::projection_twin::placeholder_indices;

fn main() {
    let _ = placeholder_indices;
}
