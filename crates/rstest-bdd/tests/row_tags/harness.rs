//! Harness and step fixtures for per-row Examples tag tests.
//!
//! The harness asserts the effective tags, recorded report, skip policy, and
//! provider tie for each generated case. Ordinary discovery leaves the
//! skipping steps inert; only the marked child matrix applies a policy.

use std::sync::{Mutex, MutexGuard};

use rstest_bdd::reporting::{ScenarioRecord, ScenarioStatus, drain as drain_reports};
use rstest_bdd_harness::{HarnessAdapter, HarnessError, StdScenarioRunRequest};
use rstest_bdd_macros::{given, then};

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
    if !super::row_tag_child_matrix::is_child_env() {
        return;
    }
    let message = format!("{provider} integration is unavailable");
    *lock(&LAST_PROVIDER) = Some(provider);
    rstest_bdd::skip!(message);
}

#[given("a scenario will be skipped")]
fn skip_scenario() {
    if !super::row_tag_child_matrix::is_child_env() {
        return;
    }
    rstest_bdd::skip!("skip requested for coverage");
}

#[given("the {provider} integration is available")]
fn available_integration(provider: String) { *lock(&LAST_PROVIDER) = Some(provider); }

#[then("a trailing step executes")]
fn trailing_step_executes() {
    if !super::row_tag_child_matrix::is_child_env() {
        return;
    }
    panic!("the trailing step must be bypassed after the skip");
}

/// Assert per-row tag composition, report status, and skip policy.
#[derive(Default)]
pub(super) struct RowTagHarness;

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

    /// The exact effective tag set this row must carry.
    fn expected_tags(&self) -> Vec<&'static str> {
        match self.class {
            BlockClass::Optional => vec![
                "@feature_scope",
                "@scenario_scope",
                "@optional",
                "@allow_skipped",
            ],
            BlockClass::Required => vec!["@feature_scope", "@scenario_scope", "@required"],
            BlockClass::Available => vec!["@feature_scope", "@scenario_scope", "@available"],
            BlockClass::Bypass => vec!["@feature_scope", "@scenario_scope", "@bypass"],
        }
    }

    /// The skip message this row's step must produce.
    fn expected_skip_message(&self) -> String {
        if self.name.starts_with("Rows without placeholders") {
            "skip requested for coverage".to_owned()
        } else {
            format!(
                "{} integration is unavailable",
                self.class.expected_provider()
            )
        }
    }
}

impl HarnessAdapter for RowTagHarness {
    type Context = ();

    fn run<T>(&self, request: StdScenarioRunRequest<'_, T>) -> Result<T, HarnessError> {
        let case = CaseContext::from_request(&request);
        assert_case_tags(&case);
        if !super::row_tag_child_matrix::is_child_env() {
            // Ordinary discovery keeps the skipping steps inert; only the
            // explicitly marked matrix children apply a skip policy.
            return Ok(request.run_without_context());
        }

        let guard = lock(&REPORT_LOCK);
        let _ = drain_reports();
        *lock(&LAST_PROVIDER) = None;
        // A required row under fail-on-skipped records its report and then
        // panics. Catch that panic so the record can be asserted before the
        // panic is resumed, preserving the real test failure.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            request.run_without_context()
        }));
        let record = take_record(&case);
        assert_recorded_tags(&case, &record);
        let forced_failure = assert_status_and_policy(&case, &record);
        assert_provider_matches(&case);

        #[cfg(feature = "diagnostics")]
        {
            if case.class == BlockClass::Bypass {
                assert_trailing_step_bypassed(&case);
            }
        }
        if forced_failure {
            // The resumed panic below and an assertion panic would both make
            // libtest report FAILED. This marker, printed only after every
            // assertion passed, is what the parent matrix requires. It goes to
            // stderr because libtest writes `test <name> ... ` to stdout
            // without a newline, and a stdout marker would split the expected
            // `... FAILED` result line. The write is explicit rather than
            // `eprintln!` because this repository denies `print_stderr`.
            use std::io::Write as _;
            let _ = writeln!(
                std::io::stderr(),
                "{}: {}",
                super::row_tag_child_matrix::ASSERTION_MARKER,
                case.name
            );
        }
        drop(guard);

        match outcome {
            Ok(value) => {
                assert!(
                    !forced_failure,
                    "case {:?}: a forced failure must panic",
                    case.name,
                );
                Ok(value)
            }
            Err(payload) => {
                assert!(
                    forced_failure,
                    "case {:?}: the scenario panicked without a forced skip",
                    case.name,
                );
                std::panic::resume_unwind(payload);
            }
        }
    }
}

/// Assert the case carries exactly the row's effective tag set.
///
/// `CaseContext::from_request` has already rejected a tag set that names no
/// block or more than one block. Exact equality here rejects any extra tag, so
/// a sibling block's tag cannot leak into the row unnoticed.
fn assert_case_tags(case: &CaseContext) {
    let expected = case.expected_tags();
    let actual: Vec<&str> = case.tags.iter().map(String::as_str).collect();
    assert_eq!(
        actual, expected,
        "case {:?}: effective tags must be exactly the feature, scenario, and block tags",
        case.name,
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
///
/// Returns whether fail-on-skipped must have forced this row to fail.
fn assert_status_and_policy(case: &CaseContext, record: &ScenarioRecord) -> bool {
    if case.class == BlockClass::Available {
        assert!(
            matches!(record.status(), ScenarioStatus::Passed),
            "case {:?}: the available row should pass, got {:?}",
            case.name,
            record.status(),
        );
        return false;
    }
    let ScenarioStatus::Skipped(details) = record.status() else {
        panic!(
            "case {:?}: expected a skip, got {:?}",
            case.name,
            record.status(),
        );
    };
    let allow_skipped = case.class == BlockClass::Optional;
    assert_eq!(
        details.allow_skipped(),
        allow_skipped,
        "case {:?}: the skip record must use the row's own policy",
        case.name,
    );
    let expected_message = case.expected_skip_message();
    assert_eq!(
        details.message(),
        Some(expected_message.as_str()),
        "case {:?}: the skip record must carry the row's own reason",
        case.name,
    );
    let forced_failure = rstest_bdd::config::fail_on_skipped() && !allow_skipped;
    assert_eq!(
        details.forced_failure(),
        forced_failure,
        "case {:?}: fail_on_skipped must combine with the row's own decision",
        case.name,
    );
    forced_failure
}

/// Assert the row value that executed matches the block the tags name.
///
/// The runtime name is the row's rendered title, so the provider-bearing
/// outlines (`Check <provider>`, `Pass <provider>`, `Bypass <provider>`) arrive
/// as e.g. `Check stable`. Match by prefix to recognize them; the
/// placeholder-free outline renders unchanged and has no provider step, so it is
/// skipped.
fn assert_provider_matches(case: &CaseContext) {
    let has_provider_step = ["Check ", "Pass ", "Bypass "]
        .iter()
        .any(|prefix| case.name.starts_with(prefix));
    if !has_provider_step {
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

/// Assert the trailing step after a skip is recorded with the row's tags.
#[cfg(feature = "diagnostics")]
fn assert_trailing_step_bypassed(case: &CaseContext) {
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
    let Some(bypassed) = dump
        .get("bypassed_steps")
        .and_then(serde_json::Value::as_array)
    else {
        panic!("the registry dump should contain bypassed_steps: {json}");
    };
    let expected: Vec<&str> = case.expected_tags();
    assert!(
        bypassed.iter().any(|entry| {
            entry
                .get("scenario_name")
                .and_then(serde_json::Value::as_str)
                == Some(case.name.as_str())
                && entry.get("pattern").and_then(serde_json::Value::as_str)
                    == Some("a trailing step executes")
                && entry
                    .get("tags")
                    .and_then(serde_json::Value::as_array)
                    .is_some_and(|tags| {
                        tags.iter()
                            .filter_map(serde_json::Value::as_str)
                            .eq(expected.iter().copied())
                    })
        }),
        "the bypass record must carry the row's effective tags: {json}",
    );
}
