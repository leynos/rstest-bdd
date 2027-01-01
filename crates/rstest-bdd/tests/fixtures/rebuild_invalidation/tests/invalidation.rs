//! Invalidation fixture: a `#[scenario]`-bound test whose expectation is
//! captured from the Gherkin text as a step argument, and whose decoded
//! `DocString` annotation reaches a step body.
//!
//! The 10.3.3 regression tests copy this crate to
//! `target/tests/rebuild-invalidation/fixture`, compile it, and rewrite ONLY
//! the `Then` step's numeric argument and the `When` step's docstring
//! annotation in `tests/features/invalidation.feature` (see the warning block
//! at the top of that file). Because the expectation is captured as a step
//! argument from the Gherkin text, editing the `.feature` file genuinely
//! changes the compiled expectation: when the bound file is re-read at
//! macro-expansion time, `check_expectation` receives the new value and the
//! `assert_eq!` fails against the captured one. Because the annotation is
//! compiled into the generated `DocStringRef`, an annotation-only edit changes
//! what the `When` step observes and fails its assertion too.
//!
//! The `assert_eq!` failure messages are what name the new expectation and the
//! new annotation in the test output — they are the load-bearing proof that
//! the binary was recompiled from the new text, because those strings exist
//! only in the new `.feature`.

use std::sync::atomic::{AtomicU32, Ordering};

use rstest_bdd_macros::{given, scenario, scenarios, then, when};

/// The value captured by the `Given` step; the `Then` step compares it
/// against the value bound in the `.feature` text.
static CAPTURED: AtomicU32 = AtomicU32::new(0);

#[given("the captured value is {value:u32}")]
fn capture_value(value: u32) { CAPTURED.store(value, Ordering::SeqCst); }

#[then("the bound expectation is {value:u32}")]
fn check_expectation(value: u32) {
    assert_eq!(CAPTURED.load(Ordering::SeqCst), value);
}

#[when("the docstring annotation is captured")]
fn check_annotation(#[docstring] document: rstest_bdd::DocString) {
    assert_eq!(
        document.media_type(),
        Some("application/json"),
        "the docstring annotation must be captured from the checked-in feature file"
    );
}

#[scenario(path = "tests/features/invalidation.feature")]
fn invalidation_scenario() {}

#[given("a scenario-level tracking step")]
fn tracking_step() {}

// Directory-bound scenarios with a `tags =` filter that excludes every
// scenario in `no_match.feature` (`@excluded`) while `match.feature`
// (`@wanted`) still generates a test. The 10.3.3 dep-info contract asserts
// that the *filtered-out* file is tracked too — the file was parsed, so an
// edit to it must rebuild, even though no test is generated from it.
scenarios!("tests/features/scenarios_dir", tags = "@wanted",);
