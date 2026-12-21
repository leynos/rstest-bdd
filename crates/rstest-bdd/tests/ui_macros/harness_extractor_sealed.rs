//! Compile-fail fixture proving `HarnessView` is sealed.
//!
//! Downstream code cannot implement the construction seam for its own type, so
//! a misconverted parameter cannot satisfy the generated wrapper.

use rstest_bdd::__macro_support::HarnessView;

/// A local type attempting to implement the seam.
#[expect(
    dead_code,
    reason = "compile-fail fixture names the type in the rejected trait implementation"
)]
struct Mine;

impl HarnessView for Mine {
    type Borrow = ();

    fn from_borrow(_: ()) -> Self { Self }
}

fn main() {}
