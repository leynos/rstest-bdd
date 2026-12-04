//! The shared nested-Cargo policy keeps the caller's offline setting as given.
//!
//! `env_from_vars` is the production boundary: `cargo-bdd` and the test helpers
//! both reach Cargo through it, and its contract is to remove only the variables
//! that describe the *outer* build. An offline default here would silently take
//! `cargo bdd` offline for its own users, which is the inverse of the guarantee
//! this repository's test suite wants, and exactly the mistake a later refactor
//! might make while "simplifying" the policy.

use std::{ffi::OsStr, path::Path};

use rstest_bdd_harness::nested_cargo::{ProfileDestination, env_from_vars};

use crate::fixtures::vars;

/// The shared policy neither adds nor strips `CARGO_NET_OFFLINE`.
///
/// `build_child_env` is the production boundary: `cargo-bdd` and the test
/// helpers both reach Cargo through it, and its contract is to remove only the
/// variables that describe the *outer* build. An offline default here would
/// silently take `cargo bdd` offline for its own users, so this case is the
/// inverse of the one the test-suite policies assert: absent stays absent, and
/// a caller's value survives unchanged.
#[test]
fn keeps_the_callers_offline_setting_exactly_as_given() {
    let absent = env_from_vars(
        vars(&[("PATH", "/usr/bin")]),
        Some(Path::new("/shared-target")),
        ProfileDestination::Caller,
    )
    .expect("the environment builds");
    assert_eq!(
        absent.get("CARGO_NET_OFFLINE"),
        None,
        concat!(
            "the shared policy must not add an offline default: production `cargo bdd` ",
            "still fetches for its own users",
        )
    );

    let inherited = env_from_vars(
        vars(&[("CARGO_NET_OFFLINE", "false")]),
        Some(Path::new("/shared-target")),
        ProfileDestination::Caller,
    )
    .expect("the environment builds");
    assert_eq!(
        inherited.get("CARGO_NET_OFFLINE"),
        Some(OsStr::new("false")),
        "a caller's offline setting must survive the policy unchanged"
    );
}
