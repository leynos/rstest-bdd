//! Step definitions executed by the conversion property suite.
//!
//! Each text is registered under the keyword the matching [`StepKind`] invokes
//! it with. The registry is process-global and every integration binary shares
//! it, so the texts are deliberately specific to this binary.
//!
//! [`StepKind`]: super::spec::StepKind

use rstest_bdd_macros::{given, then};

/// A step that resolves and passes.
pub(crate) const PASS: &str = "a reporting-props step passes";

/// A step whose handler returns an error, classifying as `Assertion`.
pub(crate) const FAIL_ASSERT: &str = "a reporting-props step fails";

/// A step whose handler panics, classifying as `Panic`.
pub(crate) const FAIL_PANIC: &str = "a reporting-props step panics";

/// A step that declares a fixture the context does not hold, classifying as
/// `MissingFixture`.
pub(crate) const NEEDS_ABSENT: &str = "a reporting-props step needs an absent fixture";

/// A step two equally specific definitions match, classifying as `Other`.
pub(crate) const AMBIGUOUS: &str = "a reporting-props ambiguous step says hello";

/// A step that requests a skip with a fixed reason.
pub(crate) const SKIP: &str = "a reporting-props step skips";

/// The fixed reason the skipping step supplies.
pub(crate) const SKIP_MESSAGE: &str = "the reporting-props suite asked for a skip";

/// A text no definition is registered for, classifying as `Undefined`.
pub(crate) const UNDEFINED: &str = "a reporting-props step nobody wrote";

/// A fixture type no property plan registers in its context.
pub(crate) struct AbsentFixture;

/// A step that resolves, runs, and succeeds.
#[given("a reporting-props step passes")]
fn passes() {}

/// A step whose handler returns an error.
#[then("a reporting-props step fails")]
fn fails() -> Result<(), &'static str> { Err("the reporting-props suite asked for a failure") }

/// A step whose handler panics.
#[then("a reporting-props step panics")]
fn panics() {
    panic!("the reporting-props suite asked for a panic");
}

/// A step declaring a fixture the plan's context lacks.
#[given("a reporting-props step needs an absent fixture")]
fn needs_absent(absent: &AbsentFixture) { let _ = absent; }

/// One of the two equally specific definitions of [`AMBIGUOUS`].
#[given("a reporting-props ambiguous step says {first}")]
fn ambiguous_first(first: String) { let _ = first; }

/// The other equally specific definition of [`AMBIGUOUS`].
#[given("a reporting-props ambiguous step says {second}")]
fn ambiguous_second(second: String) { let _ = second; }

/// A step that resolves and asks the run to stop as a skip.
#[given("a reporting-props step skips")]
fn skips() {
    rstest_bdd::skip!("the reporting-props suite asked for a skip");
}
