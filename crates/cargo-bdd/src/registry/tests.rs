//! Unit tests for registry collection and parsing.

use cargo_metadata::Message as MetadataMessage;
use rstest::rstest;

use super::*;

#[test]
fn detects_unrecognized_flag_from_libtest_getopts() {
    let stderr = "error: Unrecognized option: 'dump-steps'\n";
    assert!(is_unrecognized_dump_steps(stderr));
}

#[test]
fn detects_unrecognized_flag_from_clap() {
    let stderr = "error: Found argument '--dump-steps' which wasn't expected\n";
    assert!(is_unrecognized_dump_steps(stderr));
}

#[test]
fn skips_unexpected_dump_steps_argument_diagnostic() {
    let stderr = "error: unexpected argument '--dump-steps' found\n";
    let result = handle_binary_execution_stderr(Path::new("test-binary"), stderr)
        .expect("unsupported dump flag should not bail");
    assert!(result.is_none());
}

#[test]
fn returns_unrelated_binary_execution_errors() {
    let stderr = "test failed: an assertion panicked\n";
    let error = handle_binary_execution_stderr(Path::new("test-binary"), stderr)
        .expect_err("unexpected binary failure must be reported");
    let message = error.to_string();

    assert!(message.contains("test-binary"));
    assert!(message.contains(stderr.trim()));
}

#[test]
fn ignores_unrelated_failures_containing_dump_steps() {
    let stderr = concat!(
        "test failed: invalid option for upstream tool\n",
        "hint: rerun with --dump-steps for diagnostics\n"
    );
    assert!(!is_unrecognized_dump_steps(stderr));
}

#[test]
fn parses_registry_dump_with_bypassed_steps() {
    let json = r#"
    {
      "steps": [{"library":"accounts","keyword":"Given","pattern":"x","file":"f","line":1,"used":false}],
      "scenarios": [{
        "feature_path":"feature",
        "scenario_name":"scenario",
        "status":"skipped",
        "message":"reason",
        "allow_skipped":true,
        "forced_failure":false,
        "line":42,
        "tags":["@t"],
        "libraries":["accounts"]
      }],
      "bypassed_steps": [{
        "library":"accounts",
        "keyword":"Given",
        "pattern":"x",
        "file":"f",
        "line":1,
        "feature_path":"feature",
        "scenario_name":"scenario",
        "scenario_line":42,
        "tags":["@t"],
        "libraries":["accounts"],
        "reason":"reason"
      }]
    }
    "#;
    let parsed = parse_registry_dump(json.as_bytes()).expect("valid dump");
    let Some(scenario) = parsed.scenarios.first() else {
        panic!("scenario entry");
    };
    assert_eq!(scenario.line, Some(42));
    assert_eq!(scenario.tags, vec!["@t".to_owned()]);
    assert_eq!(scenario.libraries, vec!["accounts".to_owned()]);
    let Some(step) = parsed.steps.first() else {
        panic!("step entry");
    };
    assert_eq!(step.library, "accounts");
    let Some(bypassed) = parsed.bypassed_steps.first() else {
        panic!("bypassed entry");
    };
    assert_eq!(bypassed.scenario_line, 42);
    assert_eq!(bypassed.tags, vec!["@t".to_owned()]);
    assert_eq!(bypassed.libraries, vec!["accounts".to_owned()]);
    assert_eq!(bypassed.reason.as_deref(), Some("reason"));
    assert_eq!(bypassed.library, "accounts");
}

#[test]
fn old_registry_dumps_default_to_the_global_library() {
    let json = r#"
    {
      "steps":[{"keyword":"Given","pattern":"x","file":"f","line":1,"used":false}],
      "scenarios":[{
        "feature_path":"feature", "scenario_name":"scenario", "status":"passed",
        "message":null, "allow_skipped":false, "forced_failure":false
      }],
      "bypassed_steps":[{
        "keyword":"Given", "pattern":"x", "file":"f", "line":1,
        "feature_path":"feature", "scenario_name":"scenario", "reason":null
      }]
    }
    "#;
    let parsed = parse_registry_dump(json.as_bytes()).expect("legacy dump should parse");
    let Some(step) = parsed.steps.first() else {
        panic!("step entry");
    };
    assert_eq!(step.library, "rstest_bdd::global");
    let Some(scenario) = parsed.scenarios.first() else {
        panic!("scenario entry");
    };
    assert_eq!(scenario.libraries, ["rstest_bdd::global"]);
    assert_eq!(
        scenario.line, None,
        "a legacy dump without a line must read as an absent line"
    );
    let Some(bypassed) = parsed.bypassed_steps.first() else {
        panic!("bypassed step entry");
    };
    assert_eq!(bypassed.library, "rstest_bdd::global");
    assert_eq!(bypassed.libraries, ["rstest_bdd::global"]);
}

#[test]
fn new_registry_dumps_read_failed_status_and_absent_lines() {
    let json = r#"
    {
      "steps": [],
      "scenarios": [
        {
          "feature_path":"spec/cases.toml", "scenario_name":"fails", "status":"failed",
          "message":null, "allow_skipped":false, "forced_failure":false, "line":null,
          "tags":[], "libraries":["rstest_bdd::global"], "failure_kind":"assertion",
          "terminal_path":"spec/cases.toml", "terminal_line":9, "terminal_column":3
        },
        {
          "feature_path":"spec/cases.toml", "scenario_name":"explicit null line",
          "status":"passed", "message":null, "allow_skipped":false,
          "forced_failure":false, "line":null, "tags":[], "libraries":["rstest_bdd::global"]
        }
      ],
      "bypassed_steps": []
    }
    "#;
    let parsed = parse_registry_dump(json.as_bytes()).expect("new dump should parse");
    let Some(failed) = parsed.scenarios.first() else {
        panic!("failed scenario entry");
    };
    assert_eq!(
        failed.status,
        ScenarioOutcome::Failed,
        "a failed status must be recognized by the reader"
    );
    assert_eq!(failed.line, None);
    let Some(ok_entry) = parsed.scenarios.get(1) else {
        panic!("passed scenario entry");
    };
    assert_eq!(ok_entry.status, ScenarioOutcome::Passed);
    assert_eq!(ok_entry.line, None);
}

#[test]
fn unknown_scenario_status_is_rejected() {
    let json = r#"{
      "scenarios": [{
        "feature_path":"f", "scenario_name":"s", "status":"exploded",
        "message":null, "allow_skipped":false, "forced_failure":false
      }]
    }"#;
    let error = parse_registry_dump(json.as_bytes())
        .expect_err("an unknown status must not be read as a skip");
    let rendered = format!("{error:#}");
    assert!(
        rendered.contains("exploded") || rendered.contains("unknown variant"),
        "the error should name the unknown status, got: {rendered}"
    );
}

fn parse_message(json: &str) -> serde_json::Result<MetadataMessage> { serde_json::from_str(json) }

/// Assert that `extract_test_executable` maps a cargo JSON message to the
/// expected executable path.
///
/// A macro rather than a helper function so that panic line numbers point at
/// the calling test.
macro_rules! assert_extracts_executable {
    ($json:expr, $expected:expr) => {{
        let msg = match parse_message($json) {
            Ok(msg) => msg,
            Err(err) => panic!("message should parse: {err}"),
        };
        assert_eq!(extract_test_executable(&msg), $expected);
    }};
}

#[rstest]
#[case::filters_non_tests(
    r#"{
            "reason": "compiler-artifact",
            "package_id": "pkg 0.1.0 (path+file:///tmp/pkg)",
            "target": {
                "kind": ["bin"],
                "crate_types": ["bin"],
                "name": "pkg",
                "src_path": "/tmp/src/main.rs",
                "edition": "2021",
                "doc": false,
                "doctest": false,
                "test": false
            },
            "profile": {
                "opt_level": "0",
                "debuginfo": 0,
                "debug_assertions": false,
                "overflow_checks": false,
                "test": false
            },
            "features": [],
            "filenames": ["/tmp/bin"],
            "executable": "/tmp/bin",
            "fresh": true
        }"#,
    None
)]
#[case::accepts_tests(
    r#"{
            "reason": "compiler-artifact",
            "package_id": "pkg 0.1.0 (path+file:///tmp/pkg)",
            "target": {
                "kind": ["test"],
                "crate_types": ["test"],
                "name": "pkg",
                "src_path": "/tmp/src/main.rs",
                "edition": "2021",
                "doc": false,
                "doctest": false,
                "test": true
            },
            "profile": {
                "opt_level": "0",
                "debuginfo": 0,
                "debug_assertions": false,
                "overflow_checks": false,
                "test": true
            },
            "features": [],
            "filenames": ["/tmp/test-bin"],
            "executable": "/tmp/test-bin",
            "fresh": true
        }"#,
    Some(PathBuf::from("/tmp/test-bin"))
)]
fn extract_test_executable_behaviour(#[case] json: &str, #[case] expected: Option<PathBuf>) {
    assert_extracts_executable!(json, expected);
}
