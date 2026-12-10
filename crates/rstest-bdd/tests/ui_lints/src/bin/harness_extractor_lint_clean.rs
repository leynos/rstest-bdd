//! Lint-clean shapes for harness-context extractor steps.
//!
//! Roadmap 12.2.1 requires ordinary extractor steps to compile without
//! user-written suppressions under `-D warnings -D clippy::pedantic -D
//! rust_2018_idioms`. The elided `Harness<Ctx>` row is the important one: the
//! step macro inserts `'_` into the re-emitted signature, so the author's
//! documented spelling is clean without an `elided_lifetimes_in_paths`
//! allowance. The named-lifetime row shares that lifetime with an ordinary
//! world fixture, and the exclusive row writes through `DerefMut`.

use rstest_bdd::{Harness, HarnessMut};
use rstest_bdd_macros::given;

/// A stand-in for a harness adapter's context type.
struct Ctx {
    /// A value the probes read and write.
    value: usize,
}

/// A stand-in for ordinary world state.
struct World {
    /// A value the shared probe reads.
    value: usize,
}

#[given("a shared extractor step is lint clean")]
fn read(cx: Harness<'_, Ctx>) -> usize { cx.value }

#[given("an elided shared extractor step is lint clean")]
fn read_elided(cx: Harness<Ctx>) -> usize { cx.value }

#[given("a named-lifetime extractor step is lint clean")]
fn read_named<'a>(cx: Harness<'a, Ctx>, world: &'a World) -> usize { cx.value + world.value }

#[given("an ignored extractor step is lint clean")]
fn read_ignored(_cx: Harness<'_, Ctx>) {}

#[given("a wildcard extractor step is lint clean")]
fn read_wildcard(_: Harness<'_, Ctx>) {}

#[given("an exclusive extractor step is lint clean")]
fn write(mut cx: HarnessMut<'_, Ctx>) { cx.value += 1; }

fn main() {
    let mut context = Ctx { value: 1 };
    let world = World { value: 2 };
    assert_eq!(
        read_named(Harness::new(&context), &world),
        3,
        "the named-lifetime step should read both borrows"
    );
    write(HarnessMut::new(&mut context));
    assert_eq!(context.value, 2, "the exclusive view should write through");
}
