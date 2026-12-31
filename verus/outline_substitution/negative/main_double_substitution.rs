//! Negative control: a splice that revisits inserted cell text.
//!
//! The production model, lemmas, and declarations are reused unchanged. The
//! bad copy replaces only the fill loop, adding a character after each
//! non-empty cell to model a rescan of inserted material, so the ordered-splice
//! loop invariant must fail.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "double_substitution_kernel.rs"]
mod kernel;
#[path = "../lemmas.rs"]
mod lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
