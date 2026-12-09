//! Behavioural tests for per-row Examples tags through `scenarios!`.
//!
//! Each generated test is delegated to [`RowTagHarness`], which inspects the
//! metadata handed to a harness adapter, runs the scenario, and compares the
//! recorded report with that metadata. The harness sees the same per-row tag
//! set that in-process reporting records: feature and scenario tags plus the
//! tags of the one Examples block that produced the row, and no tags from
//! sibling blocks.
//!
//! A child-process matrix runs the generated `rstest` cases directly, with
//! fail-on-skipped enabled and disabled, so the tests also prove that the
//! generated cases bind the right row rather than only that the token helpers
//! agree with each other.

use std::{
    process::Command,
    sync::{Mutex, MutexGuard},
};

use rstest::rstest;
use rstest_bdd::reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, scenarios, then};

/// Serializes harness runs so the shared report collector can be drained safely.
///
/// Under `cargo test`, generated cases run as threads in one process. Holding
/// this lock across drain, run, and drain keeps each case's record isolated.
/// Under nextest each case is its own process, where the lock is uncontended.
static REPORT_LOCK: Mutex<()> = Mutex::new(());

/// Provider captured by the current step, so tags can be tied to the row value.
static LAST_PROVIDER: Mutex<Option<String>> = Mutex::new(None);

/// Lock a mutex, recovering from poison in test code.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[given("the {provider} integration is unavailable")]
fn unavailable_integration(provider: String) {
    let message = format!("{provider} integration is unavailable");
    *lock(&LAST_PROVIDER) = Some(provider);
    rstest_bdd::skip!(message);
}

#[given("a scenario will be skipped")]
fn skip_scenario() {
    rstest_bdd::skip!("skip requested for coverage");
}

#[given("the {provider} integration is available")]
fn available_integration(provider: String) { *lock(&LAST_PROVIDER) = Some(provider); }

#[then("a trailing step executes")]
fn trailing_step_executes() {
    panic!("the trailing step must be bypassed after the skip");
}

/// Assert per-row tag composition, report status, and skip policy.
#[derive(Default)]
struct RowTagHarness;

/// The Examples block that produced the current case, inferred from its tags.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockClass {
    /// The case belongs to the `@optional` block.
    Optional,
    /// The case belongs to the `@required` block.
    Required,
    /// The case belongs to the `@available` block.
    Available,
    /// The case belongs to the `@bypass` block.
    Bypass,
}

impl BlockClass {
    /// Classify a case, returning `None` unless one block tag is present.
    fn from_tags(tags: &[String]) -> Option<Self> {
        let has = |tag: &str| tags.iter().any(|value| value == tag);
        let classes = [
            (has("@optional"), Self::Optional),
            (has("@required"), Self::Required),
            (has("@available"), Self::Available),
            (has("@bypass"), Self::Bypass),
        ];
        let mut found = None;
        for (present, class) in classes {
            if present {
                if found.is_some() {
                    return None;
                }
                found = Some(class);
            }
        }
        found
    }

    /// The provider row value expected for this block class.
    fn expected_provider(self) -> &'static str {
        match self {
            Self::Optional | Self::Bypass => "preview",
            Self::Required => "stable",
            Self::Available => "healthy",
        }
    }
}

/// The current case's name, effective tags, and inferred block class.
struct CaseContext {
    /// Scenario name as recorded in reports and harness metadata.
    name: String,
    /// Effective tags for this row, including feature and scenario scopes.
    tags: Vec<String>,
    /// Which Examples block produced this case.
    class: BlockClass,
}

impl CaseContext {
    /// Capture the name, tags, and block class from a harness request.
    fn from_request<T>(request: &StdScenarioRunRequest<'_, T>) -> Self {
        let name = request.metadata().scenario_name().to_owned();
        let tags = request.metadata().tags().to_vec();
        let Some(class) = BlockClass::from_tags(&tags) else {
            panic!("case {name:?} must carry exactly one Examples block class, got {tags:?}");
        };
        Self { name, tags, class }
    }

    /// Whether the effective tag set contains `tag`.
    fn has_tag(&self, tag: &str) -> bool { self.tags.iter().any(|value| value == tag) }
}

impl HarnessAdapter for RowTagHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        let case = CaseContext::from_request(&request);
        assert_case_tags(&case);

        let _guard = lock(&REPORT_LOCK);
        let _ = drain_reports();
        *lock(&LAST_PROVIDER) = None;
        let result = request.run_without_context();
        let record = take_record(&case);
        assert_recorded_tags(&case, &record);
        assert_status_and_policy(&case, &record);
        assert_provider_matches(&case);

        #[cfg(feature = "diagnostics")]
        {
            if case.class == BlockClass::Bypass {
                assert_trailing_step_bypassed();
            }
        }

        Ok(result)
    }
}

/// Assert the case carries the row's skip tag and both shared scopes.
///
/// `CaseContext::from_request` has already rejected a tag set that names no
/// block or more than one block.
fn assert_case_tags(case: &CaseContext) {
    assert_eq!(
        case.has_tag("@allow_skipped"),
        case.class == BlockClass::Optional,
        "case {:?}: @allow_skipped must belong only to the optional block",
        case.name,
    );
    assert!(
        case.has_tag("@feature_scope"),
        "case {:?}: feature tags must reach every row, got {:?}",
        case.name,
        case.tags,
    );
    assert!(
        case.has_tag("@scenario_scope"),
        "case {:?}: scenario tags must reach every row, got {:?}",
        case.name,
        case.tags,
    );
}

/// Drain the collector and return the record for the current case.
fn take_record(case: &CaseContext) -> ScenarioRecord {
    let mut records = drain_reports();
    let Some(index) = records
        .iter()
        .position(|record| record.scenario_name() == case.name)
    else {
        panic!("case {:?} should record a report: {records:?}", case.name);
    };
    records.swap_remove(index)
}

/// Assert the report carries exactly the harness metadata tags.
fn assert_recorded_tags(case: &CaseContext, record: &ScenarioRecord) {
    let recorded: Vec<&str> = record.tags().iter().map(String::as_str).collect();
    let expected: Vec<&str> = case.tags.iter().map(String::as_str).collect();
    assert_eq!(
        recorded, expected,
        "case {:?}: report tags must equal harness metadata tags",
        case.name,
    );
}

/// Assert the recorded status and the row's own skip policy.
fn assert_status_and_policy(case: &CaseContext, record: &ScenarioRecord) {
    if case.class == BlockClass::Available {
        assert!(
            matches!(record.status(), ScenarioStatus::Passed),
            "case {:?}: the available row should pass, got {:?}",
            case.name,
            record.status(),
        );
        return;
    }
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "case {:?}: expected a skip, got {:?}",
            case.name,
            record.status(),
        );
    };
    assert_eq!(
        details.allow_skipped(),
        case.class == BlockClass::Optional,
        "case {:?}: the skip record must use the row's own policy",
        case.name,
    );
    assert!(
        !details.forced_failure(),
        "case {:?}: default policy must not force the skip",
        case.name,
    );
}

/// Assert the row value that executed matches the block the tags name.
fn assert_provider_matches(case: &CaseContext) {
    if !matches!(
        case.name.as_str(),
        "Check <provider>" | "Pass <provider>" | "Bypass <provider>"
    ) {
        return;
    }
    let provider = lock(&LAST_PROVIDER).clone();
    assert_eq!(
        provider.as_deref(),
        Some(case.class.expected_provider()),
        "case {:?}: tags must match the provider that executed",
        case.name,
    );
}

/// Assert the trailing step after a skip is recorded in the diagnostics registry.
#[cfg(feature = "diagnostics")]
fn assert_trailing_step_bypassed() {
    let Ok(json) = rstest_bdd::dump_registry() else {
        panic!("the registry dump should serialize");
    };
    let Ok(dump) = serde_json::from_str::<serde_json::Value>(&json) else {
        panic!("the registry dump should parse: {json}");
    };
    let Some(steps) = dump.get("steps").and_then(serde_json::Value::as_array) else {
        panic!("the registry dump should contain steps: {json}");
    };
    assert!(
        steps.iter().any(|step| {
            step.get("pattern").and_then(serde_json::Value::as_str)
                == Some("a trailing step executes")
                && step.get("bypassed").and_then(serde_json::Value::as_bool) == Some(true)
        }),
        "the trailing step should be recorded as bypassed: {json}",
    );
}

mod all_rows {
    //! Unfiltered discovery generates every block's rows.

    use super::*;

    scenarios!("tests/features/row_tags", harness = RowTagHarness);
}

mod optional_rows {
    //! A tag filter keeps only the block that names it.

    use super::*;

    scenarios!(
        "tests/features/row_tags",
        tags = "@optional",
        harness = RowTagHarness,
    );
}

mod required_rows {
    //! The sibling block must not inherit `@allow_skipped`.

    use super::*;

    scenarios!(
        "tests/features/row_tags",
        tags = "@required",
        harness = RowTagHarness,
    );
}

/// Run the generated tests in a child test process under a skip policy.
fn run_child(filter: &str, fail_on_skipped: bool) -> std::process::Output {
    let Ok(exe) = std::env::current_exe() else {
        panic!("test binary path should resolve");
    };
    let Ok(output) = Command::new(exe)
        .args(["--test-threads=1", "--nocapture", filter])
        .env(
            "RSTEST_BDD_FAIL_ON_SKIPPED",
            if fail_on_skipped { "1" } else { "0" },
        )
        .output()
    else {
        panic!("child test process should run");
    };
    output
}

/// Combine a child process's standard streams for assertion diagnostics.
fn child_output(output: &std::process::Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    )
}

/// Generated cases bind the matching row to its own skip policy.
#[rstest]
#[case::unfiltered_disabled("all_rows::row_tags_scenarios::row_tags_check_provider", false, false)]
#[case::unfiltered_enabled("all_rows::row_tags_scenarios::row_tags_check_provider", true, true)]
#[case::filtered_optional_enabled(
    "optional_rows::row_tags_scenarios::row_tags_check_provider",
    true,
    false
)]
#[case::filtered_required_enabled(
    "required_rows::row_tags_scenarios::row_tags_check_provider",
    true,
    true
)]
#[case::placeholder_free_disabled(
    "all_rows::row_tags_scenarios::row_tags_rows_without_placeholders",
    false,
    false
)]
#[case::placeholder_free_enabled(
    "all_rows::row_tags_scenarios::row_tags_rows_without_placeholders",
    true,
    true
)]
fn generated_cases_bind_rows_to_their_own_skip_policy(
    #[case] filter: &str,
    #[case] fail_on_skipped: bool,
    #[case] should_fail: bool,
) {
    let output = run_child(filter, fail_on_skipped);
    let text = child_output(&output);
    assert!(
        !text.contains("running 0 tests"),
        "child filter {filter:?} selected no cases:\n{text}",
    );
    assert_eq!(
        !output.status.success(),
        should_fail,
        "child run for {filter:?} (fail_on_skipped={fail_on_skipped}) had the wrong status:\n{text}",
    );
    if filter.starts_with("all_rows") && fail_on_skipped {
        assert!(
            text.contains("case_1 ... ok") && text.contains("case_2 ... FAILED"),
            "the optional case must pass and the required case must fail:\n{text}",
        );
        assert!(
            text.contains("Scenario skipped with fail_on_skipped enabled"),
            "the forced failure should report the row policy:\n{text}",
        );
    }
}
