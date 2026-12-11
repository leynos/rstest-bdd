//! Regression coverage for the `trybuild=` filter refusal and the
//! target-root query.

use std::ffi::OsStr;

use super::trybuild_filter;

#[test]
fn preparation_refuses_a_trybuild_filter() {
    // `trybuild` retains only the queued fixtures whose path contains the
    // filter substring, so a filtered preparation would queue both probes
    // and run a subset of them — then write the complete stamp anyway. That
    // stamp would admit the timed case into a tree missing the mode it did
    // not warm, which is the cold-build failure issue 910 records.
    let error = trybuild_filter([
        "nested_fixture_preparation".to_owned(),
        "trybuild=scenario_attributes".to_owned(),
    ])
    .expect_err("a filtered preparation must be refused");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    let message = error.to_string();
    assert!(
        message.contains("trybuild=scenario_attributes"),
        "the refusal must name the offending filter: {message}"
    );
}

#[test]
fn preparation_accepts_an_unfiltered_run() {
    // The common case: the runner's own arguments, and possibly a test-name
    // filter that `trybuild` ignores. Neither may be read as a fixture
    // filter, and a bare `trybuild=` prefix with no suffix is not one.
    for arguments in [
        vec!["nested_fixture_preparation".to_owned()],
        vec![
            "nested_fixture_preparation".to_owned(),
            "trybuild=".to_owned(),
        ],
        vec![
            "nested_fixture_preparation".to_owned(),
            "--exact".to_owned(),
        ],
    ] {
        assert!(
            trybuild_filter(arguments.clone()).is_ok(),
            "an unfiltered run must prepare: {arguments:?}"
        );
    }
}

#[test]
fn the_target_root_query_is_offline_and_skips_dependencies() {
    // The query reads only `target_directory`. Resolving the dependency graph
    // would be pure cost, and an online resolution would make a preparation
    // stamp depend on the network — the state this suite is meant to avoid.
    let command = super::metadata_command(std::path::Path::new("Cargo.toml"));
    let cargo = command.cargo_command();
    let args = cargo
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    let offline = cargo
        .get_envs()
        .find(|(key, _)| *key == OsStr::new("CARGO_NET_OFFLINE"))
        .and_then(|(_, value)| value);

    assert!(
        args.iter().any(|arg| arg == "--no-deps"),
        "the target-root query must not resolve dependencies; got {args:?}"
    );
    assert_eq!(
        offline,
        Some(OsStr::new("true")),
        "the target-root query must run offline"
    );
}
