//! Selector rules specific to the Windows environment.
//!
//! Windows environment variable names are case-insensitive and the child's
//! `USERPROFILE` fallback belongs to the OS profile rather than this process's
//! variable. These cases run on the Windows lane; the Unix lane has the
//! complementary exact-key and passwd-fallback rules.

use super::*;

#[test]
fn a_mixed_case_rustc_is_found_like_cargo() -> io::Result<()> {
    // Cargo's environment snapshot looks up `RUSTC` case-insensitively on
    // Windows. An exact-only lookup would miss a child that sets `Rustc` and
    // identify the configuration's compiler instead.
    let (_directory, root) = checkout()?;
    let environment = environment(&[("Rustc", OsStr::new("from-rustc"))])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("from-rustc"),
        "a mixed-case RUSTC must select the compiler"
    );
    Ok(())
}

#[test]
fn a_mixed_case_cargo_home_is_found_like_cargo() -> io::Result<()> {
    let (_directory, root) = checkout()?;
    let home = tempfile::tempdir()?;
    fs::write(
        home.path().join("config.toml"),
        "[build]\nrustc = \"home-compiler\"\n",
    )?;
    let environment = environment(&[("Cargo_Home", home.path().as_os_str())])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("home-compiler"),
        "a mixed-case CARGO_HOME must be read"
    );
    Ok(())
}

#[test]
fn a_mixed_case_cargo_build_rustc_is_ignored_like_cargo() -> io::Result<()> {
    // `CARGO_BUILD_RUSTC` is a typed configuration value, and Cargo's
    // configuration lookup is case-sensitive even on Windows. A mixed-case
    // spelling must not override the configuration file.
    let (_directory, root) = checkout()?;
    write_config(
        &root,
        "config.toml",
        "[build]\nrustc = \"config-compiler\"\n",
    )?;
    let environment = environment(&[("Cargo_Build_Rustc", OsStr::new("env-compiler"))])?;

    assert_eq!(
        compiler_program(&environment, &root)?,
        PathBuf::from("config-compiler"),
        "a mixed-case CARGO_BUILD_RUSTC must be ignored, leaving the file value"
    );
    Ok(())
}

#[test]
fn an_environment_without_user_profile_is_refused() -> io::Result<()> {
    // Cargo would use the child's OS profile, which this process cannot read
    // independently of its own variable. Using the parent's value could name a
    // different configuration tree, so the resolution refuses.
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&super::unique_temp_path("target")?),
        ProfileDestination::Caller,
    )?;

    let error = compiler_program(&environment, &root)
        .expect_err("an environment with no reproducible home must refuse");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal must report the missing home variables: {error}"
    );
    Ok(())
}
