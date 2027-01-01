//! Negative control N3: the hint scan reports an off-by-one close.
//!
//! The production kernel and specifications are present; the faulty scan
//! replaces only the hint close offset, reporting it one byte past `}`.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../balance_spec.rs"]
mod balance_spec;
#[path = "../../../crates/rstest-bdd-patterns/src/pattern/kernel.rs"]
mod kernel;
#[path = "../kernel_lemmas.rs"]
mod kernel_lemmas;
#[path = "n3_scan.rs"]
mod scan;
#[path = "../projection_lemmas.rs"]
mod projection_lemmas;
#[path = "../projection_spec.rs"]
mod projection_spec;
#[path = "../run_lemmas.rs"]
mod run_lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
