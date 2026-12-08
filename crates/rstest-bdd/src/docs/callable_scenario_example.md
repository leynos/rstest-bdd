# Callable scenario example

This is the canonical example of a `#[scenario]` binding that a rustdoc doctest
can call. It is included in the `rstest-bdd` crate's documentation under
`cfg(doctest)`, so `cargo test --doc` compiles and runs it from this file. The
example selects the second scenario in the feature by index, defines a small
local harness and its steps, calls the generated function by name, and then
asserts an effect that only a real run can produce. The call is also a
compile-time check: it fails to resolve if the macro emits a test item, which
rustdoc does not make callable from a doctest.

The feature contains more than one scenario, and the first one is never
selected. The steps mutate and read one harness-provided counter, so the
assertion after the call proves that the generated binding ran the selected
scenario and shared its context between steps. The explicit `main` keeps the
step definitions at crate scope, which is where the inventory registration they
generate is supported.

```rust
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use rstest_bdd::StepResult;
use rstest_bdd_harness::{HarnessAdapter, HarnessResult, ScenarioRunRequest};
use rstest_bdd_macros::{given, scenario, then, when};

/// Counts harness runs so the doctest can prove the binding executed.
static RUNS: AtomicUsize = AtomicUsize::new(0);

/// Records the value the final step read from the shared context.
static OBSERVED: AtomicU32 = AtomicU32::new(0);

/// A minimal local adapter that gives every step one shared counter.
#[derive(Default)]
struct CounterHarness;

impl HarnessAdapter for CounterHarness {
    type Context = Cell<u32>;

    fn run<T>(&self, request: ScenarioRunRequest<'_, Self::Context, T>) -> HarnessResult<T> {
        RUNS.fetch_add(1, Ordering::SeqCst);
        Ok(request.run(Cell::new(0)))
    }
}

#[given("the counter starts at {start:u32}")]
fn counter_starts_at(
    #[harness_context] counter: &Cell<u32>,
    start: u32,
) -> StepResult<(), String> {
    counter.set(start);
    Ok(())
}

#[when("the counter advances by {delta:u32}")]
fn counter_advances(
    #[harness_context] counter: &Cell<u32>,
    delta: u32,
) -> StepResult<(), String> {
    counter.set(counter.get() + delta);
    Ok(())
}

#[then("the counter reads {expected:u32}")]
fn counter_reads(
    #[harness_context] counter: &Cell<u32>,
    expected: u32,
) -> StepResult<(), String> {
    let observed = counter.get();
    OBSERVED.store(observed, Ordering::SeqCst);
    if observed == expected {
        Ok(())
    } else {
        Err(format!("expected {expected}, read {observed}"))
    }
}

#[scenario(
    path = "tests/features/callable_scenario.feature",
    index = 1,
    harness = CounterHarness,
    attributes = []
)]
fn published_callable_scenario() {}

fn main() {
    // An explicit `main` keeps every item above at crate scope, so the step
    // macros register with the inventory rather than inside a function body.
    published_callable_scenario();
    assert_eq!(
        RUNS.load(Ordering::SeqCst),
        1,
        "the generated binding must run the scenario exactly once"
    );
    assert_eq!(
        OBSERVED.load(Ordering::SeqCst),
        10,
        "the steps must observe one shared harness context"
    );
}
```
