//! Negative control A1: one seeded fault in the allocator kernel.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "a1_kernel.rs"]
mod kernel;
#[path = "../preserve.rs"]
mod preserve;
#[path = "../spec.rs"]
mod spec;

fn main() {}
