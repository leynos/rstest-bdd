//! Subprocess coverage for configuration reaching the `skipped` and `steps`
//! handlers without CLI flags.
//!
//! Each case drives a real child process, so a resolver that ignored file or
//! environment values would fail here even though the merge unit tests still
//! passed. The precedence rows prove the tier order through the application
//! path rather than through the merge function alone.

use std::io;

use rstest::rstest;

use super::{
    Invocation,
    IsolatedWorkspace,
    assert_invalid_configuration_error,
    assert_successful_json_listing,
    isolated_workspace,
};

/// One configuration source combination driven through a child process.
struct ConfigurationCase {
    /// Local `.cargo_bdd.toml` written before the run, if any.
    local_config: Option<&'static str>,
    /// Arguments passed to the binary.
    arguments: &'static [&'static str],
    /// Environment variables set in addition to the isolated defaults.
    variables: &'static [(&'static str, &'static str)],
}

/// A local file enables JSON output for `skipped`.
const SKIPPED_FILE: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.skipped]\njson = true\n"),
    arguments: &["skipped"],
    variables: &[],
};

/// The environment alone enables JSON output for `skipped`.
const SKIPPED_ENVIRONMENT: ConfigurationCase = ConfigurationCase {
    local_config: None,
    arguments: &["skipped"],
    variables: &[("CARGO_BDD_CMDS_SKIPPED_JSON", "true")],
};

/// A local file enables both `steps` settings without CLI flags.
const STEPS_FILE: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.steps]\nskipped = true\njson = true\n"),
    arguments: &["steps"],
    variables: &[],
};

/// The environment alone supplies both `steps` booleans.
const STEPS_ENVIRONMENT: ConfigurationCase = ConfigurationCase {
    local_config: None,
    arguments: &["steps"],
    variables: &[
        ("CARGO_BDD_CMDS_STEPS_SKIPPED", "true"),
        ("CARGO_BDD_CMDS_STEPS_JSON", "true"),
    ],
};

/// The environment tier overrides a file that disables JSON output.
const ENVIRONMENT_OVER_FILE: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.skipped]\njson = false\n"),
    arguments: &["skipped"],
    variables: &[("CARGO_BDD_CMDS_SKIPPED_JSON", "true")],
};

/// An explicit flag overrides an environment value that disables JSON output.
const FLAG_OVER_ENVIRONMENT: ConfigurationCase = ConfigurationCase {
    local_config: None,
    arguments: &["skipped", "--json"],
    variables: &[("CARGO_BDD_CMDS_SKIPPED_JSON", "false")],
};

/// The environment enables `steps.skipped` over a file that disables it.
const ENVIRONMENT_OVER_FILE_STEPS_SKIPPED: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.steps]\nskipped = false\njson = true\n"),
    arguments: &["steps"],
    variables: &[("CARGO_BDD_CMDS_STEPS_SKIPPED", "true")],
};

/// The environment enables `steps.json` over a file that disables it.
const ENVIRONMENT_OVER_FILE_STEPS_JSON: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.steps]\nskipped = true\njson = false\n"),
    arguments: &["steps"],
    variables: &[("CARGO_BDD_CMDS_STEPS_JSON", "true")],
};

/// An explicit `--json` overrides an environment value that disables it.
const FLAG_OVER_ENVIRONMENT_STEPS_JSON: ConfigurationCase = ConfigurationCase {
    local_config: None,
    arguments: &["steps", "--json"],
    variables: &[
        ("CARGO_BDD_CMDS_STEPS_SKIPPED", "true"),
        ("CARGO_BDD_CMDS_STEPS_JSON", "false"),
    ],
};

/// A local file enables `steps.json` without enabling `steps.skipped`.
const STEPS_JSON_WITHOUT_SKIPPED_FILE: ConfigurationCase = ConfigurationCase {
    local_config: Some("[cmds.steps]\njson = true\n"),
    arguments: &["steps"],
    variables: &[],
};

/// The environment enables `steps.json` without enabling `steps.skipped`.
const STEPS_JSON_WITHOUT_SKIPPED_ENVIRONMENT: ConfigurationCase = ConfigurationCase {
    local_config: None,
    arguments: &["steps"],
    variables: &[("CARGO_BDD_CMDS_STEPS_JSON", "true")],
};

/// Every source tier reaches the handlers without an explicit flag.
///
/// The case names identify the tier each row exercises: `*_file` sets the
/// setting only in a local configuration file, `*_environment` only in the
/// environment, and the remaining rows assert the documented precedence of
/// environment over file and explicit flag over environment for each
/// configurable field. A row whose lower tier won would produce human-readable
/// output instead of the empty JSON array, so none of them can pass by
/// accident.
#[rstest]
#[case::skipped_file(SKIPPED_FILE)]
#[case::skipped_environment(SKIPPED_ENVIRONMENT)]
#[case::steps_file(STEPS_FILE)]
#[case::steps_environment(STEPS_ENVIRONMENT)]
#[case::environment_over_file(ENVIRONMENT_OVER_FILE)]
#[case::flag_over_environment(FLAG_OVER_ENVIRONMENT)]
#[case::steps_skipped_environment_over_file(ENVIRONMENT_OVER_FILE_STEPS_SKIPPED)]
#[case::steps_json_environment_over_file(ENVIRONMENT_OVER_FILE_STEPS_JSON)]
#[case::steps_json_flag_over_environment(FLAG_OVER_ENVIRONMENT_STEPS_JSON)]
fn configuration_reaches_the_handlers_from_every_source(
    isolated_workspace: io::Result<IsolatedWorkspace>,
    #[case] case: ConfigurationCase,
) -> io::Result<()> {
    let workspace = isolated_workspace?;
    workspace.write_empty_package()?;
    if let Some(contents) = case.local_config {
        workspace.write_local_config(contents)?;
    }

    let output = workspace.direct_with_environment(Invocation {
        arguments: case.arguments,
        variables: case.variables,
    })?;

    assert_successful_json_listing!(&output);
    Ok(())
}

/// A parent key and a nested key beneath it fail through the binary.
///
/// This pins the new v0.12 conflict at the public boundary: exit status,
/// empty stdout, and the diagnostic on stderr.
#[rstest]
fn conflicting_parent_and_nested_environment_keys_exit_one(
    isolated_workspace: io::Result<IsolatedWorkspace>,
) -> io::Result<()> {
    let workspace = isolated_workspace?;
    workspace.write_empty_package()?;

    let output = workspace.direct_with_environment(Invocation {
        arguments: &["steps"],
        variables: &[
            ("CARGO_BDD_CMDS_STEPS_SKIPPED", "true"),
            ("CARGO_BDD_CMDS_STEPS_SKIPPED__NESTED", "true"),
        ],
    })?;

    assert_eq!(
        output.status.code(),
        Some(1),
        "a conflicting environment key should exit one"
    );
    assert_eq!(
        output.stdout,
        [] as [u8; 0],
        "a conflicting environment key should print no stdout"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("failed to load configuration for `steps`"),
        "the failure should name the configuration load: {stderr}"
    );
    assert!(
        stderr.contains("conflicts"),
        "the failure should report the conflict: {stderr}"
    );
    assert!(
        stderr.contains("skipped"),
        "the failure should name the conflicting key: {stderr}"
    );
    Ok(())
}

/// A relative HOME still reaches configuration through the binary.
///
/// Without the discovery adapter, `OrthoConfig` v0.12 would treat the relative
/// home as unusable, find no `skipped = true`, and reject `--json`.
#[rstest]
fn relative_home_loads_configuration_through_the_binary(
    isolated_workspace: io::Result<IsolatedWorkspace>,
) -> io::Result<()> {
    let workspace = isolated_workspace?;
    workspace.write_empty_package()?;
    workspace.write_working_file(
        "relative-home/.cargo_bdd.toml",
        "[cmds.steps]\nskipped = true\n",
    )?;

    let output = workspace.direct_with_environment(Invocation {
        arguments: &["steps", "--json"],
        variables: &[("HOME", "relative-home"), ("USERPROFILE", "relative-home")],
    })?;

    assert_successful_json_listing!(&output);
    Ok(())
}

/// Windows selects `USERPROFILE` when `HOME` is unset.
#[cfg(windows)]
#[rstest]
fn userprofile_supplies_home_when_home_is_unset(
    isolated_workspace: io::Result<IsolatedWorkspace>,
) -> io::Result<()> {
    let workspace = isolated_workspace?;
    workspace.write_empty_package()?;
    workspace.write_home_config("[cmds.steps]\nskipped = true\n")?;

    let mut command = workspace.command(env!("CARGO_BIN_EXE_cargo-bdd"))?;
    command.env_remove("HOME");
    command.args(["steps", "--json"]);
    let output = command.output()?;

    assert_successful_json_listing!(&output);
    Ok(())
}

/// A configured JSON mode with no merged `skipped` fails with its own message.
///
/// Neither row can pass by accident: a resolver that ignored configuration
/// would print the human-readable listing and exit zero, and the CLI-only
/// guard would exit with Clap's status 2 and different text. Only the merged
/// cross-field rule produces the status and message asserted here.
#[rstest]
#[case::file(STEPS_JSON_WITHOUT_SKIPPED_FILE)]
#[case::environment(STEPS_JSON_WITHOUT_SKIPPED_ENVIRONMENT)]
fn configuration_rejects_json_without_skipped_from_every_source(
    isolated_workspace: io::Result<IsolatedWorkspace>,
    #[case] case: ConfigurationCase,
) -> io::Result<()> {
    let workspace = isolated_workspace?;
    workspace.write_empty_package()?;
    if let Some(contents) = case.local_config {
        workspace.write_local_config(contents)?;
    }

    let output = workspace.direct_with_environment(Invocation {
        arguments: case.arguments,
        variables: case.variables,
    })?;

    assert_invalid_configuration_error!(&output);
    Ok(())
}
