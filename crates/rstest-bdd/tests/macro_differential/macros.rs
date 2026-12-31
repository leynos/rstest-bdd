//! The macro-generated scenarios the differential tests invoke.
//!
//! Every `#[scenario(..., attributes = [])]` here is a callable binding: it
//! emits the same lowered plan and bridge call as a generated test, without a
//! test attribute, so the differential harness can call it under
//! `catch_unwind`. The `scenarios!` suites below are generated as ordinary
//! tests and run in the normal suite as well.

pub(crate) mod failing {
    //! Callable binding for the failing scenario.

    use rstest_bdd_macros::scenario;

    #[scenario(
        path = "tests/features/macro_differential_policy/policy.feature",
        name = "A failing step stops the scenario",
        attributes = []
    )]
    fn failing_scenario() {}

    /// Callable for the failing scenario.
    pub(crate) const RUN: fn() = failing_scenario;
}

pub(crate) mod unattributed_skip {
    //! Callable binding for the unattributed skip scenario.

    use rstest_bdd_macros::scenario;

    #[scenario(
        path = "tests/features/macro_differential_policy/policy.feature",
        name = "An unattributed skip obeys the fail_on_skipped policy",
        attributes = []
    )]
    fn unattributed_skip_scenario() {}

    /// Callable for the unattributed skip scenario.
    pub(crate) const RUN: fn() = unattributed_skip_scenario;
}

pub(crate) mod regular {
    //! Callable bindings for the regular scenarios.

    use rstest_bdd_macros::scenario;

    #[scenario(
        path = "tests/features/macro_differential/vocabulary.feature",
        name = "Regular passing scenario with a value return",
        attributes = []
    )]
    fn value_scenario() {}

    #[scenario(
        path = "tests/features/macro_differential/vocabulary.feature",
        name = "Rule background precedes its scenario steps",
        attributes = []
    )]
    fn rule_scenario() {}

    #[scenario(
        path = "tests/features/macro_differential_policy/policy.feature",
        name = "A permitted skip stops the scenario",
        attributes = []
    )]
    fn allowed_skip_scenario() {}

    /// Callable for the value-return scenario.
    pub(crate) const VALUE: fn() = value_scenario;
    /// Callable for the Rule-background scenario.
    pub(crate) const RULE: fn() = rule_scenario;
    /// Callable for the permitted skip scenario.
    pub(crate) const ALLOWED_SKIP: fn() = allowed_skip_scenario;
}

pub(crate) mod full_suite {
    //! Every scenario in the directory, generated with no tag filter.

    use rstest_bdd_macros::scenarios;

    use crate::steps::{DifferentialValue, differential_value_fixture};

    scenarios!(
        "tests/features/macro_differential",
        fixtures = [differential_value_fixture: DifferentialValue],
    );
}

pub(crate) mod filtered_suite {
    //! The `@fast` filter keeps the regular scenario and the outline's `@fast`
    //! block; the `@slow` row and the untagged scenarios are pruned.

    use rstest_bdd_macros::scenarios;

    use crate::steps::{DifferentialValue, differential_value_fixture};

    scenarios!(
        "tests/features/macro_differential",
        tags = "@fast",
        fixtures = [differential_value_fixture: DifferentialValue],
    );
}

pub(crate) mod custom_harness_suite {
    //! A regular scenario run through a custom harness adapter.
    //!
    //! The harness records the metadata it was handed and then runs the body,
    //! so the plan, steps and reporting record are produced by the same bridge
    //! as the unharnassed path while the harness wraps the execution.

    use std::sync::{
        LazyLock,
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
    use rstest_bdd_macros::scenario;

    /// The metadata the harness most recently saw.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct SeenMetadata {
        /// The feature path.
        pub(crate) feature_path: String,
        /// The scenario name.
        pub(crate) scenario_name: String,
        /// The scenario line.
        pub(crate) scenario_line: u32,
        /// The scenario tags.
        pub(crate) tags: Vec<String>,
    }

    static SEEN: LazyLock<Mutex<Vec<SeenMetadata>>> = LazyLock::new(|| Mutex::new(Vec::new()));
    static RUNS: AtomicUsize = AtomicUsize::new(0);

    /// A harness that records metadata and runs the scenario body.
    #[derive(Default)]
    pub(crate) struct MetadataHarness;

    impl HarnessAdapter for MetadataHarness {
        type Context = ();

        fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
            let metadata = request.metadata();
            SEEN.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(SeenMetadata {
                    feature_path: metadata.feature_path().to_owned(),
                    scenario_name: metadata.scenario_name().to_owned(),
                    scenario_line: metadata.scenario_line(),
                    tags: metadata.tags().to_vec(),
                });
            RUNS.fetch_add(1, Ordering::SeqCst);
            Ok(request.run_without_context())
        }
    }

    #[scenario(
        path = "tests/features/macro_differential/vocabulary.feature",
        name = "Regular passing scenario with a value return",
        harness = MetadataHarness,
    )]
    #[ignore = "invoked by the custom harness differential test"]
    fn value_scenario_under_harness() {}

    mod filtered {
        //! The `@fast` scenarios run through the harness as generated tests.

        use rstest_bdd_macros::scenarios;

        use super::MetadataHarness;

        scenarios!(
            "tests/features/macro_differential",
            tags = "@fast",
            harness = MetadataHarness,
        );
    }
}
