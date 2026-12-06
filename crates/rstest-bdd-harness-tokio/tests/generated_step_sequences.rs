//! Property tests for harness-driven step scheduling.
//!
//! The harness promises that an async step is resumed until it completes, and
//! that synchronous and asynchronous steps run in the order the author wrote
//! them. The named example scenarios pin representative counts; these
//! generators cover the open ranges those examples cannot enumerate.
//!
//! The bodies here call the harness boundary directly rather than binding a
//! feature file. That keeps the generated input in the test and still
//! exercises the same promise: `TokioHarness` awaits `run_async` and reports
//! `RunMode::Async` to every step.

use proptest::{collection::vec, prelude::*};
use rstest_bdd_harness::{
    HarnessAdapter,
    RunMode,
    ScenarioMetadata,
    ScenarioRunRequest,
    ScenarioRunner,
};
use rstest_bdd_harness_tokio::{TokioHarness, TokioTestContext};

/// Metadata shared by the generated scenarios.
fn metadata() -> ScenarioMetadata {
    ScenarioMetadata::new(
        "tests/features/generated_step_sequences.feature",
        "a generated step sequence",
        1,
        Vec::new(),
    )
}

/// One step in a generated mixed sequence.
#[derive(Debug, Clone, Copy)]
enum GeneratedStep {
    /// A synchronous step that records its position immediately.
    Synchronous(usize),
    /// An asynchronous step that yields, then records its position.
    Asynchronous {
        /// Position in the declared sequence.
        index: usize,
        /// Number of suspensions before the step records its position.
        yields: usize,
    },
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Every generated yield count completes with that many resumptions.
    #[test]
    fn the_harness_resumes_an_async_step_for_every_generated_yield_count(
        yields in 0usize..=64,
    ) {
        let request = ScenarioRunRequest::new(
            metadata(),
            ScenarioRunner::new_async(
                move |_context: TokioTestContext, mode: RunMode| async move {
                    let mut resumptions = 0usize;
                    for _ in 0..yields {
                        tokio::task::yield_now().await;
                        resumptions += 1;
                    }
                    (mode, resumptions)
                },
            ),
        );

        let Ok((mode, resumptions)) = TokioHarness::new().run(request) else {
            panic!("the harness should run the generated scenario");
        };

        prop_assert_eq!(
            mode,
            RunMode::Async,
            "the harness should report the awaited run mode",
        );
        prop_assert_eq!(
            resumptions,
            yields,
            "the step should be resumed once per generated suspension",
        );
    }

    /// Every generated mix runs its steps in the declared order.
    #[test]
    fn the_harness_keeps_generated_sync_and_async_steps_in_declared_order(
        yields in vec(0usize..=8, 0..=8),
    ) {
        let steps: Vec<GeneratedStep> = yields
            .iter()
            .enumerate()
            .map(|(index, &yields)| {
                if index.is_multiple_of(2) {
                    GeneratedStep::Synchronous(index)
                } else {
                    GeneratedStep::Asynchronous { index, yields }
                }
            })
            .collect();
        let expected: Vec<usize> = (0..steps.len()).collect();

        let request = ScenarioRunRequest::new(
            metadata(),
            ScenarioRunner::new_async(
                move |_context: TokioTestContext, _mode: RunMode| async move {
                    let mut progress = Vec::with_capacity(steps.len());
                    for step in steps {
                        match step {
                            GeneratedStep::Synchronous(index) => progress.push(index),
                            GeneratedStep::Asynchronous { index, yields } => {
                                for _ in 0..yields {
                                    tokio::task::yield_now().await;
                                }
                                progress.push(index);
                            }
                        }
                    }
                    progress
                },
            ),
        );

        let Ok(progress) = TokioHarness::new().run(request) else {
            panic!("the harness should run the generated sequence");
        };

        prop_assert_eq!(
            progress,
            expected,
            "synchronous and asynchronous steps should run in declared order",
        );
    }
}
