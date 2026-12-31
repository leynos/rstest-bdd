//! Diagnostics fixture to expose skip reporting to cargo-bdd.
//!
//! When the diagnostics runner (`cargo bdd`) requests a registry dump the
//! environment variable `RSTEST_BDD_DUMP_STEPS` is present. We synthesize a
//! couple of scenario outcomes in that mode so the CLI can exercise the
//! reporting pipeline without running a full behaviour suite.

#[cfg(feature = "diagnostics")]
use std::sync::atomic::{AtomicBool, Ordering};

use rstest_bdd as bdd;
#[cfg(feature = "diagnostics")]
use rstest_bdd::{StepContext, StepExecution, StepFuture, StepKeyword, step};
#[cfg(feature = "diagnostics")]
use serial_test::serial;

#[cfg(feature = "diagnostics")]
#[path = "common/async_wrapper.rs"]
mod async_wrapper;
#[cfg(feature = "diagnostics")]
use async_wrapper::{StepInvocationParams, wrap_sync_step_as_async};

#[cfg(feature = "diagnostics")]
step!(
    StepKeyword::Given,
    "fixture bypassed step",
    bypassed_step,
    bypassed_step_async,
    &[]
);

#[cfg(feature = "diagnostics")]
step!(
    StepKeyword::Then,
    "fixture forced bypass",
    forced_bypass,
    forced_bypass_async,
    &[]
);

#[cfg(feature = "diagnostics")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "Step handlers must return Result<StepExecution, StepError>."
)]
fn bypassed_step(
    _ctx: &mut StepContext<'_>,
    _text: &str,
    _docstring: Option<rstest_bdd::DocStringRef<'_>>,
    _table: Option<&[&[&str]]>,
) -> Result<StepExecution, bdd::StepError> {
    Ok(StepExecution::Continue { value: None })
}

#[cfg(feature = "diagnostics")]
macro_rules! generate_async_wrapper {
    ($async_fn:ident, $sync_fn:ident) => {
        fn $async_fn<'ctx>(
            ctx: &'ctx mut StepContext<'_>,
            text: &'ctx str,
            docstring: Option<rstest_bdd::DocStringRef<'ctx>>,
            table: Option<&'ctx [&'ctx [&'ctx str]]>,
        ) -> StepFuture<'ctx> {
            let params = StepInvocationParams {
                ctx,
                text,
                docstring,
                table,
            };
            wrap_sync_step_as_async($sync_fn, params)
        }
    };
}

#[cfg(feature = "diagnostics")]
generate_async_wrapper!(bypassed_step_async, bypassed_step);

#[cfg(feature = "diagnostics")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "Step handlers must return Result<StepExecution, StepError>."
)]
fn forced_bypass(
    _ctx: &mut StepContext<'_>,
    _text: &str,
    _docstring: Option<rstest_bdd::DocStringRef<'_>>,
    _table: Option<&[&[&str]]>,
) -> Result<StepExecution, bdd::StepError> {
    Ok(StepExecution::Continue { value: None })
}

#[cfg(feature = "diagnostics")]
generate_async_wrapper!(forced_bypass_async, forced_bypass);

#[cfg(feature = "diagnostics")]
static SHOULD_SEED: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "diagnostics")]
struct SkippedScenarioFixture<'a> {
    scenario_name: &'a str,
    line: u32,
    tags: Vec<String>,
    message: &'a str,
    allow_skipped: bool,
    forced_failure: bool,
}

#[cfg(feature = "diagnostics")]
fn record_skipped_with_bypass(
    scenario: SkippedScenarioFixture<'_>,
    bypassed_step: (StepKeyword, &str),
) {
    const FEATURE_PATH: &str = "tests/features/diagnostics.fixture";

    let SkippedScenarioFixture {
        scenario_name,
        line,
        tags,
        message,
        allow_skipped,
        forced_failure,
    } = scenario;

    let metadata =
        bdd::reporting::ScenarioMetadata::new(FEATURE_PATH, scenario_name, line, tags.clone());
    bdd::reporting::record(bdd::reporting::ScenarioRecord::from_metadata(
        metadata,
        bdd::reporting::ScenarioStatus::Skipped(bdd::reporting::SkippedScenario::new(
            Some(message.into()),
            allow_skipped,
            forced_failure,
        )),
    ));

    bdd::record_bypassed_steps(
        bdd::BypassedScenario::new(FEATURE_PATH, scenario_name, line)
            .with_tags(&tags)
            .with_reason(Some(message)),
        [bypassed_step],
    );
}

#[cfg(feature = "diagnostics")]
fn seed_reporting_fixture() {
    if !should_seed_dump_steps() {
        return;
    }

    record_skipped_with_bypass(
        SkippedScenarioFixture {
            scenario_name: "fixture skipped scenario",
            line: 7,
            tags: vec!["@allow_skipped".into()],
            message: "fixture skip message",
            allow_skipped: true,
            forced_failure: false,
        },
        (StepKeyword::Given, "fixture bypassed step"),
    );

    record_skipped_with_bypass(
        SkippedScenarioFixture {
            scenario_name: "fixture forced failure skip",
            line: 12,
            tags: vec!["@critical".into()],
            message: "fixture forced skip",
            allow_skipped: false,
            forced_failure: true,
        },
        (StepKeyword::Then, "fixture forced bypass"),
    );

    let passing_metadata = bdd::reporting::ScenarioMetadata::new(
        "tests/features/diagnostics.fixture",
        "fixture passing scenario",
        18,
        Vec::new(),
    );
    bdd::reporting::record(bdd::reporting::ScenarioRecord::from_metadata(
        passing_metadata,
        bdd::reporting::ScenarioStatus::Passed,
    ));
}

#[cfg(feature = "diagnostics")]
inventory::submit! {
    bdd::reporting::DumpSeed::new(seed_reporting_fixture)
}

#[cfg(feature = "diagnostics")]
struct DumpStepsGuard;

#[cfg(feature = "diagnostics")]
impl DumpStepsGuard {
    fn set() -> Self {
        SHOULD_SEED.store(true, Ordering::SeqCst);
        Self
    }
}

#[cfg(feature = "diagnostics")]
impl Drop for DumpStepsGuard {
    fn drop(&mut self) { SHOULD_SEED.store(false, Ordering::SeqCst); }
}

#[cfg(feature = "diagnostics")]
fn should_seed_dump_steps() -> bool {
    if SHOULD_SEED.load(Ordering::SeqCst) {
        return true;
    }

    std::env::var_os("RSTEST_BDD_DUMP_STEPS").is_some()
}

#[test]
#[cfg_attr(feature = "diagnostics", serial)]
fn diagnostics_fixture_runs() {
    #[cfg(feature = "diagnostics")]
    {
        let _ = bdd::reporting::drain();
        let _guard = DumpStepsGuard::set();
        bdd::reporting::run_dump_seeds();
        let snapshot = bdd::reporting::snapshot();
        let has_passed = snapshot
            .iter()
            .any(|record| matches!(record.status(), bdd::reporting::ScenarioStatus::Passed));
        let has_forced_skip = snapshot.iter().any(|record| {
            matches!(
                record.status(),
                bdd::reporting::ScenarioStatus::Skipped(details) if details.forced_failure()
            )
        });
        let has_non_forced_skip = snapshot.iter().any(|record| {
            matches!(
                record.status(),
                bdd::reporting::ScenarioStatus::Skipped(details) if !details.forced_failure()
            )
        });

        assert!(
            has_passed,
            "expected at least one Passed scenario in diagnostics snapshot",
        );
        assert!(
            has_forced_skip,
            "expected at least one forced-failure Skipped scenario in diagnostics snapshot",
        );
        assert!(
            has_non_forced_skip,
            "expected at least one non-forced Skipped scenario in diagnostics snapshot",
        );
        let _ = bdd::reporting::drain();
    }

    #[cfg(not(feature = "diagnostics"))]
    {
        // Without the diagnostics feature the snapshot remains accessible and
        // ensures compilation still succeeds.
        let _ = bdd::reporting::snapshot();
    }
}

#[test]
#[cfg(feature = "diagnostics")]
#[serial]
fn diagnostics_fixture_records_bypassed_metadata() {
    let _ = bdd::reporting::drain();
    let _guard = DumpStepsGuard::set();
    bdd::reporting::run_dump_seeds();
    let json = match bdd::dump_registry() {
        Ok(json) => json,
        Err(e) => panic!("dump registry: {e}"),
    };
    let parsed: serde_json::Value = match serde_json::from_str(&json) {
        Ok(parsed) => parsed,
        Err(e) => panic!("valid json: {e}"),
    };
    let Some(bypassed) = parsed.get("bypassed_steps").and_then(|v| v.as_array()) else {
        panic!("bypassed array");
    };
    let Some(entry) = bypassed.iter().find(|value| {
        value["pattern"] == "fixture bypassed step"
            && value["scenario_name"] == "fixture skipped scenario"
            && value["scenario_line"].as_u64() == Some(7)
    }) else {
        panic!("bypassed entry");
    };
    assert_eq!(entry["feature_path"], "tests/features/diagnostics.fixture");
    assert_eq!(entry["scenario_name"], "fixture skipped scenario");
    assert_eq!(entry["scenario_line"].as_u64(), Some(7));
    assert_eq!(
        entry["tags"]
            .as_array()
            .and_then(|tags| tags.first())
            .and_then(|v| v.as_str()),
        Some("@allow_skipped")
    );
    assert_eq!(entry["reason"], "fixture skip message");
    let _ = bdd::reporting::drain();
}
