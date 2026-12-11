# Tokio reminders example

This example crate demonstrates writing behaviour-driven development (BDD)
tests with the first-party `TokioHarness` from `rstest-bdd-harness-tokio`. The
scenarios rely on harness-led attribute-policy defaults and model a small
reminder service that queues local Tokio tasks. One scenario delivers the
queued reminders from an `async fn` step that awaits `flush()`, which the
harness polls until every reminder task has completed.

## Running the tests

Execute the example suite with:

```bash
cargo test -p tokio-reminders
```

The BDD scenarios live in `tests/features/reminders.feature`. Step definitions
in `tests/reminders.rs` demonstrate:

- Binding first-party Tokio scenarios with `harness = TokioHarness` alone.
- Relying on the macro to infer `TokioAttributePolicy` from the first-party
  harness path.
- Using `async fn` step definitions under `TokioHarness`.
- Awaiting `flush()` inside a step, so the step suspends until the spawned
  reminder tasks have run, and the next step observes their results.

Unit tests and the doctest for `ReminderService` live in `src/lib.rs`. They
show the same `flush().await` pattern outside a scenario.
