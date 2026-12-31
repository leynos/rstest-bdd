//! Behavioural coverage for runtime reads after the global loader is poisoned.
//!
//! Poisoning the shared loader is process-global and irreversible, so the
//! scenario runs in a child copy of this test binary through the harness's
//! `test-support` poison seam. The parent asserts the child's exact report
//! lines, which pins the observable fallback text independently of the
//! implementation constant, and proves that a thread-local override still wins
//! while the global lock is poisoned.

use std::{env, process::Command, time::Duration};

use rstest_bdd::{
    ExecutionError,
    LocalizationError,
    StepContext,
    StepError,
    StepKeyword,
    localization::{
        __rstest_bdd_poison_localization_loader_for_test,
        ScopedLocalization,
        current_languages,
        message,
        message_with_args,
        select_localizations,
    },
    runner::{ScenarioFailure, ScenarioPlanBuilder, ScenarioScope, run_scenario},
};
use rstest_bdd_harness::nested_cargo::{ProcessCapture, run_bounded_capture};
use unic_langid::langid;

/// Wall-clock bound for the isolated child run.
const CHILD_TIMEOUT: Duration = Duration::from_secs(300);

/// Environment marker that selects the isolated child scenario.
const CHILD_MARKER: &str = "RSTEST_BDD_LOCALIZATION_POISON_CHILD";

/// Exact lines the child must print for the parent to accept the scenario.
const EXPECTED_REPORT: [&str; 11] = [
    "current_languages=Err(Poisoned)",
    "select_localizations=Err(Poisoned)",
    "message=localization state is poisoned",
    "message_with_args=localization state is poisoned",
    "step_error=localization state is poisoned",
    "execution_error=localization state is poisoned",
    "scenario_failure=scenario failed at step 0: localization state is poisoned",
    "override_current_languages=fr,en-US",
    "override_select_localizations=fr,en-US",
    "override_message=le motif ne correspond pas",
    "restored_current_languages=Err(Poisoned)",
];

/// Drop the crate segment from a libtest name, which filters on the rest.
fn libtest_name(qualified: &str) -> &str {
    qualified
        .split_once("::")
        .map_or(qualified, |(_crate, rest)| rest)
}

/// Whether `line` carries `expected` as a complete token.
///
/// A line matches when it equals `expected` or ends with it after whitespace.
/// The boundary accepts libtest's optional `test NAME ... ` start prefix
/// without letting a longer token, such as `restored_current_languages=...`,
/// satisfy a shorter expectation.
fn line_reports(line: &str, expected: &str) -> bool {
    if line == expected {
        return true;
    }
    line.strip_suffix(expected)
        .and_then(|prefix| prefix.chars().next_back())
        .is_some_and(char::is_whitespace)
}

/// Start a child of this test binary that runs only `qualified_test`.
fn spawn_child(qualified_test: &str) -> ProcessCapture {
    let Ok(executable) = env::current_exe() else {
        panic!("the test executable path should resolve");
    };
    let mut child = Command::new(executable);
    child
        .args(["--exact", libtest_name(qualified_test), "--nocapture"])
        .env(CHILD_MARKER, "1")
        .env_remove("RUST_BACKTRACE");
    match run_bounded_capture(&mut child, CHILD_TIMEOUT, usize::MAX) {
        Ok(capture) => capture,
        Err(error) => {
            panic!("the isolated localization child should complete within its bound: {error}")
        }
    }
}

/// Render a fallible localization result as a stable report token.
fn outcome<T>(result: &Result<T, LocalizationError>) -> String {
    match result {
        Ok(_) => "Ok".to_owned(),
        Err(LocalizationError::Poisoned) => "Err(Poisoned)".to_owned(),
        Err(LocalizationError::Loader(_)) => "Err(Loader)".to_owned(),
    }
}

/// Render the active language list in a stable, comma-separated form.
fn language_list() -> String {
    let Ok(languages) = current_languages() else {
        panic!("the thread-local override must answer while the global lock is poisoned");
    };
    languages
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Fold a one-step plan with no registered handler into a step failure.
///
/// The step text is deliberately unregistered so the runner reports a
/// localized step-not-found failure, which the poisoned `Display` must replace
/// with the fixed fallback.
fn folded_step_failure() -> ScenarioFailure {
    let mut ctx = StepContext::default();
    let plan = ScenarioPlanBuilder::new("poisoned", "notes/poisoned.md")
        .step_at(
            StepKeyword::Given,
            "a step the poison test never registers",
            1,
        )
        .build();
    let outcome = run_scenario(&plan, ScenarioScope::new(&mut ctx).with_skip_policy(false));
    let Err(failure) = outcome.into_harness_result() else {
        panic!("an unregistered step must fold to a failure");
    };
    failure
}

/// Run every poisoned-state observation and print the child's report.
#[expect(
    clippy::print_stdout,
    reason = "the child's stdout is the report channel the parent test asserts"
)]
fn run_poison_scenario() {
    __rstest_bdd_poison_localization_loader_for_test();
    println!("current_languages={}", outcome(&current_languages()));
    println!(
        "select_localizations={}",
        outcome(&select_localizations(&[langid!("en-US")])),
    );
    println!("message={}", message("placeholder-pattern-mismatch"));
    let configured = message_with_args("placeholder-pattern-mismatch", |_args| {
        panic!("the poisoned fallback must not run the configuration closure");
    });
    println!("message_with_args={configured}");

    let step_error = StepError::MissingFixture {
        name: "n".into(),
        ty: "u32".into(),
        step: "s".into(),
    };
    println!("step_error={step_error}");
    let execution_error = ExecutionError::Skip { message: None };
    println!("execution_error={execution_error}");
    let scenario_failure = folded_step_failure();
    println!("scenario_failure={scenario_failure}");

    let Ok(override_guard) = ScopedLocalization::new(&[langid!("fr")]) else {
        panic!("the French override should load");
    };
    println!("override_current_languages={}", language_list());
    let Ok(selected) = select_localizations(&[langid!("fr")]) else {
        panic!("the override should serve a selection while the global lock is poisoned");
    };
    println!(
        "override_select_localizations={}",
        selected
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(","),
    );
    println!(
        "override_message={}",
        message("placeholder-pattern-mismatch")
    );
    drop(override_guard);
    println!(
        "restored_current_languages={}",
        outcome(&current_languages())
    );
}

/// Prove poisoned reads report the error or render the literal fallback, and
/// that the thread-local override still wins.
#[test]
fn poisoned_global_loader_reports_and_falls_back() {
    let qualified = concat!(
        module_path!(),
        "::poisoned_global_loader_reports_and_falls_back"
    );
    if env::var_os(CHILD_MARKER).is_some() {
        run_poison_scenario();
        return;
    }
    let capture = spawn_child(qualified);
    let Some(stdout_bytes) = capture.stdout().complete_bytes() else {
        panic!(
            "isolated poison stdout was incomplete ({}); {}",
            capture.stdout().terminal_description(),
            child_output(&capture),
        );
    };
    let stdout = String::from_utf8_lossy(stdout_bytes);
    assert!(
        capture.child().succeeded(),
        "the isolated poison scenario must pass; {}",
        child_output(&capture),
    );
    for expected in EXPECTED_REPORT {
        assert!(
            stdout.lines().any(|line| line_reports(line, expected)),
            "the child report must contain {expected:?} as a complete token; got:\n{stdout}",
        );
    }
}

/// Combined stdout and stderr, with completeness labels for diagnostics.
fn child_output(capture: &ProcessCapture) -> String {
    format!(
        "stdout ({}):\n{}\nstderr ({}):\n{}",
        capture.stdout().terminal_description(),
        String::from_utf8_lossy(capture.stdout().bytes()),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

/// The boundary rule accepts an exact line and a libtest-prefixed line, and
/// rejects a longer token that merely ends with the expectation.
#[test]
fn line_reports_requires_a_complete_token() {
    assert!(
        line_reports(
            "current_languages=Err(Poisoned)",
            "current_languages=Err(Poisoned)"
        ),
        "an exact report line must match",
    );
    assert!(
        line_reports(
            "test poisoned_global_loader_reports_and_falls_back ... current_languages=Err(Poisoned)",
            "current_languages=Err(Poisoned)",
        ),
        "a libtest start prefix before whitespace must be accepted",
    );
    assert!(
        !line_reports(
            "restored_current_languages=Err(Poisoned)",
            "current_languages=Err(Poisoned)",
        ),
        "a longer token ending with the expectation must not match",
    );
}
