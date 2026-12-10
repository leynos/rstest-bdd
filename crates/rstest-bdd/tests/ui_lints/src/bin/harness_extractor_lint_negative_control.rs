//! Permanent negative control for the harness-extractor lint lane.
//!
//! The positive fixture proves the documented extractor shapes are clean. This
//! one must fail with `clippy::needless_pass_by_value`: it is the guard-holding
//! design the real views deliberately avoid, because a non-`Copy` by-value
//! parameter read only through `Deref` is exactly what that lint rejects.

use std::{cell::Ref, ops::Deref};

/// A stand-in for a harness adapter's context type.
struct Ctx {
    /// A value the step reads.
    value: usize,
}

/// A guard-holding view: not `Copy`, and read by value.
struct GuardHarness<'a, T>(Ref<'a, T>);

impl<T> Deref for GuardHarness<'_, T> {
    type Target = T;

    fn deref(&self) -> &T { &self.0 }
}

/// The control: a read-only step must be rejected for this parameter.
fn read_step(cx: GuardHarness<'_, Ctx>) -> usize { cx.value }

fn main() {
    let cell = std::cell::RefCell::new(Ctx { value: 1 });
    let _ = read_step(GuardHarness(cell.borrow()));
}
