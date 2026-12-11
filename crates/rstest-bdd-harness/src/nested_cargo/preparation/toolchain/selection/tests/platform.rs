//! Selector values and environments whose platform rules need Unix.
//!
//! Constructing a non-UTF-8 `OsString` needs the Unix byte API, and the
//! missing-home refusal applies to the Unix account lookup. The rules these
//! cases pin are not Unix-specific; the Windows variant has a different,
//! correct fallback and is exercised by the platform-independent cases.

use std::os::unix::ffi::OsStringExt as _;

use super::*;

#[test]
fn an_environment_without_a_home_is_refused() -> io::Result<()> {
    // Cargo would fall back to the child's passwd entry, which this process
    // cannot read. When this process has a home variable, using it could name a
    // different configuration tree, so the resolution refuses instead. A host
    // that also has no home variable can resolve the same account entry and is
    // covered by `an_absent_cargo_home_falls_back_to_the_platform_home`.
    if std::env::var_os("HOME").is_none() {
        return Ok(());
    }
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&std::env::temp_dir().join("selection-target")),
        ProfileDestination::Caller,
    )?;

    let error = compiler_program(&environment, &root)
        .expect_err("an environment with no reproducible home must refuse");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal must report the missing home variables: {error}"
    );
    assert!(
        error.to_string().contains("CARGO_HOME") && error.to_string().contains("HOME"),
        "the refusal must name the variables to supply, got: {error}"
    );
    Ok(())
}

#[test]
fn a_non_utf8_rustc_is_ignored_like_cargo() -> io::Result<()> {
    // Cargo's environment snapshot keeps only UTF-8 entries, and its tool
    // lookup calls `to_str`, so a non-UTF-8 `RUSTC` falls through to the
    // configuration. Accepting the value here would identify a compiler the
    // build never runs.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"from-config\"\n")?;
    let invalid = OsString::from_vec(b"compiler-\xff".to_vec());
    let environment = environment(&[("RUSTC", invalid.as_os_str())])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-config"),
        "a non-UTF-8 RUSTC must fall through to the configuration"
    );
    Ok(())
}

#[test]
fn a_non_utf8_cargo_build_rustc_is_ignored_like_cargo() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = \"from-config\"\n")?;
    let invalid = OsString::from_vec(b"compiler-\xff".to_vec());
    let environment = environment(&[("CARGO_BUILD_RUSTC", invalid.as_os_str())])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-config"),
        "a non-UTF-8 CARGO_BUILD_RUSTC must fall through to the configuration"
    );
    Ok(())
}
