//! Step-returned overrides stay alive until the generated test finishes.
//!
//! Before the parser-neutral cutover, a step-returned override lived in the
//! generated test's `StepContext` until the test function ended, after the
//! user body and the fixture postlude. The bridge first ran the plan through a
//! `ScenarioScope` owned by the bridge call, which cleared overrides before
//! the body ran. These tests pin the pre-migration destructor order through
//! both macro frontends and through a harness.

use std::cell::RefCell;

use rstest::fixture;
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, scenarios, then, when};

thread_local! {
    /// Drop order for the current test thread.
    static LOG: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// A fixture value and a step-returned override of the same type.
///
/// The type must be unique in each test's `StepContext` so `insert_value`
/// records the override rather than ignoring it as ambiguous.
#[derive(Debug)]
struct OrderProbe {
    /// Which value this instance is: `fixture` or `override`.
    label: &'static str,
}

impl OrderProbe {
    /// Build a probe that logs `label` when dropped.
    const fn new(label: &'static str) -> Self { Self { label } }
}

impl Drop for OrderProbe {
    fn drop(&mut self) {
        LOG.with(|log| log.borrow_mut().push(self.label));
        if self.label == "fixture" && !std::thread::panicking() {
            let override_dropped = LOG.with(|log| log.borrow().contains(&"override"));
            assert!(
                !override_dropped,
                "the step-returned override must still be alive when the fixture binding drops; log: {:?}",
                LOG.with(|log| log.borrow().clone()),
            );
        }
    }
}

/// The scenario fixture whose value the step overrides.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn order_probe() -> OrderProbe { OrderProbe::new("fixture") }

/// Clear the thread-local drop log at the start of each scenario.
#[given("the order log is empty")]
fn the_order_log_is_empty() { LOG.with(|log| log.borrow_mut().clear()); }

/// Return an override of the same type as the fixture.
#[when("a step returns an order probe")]
fn a_step_returns_an_order_probe(order_probe: &OrderProbe) -> OrderProbe {
    let _ = order_probe;
    OrderProbe::new("override")
}

/// Prove the later step sees the override rather than the fixture value.
#[then("the override is visible to a later step")]
fn the_override_is_visible_to_a_later_step(order_probe: &OrderProbe) {
    assert_eq!(
        order_probe.label, "override",
        "the later step must see the step-returned override",
    );
}

/// A `#[scenario]` test whose body records that the override is still alive.
#[scenario(path = "tests/features/step_return_lifetime.feature")]
#[ignore = "exercised by the destructor-order test"]
fn step_return_lifetime_scenario(order_probe: OrderProbe) {
    let _ = order_probe;
    LOG.with(|log| log.borrow_mut().push("body"));
    let override_dropped = LOG.with(|log| log.borrow().contains(&"override"));
    assert!(
        !override_dropped,
        "the override must still be alive while the scenario body runs; log: {:?}",
        LOG.with(|log| log.borrow().clone()),
    );
}

/// The `#[scenario]` body runs before the fixture and the override drop.
#[test]
fn a_scenario_body_runs_before_the_override_is_dropped() {
    step_return_lifetime_scenario();
    let log = LOG.with(|log| log.borrow().clone());
    assert_eq!(
        log,
        vec!["body", "fixture", "override"],
        "the body, then the fixture binding, then the override must drop in that order",
    );
}

/// A harness that checks the drop log after the scenario body completes.
#[derive(Default)]
struct OrderHarness;

impl HarnessAdapter for OrderHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        let outcome = request.run_without_context();
        let log = LOG.with(|log| log.borrow().clone());
        assert_eq!(
            log,
            vec!["body", "fixture", "override"],
            "the harness must observe the body before the fixture and override drops",
        );
        Ok(outcome)
    }
}

/// The harness-driven `#[scenario]` path keeps the same drop order.
#[scenario(
    path = "tests/features/step_return_lifetime.feature",
    harness = OrderHarness,
)]
fn step_return_lifetime_harness_scenario(order_probe: OrderProbe) {
    let _ = order_probe;
    LOG.with(|log| log.borrow_mut().push("body"));
}

// The `scenarios!` frontend keeps the fixture binding alive until the end.
//
// The fixture's `Drop` checks that the override has not been dropped yet,
// which is the same assertion the body and harness cases make directly.
scenarios!(
    "tests/features/step_return_lifetime_scenarios",
    fixtures = [order_probe: OrderProbe],
);
