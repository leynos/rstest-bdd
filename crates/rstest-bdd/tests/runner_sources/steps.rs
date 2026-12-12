//! The step definitions the source-fidelity tables execute.
//!
//! Every text here is registered under the keyword the matching case invokes
//! it with: the registry filters on keyword equality, so a step registered
//! under one keyword and invoked under another resolves to nothing. The
//! constants beside each registration are what the plan builder names, so a
//! renamed attribute fails the passing rows loudly rather than silently
//! producing an undefined step.
//!
//! The texts are deliberately specific to this binary. The registry is
//! process-global and every integration binary shares it, so a text another
//! suite might also register would become an accidental duplicate.

use rstest_bdd_macros::{given, then};

/// The text of the passing step, registered under `Given`.
pub(crate) const PASSES: &str = "a runner-sources step passes";

/// The text of the skipping step, registered under `Given`.
pub(crate) const SKIPS: &str = "a runner-sources step skips";

/// The text of the missing-fixture step, registered under `Given`.
pub(crate) const NEEDS_ABSENT: &str = "a runner-sources step needs an absent fixture";

/// The text both ambiguous definitions match, registered under `Given`.
pub(crate) const AMBIGUOUS: &str = "a runner-sources ambiguous step says hello";

/// The text of the failing step, registered under `Then`.
pub(crate) const FAILS: &str = "a runner-sources step fails";

/// The text of the panicking step, registered under `Then`.
pub(crate) const PANICS: &str = "a runner-sources step panics";

/// A text no definition is registered for, invoked under `Then`.
pub(crate) const UNDEFINED: &str = "a runner-sources step nobody wrote";

/// A fixture type no table registers in its context.
///
/// The step that declares it therefore fails fixture validation before its
/// handler runs, which is the `MissingFixtures` path the tables exercise.
pub(crate) struct AbsentFixture;

/// A step that resolves, runs, and succeeds.
#[given("a runner-sources step passes")]
fn passes() {}

/// A step that resolves and asks the run to stop as a skip.
#[given("a runner-sources step skips")]
fn skips() {
    rstest_bdd::skip!("the runner-sources suite asked for a skip");
}

/// A step that declares a fixture the context does not hold.
///
/// The handler never runs; the parameter exists so the generated wrapper
/// records the fixture requirement that validation rejects.
#[given("a runner-sources step needs an absent fixture")]
fn needs_absent(absent: &AbsentFixture) { let _ = absent; }

/// One of the two equally specific definitions of [`AMBIGUOUS`].
///
/// Equal literal text and one placeholder each, so both definitions score the
/// same specificity and a matching text must resolve to neither.
#[given("a runner-sources ambiguous step says {first}")]
fn ambiguous_first(first: String) { let _ = first; }

/// The other equally specific definition of [`AMBIGUOUS`].
#[given("a runner-sources ambiguous step says {second}")]
fn ambiguous_second(second: String) { let _ = second; }

/// A step whose handler returns an error.
#[then("a runner-sources step fails")]
fn fails() -> Result<(), &'static str> { Err("the runner-sources suite asked for a failure") }

/// A step whose handler panics.
#[then("a runner-sources step panics")]
fn panics() {
    panic!("the runner-sources suite asked for a panic");
}
