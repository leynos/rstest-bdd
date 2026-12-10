//! Applying a completed file-index result through one shared skeleton.
//!
//! Feature and Rust saves both record an indexing outcome before dispatching
//! to pipeline-specific state mutation and diagnostic publication.
//! [`apply_index_result`] owns that common skeleton so neither pipeline can
//! silently omit the metric, while [`SavePipeline`] and
//! [`IndexOutcomeMapping`] keep each pipeline's context and metric labels in
//! its own adapter.

use std::path::Path;

use super::{
    diagnostics::FeatureDiagnosticPublication,
    text_document::indexing_metrics::record_indexing_outcome,
};
use crate::server::ServerState;

/// The metric label and error mapping for one indexing pipeline.
pub(super) struct IndexOutcomeMapping<E> {
    /// Value of the metric's `operation` label, such as `"feature"`.
    pub(super) operation: &'static str,
    /// Maps the pipeline's error to its bounded metric outcome label.
    pub(super) outcome_for_error: fn(&E) -> &'static str,
}

/// One save pipeline application: the shared context and metric labels.
pub(super) struct SavePipeline<'a, E> {
    /// Server state the pipeline mutates.
    pub(super) state: &'a mut ServerState,
    /// Path of the saved file.
    pub(super) path: &'a Path,
    /// When diagnostics should be published for this application.
    pub(super) diagnostic_publication: FeatureDiagnosticPublication,
    /// Metric label and error mapping for this pipeline.
    pub(super) outcomes: IndexOutcomeMapping<E>,
}

/// Record an index result's metric outcome and dispatch to the pipeline's
/// own success or error handling.
///
/// `on_success` and `on_error` receive the server state and the saved path so
/// each pipeline keeps ownership of its logging, state mutation, and
/// diagnostic publication. In particular, clearing stale diagnostics belongs
/// to the error closure: the Rust pipeline clears them, while the feature
/// pipeline leaves previously published diagnostics alone.
pub(super) fn apply_index_result<T, E>(
    pipeline: SavePipeline<'_, E>,
    index_result: Result<T, E>,
    on_success: impl FnOnce(&mut ServerState, &Path, T, FeatureDiagnosticPublication),
    on_error: impl FnOnce(&mut ServerState, &Path, &E),
) {
    let SavePipeline {
        state,
        path,
        diagnostic_publication,
        outcomes,
    } = pipeline;
    match index_result {
        Ok(value) => {
            record_indexing_outcome(outcomes.operation, "success");
            on_success(state, path, value, diagnostic_publication);
        }
        Err(error) => {
            record_indexing_outcome(outcomes.operation, (outcomes.outcome_for_error)(&error));
            on_error(state, path, &error);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Property tests for the shared index-result skeleton.

    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

    use ::metrics::{
        Counter,
        CounterFn,
        Gauge,
        Histogram,
        Key,
        KeyName,
        Metadata,
        Recorder,
        SharedString,
        Unit,
        with_local_recorder,
    };
    use proptest::prelude::*;

    use super::*;
    use crate::config::ServerConfig;

    /// One recorded `(operation, outcome)` label pair.
    type Outcome = (String, String);

    /// Counts the label pairs recorded through the indexing-outcome counter.
    #[derive(Clone, Default)]
    struct OutcomeRecorder {
        /// Recorded outcomes, one entry per increment.
        outcomes: Arc<Mutex<Vec<Outcome>>>,
    }

    impl OutcomeRecorder {
        /// Lock the recorded outcomes, recovering a poisoned test lock.
        fn outcomes(&self) -> MutexGuard<'_, Vec<Outcome>> {
            self.outcomes.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Discard the outcomes from the previous property case.
        fn clear(&self) { self.outcomes().clear(); }
    }

    /// One recorded counter handle.
    struct RecordedCounter {
        /// Shared record owned by the enclosing recorder.
        outcomes: Arc<Mutex<Vec<Outcome>>>,
        /// Value of the `operation` label.
        operation: String,
        /// Value of the `outcome` label.
        outcome: String,
    }

    impl CounterFn for RecordedCounter {
        fn increment(&self, _value: u64) {
            self.outcomes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((self.operation.clone(), self.outcome.clone()));
        }

        fn absolute(&self, value: u64) { self.increment(value); }
    }

    impl Recorder for OutcomeRecorder {
        fn describe_counter(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn describe_gauge(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn describe_histogram(&self, _: KeyName, _: Option<Unit>, _: SharedString) {}

        fn register_counter(&self, key: &Key, _: &Metadata<'_>) -> Counter {
            let label = |name: &str| {
                key.labels()
                    .find(|label| label.key() == name)
                    .map_or_else(String::new, |label| label.value().to_owned())
            };
            Counter::from_arc(Arc::new(RecordedCounter {
                outcomes: Arc::clone(&self.outcomes),
                operation: label("operation"),
                outcome: label("outcome"),
            }))
        }

        fn register_gauge(&self, _: &Key, _: &Metadata<'_>) -> Gauge { Gauge::noop() }

        fn register_histogram(&self, _: &Key, _: &Metadata<'_>) -> Histogram { Histogram::noop() }
    }

    /// Recorder shared by every property case.
    ///
    /// The `metrics` crate caches a counter handle per thread and key, so the
    /// same recorder has to serve every case or later cases would keep
    /// incrementing a handle owned by the first case's recorder.
    static RECORDER: OnceLock<OutcomeRecorder> = OnceLock::new();

    /// Return the shared property-test recorder.
    fn recorder() -> &'static OutcomeRecorder { RECORDER.get_or_init(OutcomeRecorder::default) }

    /// Outcome label the probe error mapper returns.
    const ERROR_OUTCOME: &str = "probe-error";

    /// Map any probe error to its fixed outcome label.
    fn probe_outcome(_: &String) -> &'static str { ERROR_OUTCOME }

    proptest! {
        /// The helper records exactly one outcome and invokes exactly the
        /// closure matching the result, forwarding the value, error, and gate.
        #[test]
        fn apply_index_result_records_one_outcome_and_dispatches_once(
            is_ok in any::<bool>(),
            value in -100i64..100,
            error in "[a-z]{0,10}",
            immediate in any::<bool>(),
        ) {
            let recorder = recorder();
            recorder.clear();
            let publication = if immediate {
                FeatureDiagnosticPublication::Immediate
            } else {
                FeatureDiagnosticPublication::DeferredReplay
            };
            let mut state = ServerState::new(ServerConfig::default());
            let path = std::env::temp_dir().join("save-pipeline-probe.rs");
            let result = if is_ok {
                Ok(value)
            } else {
                Err(error.clone())
            };
            let dispatch = Mutex::new(Vec::new());
            with_local_recorder(recorder, || {
                apply_index_result(
                    SavePipeline {
                        state: &mut state,
                        path: &path,
                        diagnostic_publication: publication,
                        outcomes: IndexOutcomeMapping {
                            operation: "probe",
                            outcome_for_error: probe_outcome,
                        },
                    },
                    result,
                    |_state, _path, success, gate| {
                        let immediate = matches!(
                            gate,
                            FeatureDiagnosticPublication::Immediate
                        );
                        dispatch
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(("success", success.to_string(), immediate));
                    },
                    |_state, _path, failure| {
                        dispatch
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(("error", failure.clone(), false));
                    },
                );
            });
            let outcomes = recorder.outcomes();
            prop_assert_eq!(outcomes.len(), 1);
            let recorded = outcomes
                .first()
                .ok_or_else(|| TestCaseError::fail("one outcome must be recorded"))?;
            let expected_outcome = if is_ok { "success" } else { ERROR_OUTCOME };
            prop_assert_eq!(
                recorded,
                &("probe".to_owned(), expected_outcome.to_owned())
            );
            drop(outcomes);
            let dispatch = dispatch
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner);
            prop_assert_eq!(dispatch.len(), 1);
            let first = dispatch
                .first()
                .ok_or_else(|| TestCaseError::fail("exactly one closure must run"))?;
            if is_ok {
                prop_assert_eq!(first, &("success", value.to_string(), immediate));
            } else {
                prop_assert_eq!(first, &("error", error, false));
            }
        }
    }
}
