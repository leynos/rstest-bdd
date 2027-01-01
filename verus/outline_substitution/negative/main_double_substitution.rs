//! Negative control: a splice whose inserted text receives extra output.
//!
//! The production model, lemmas, and declarations are reused unchanged. The
//! bad copy replaces only the fill loop, appending one `!` after a cell that
//! begins with `<`; it is a sensitivity control for extra inserted output, not
//! a literal second placeholder scan. The ordered-splice loop invariant must
//! reject it.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "double_substitution_kernel.rs"]
mod kernel;
#[path = "../lemmas.rs"]
mod lemmas;
#[path = "../spec.rs"]
mod spec;

fn main() {}
