//! The merged `build.rustc` and the home fallback.
//!
//! Both rules were settled against Cargo 1.88 and both are driven through the
//! interfaces the resolver actually uses. `build.rustc` is type-checked on the
//! value that wins the merge, and the omitted-home fallback is an injected
//! seam, so these cases never touch the process environment.

#[cfg(not(windows))]
use std::path::PathBuf;

#[cfg(not(windows))]
use super::super::config::{ParentHome, child_cargo_home_with};
use super::*;

#[test]
fn a_farther_non_string_build_rustc_is_not_an_error_when_the_nearer_wins() -> io::Result<()> {
    // Cargo merges the hierarchy before it reads the key, so only the winning
    // `build.rustc` is type-checked. Verified against Cargo 1.88: a nearer
    // string over a farther boolean loads, and the build proceeds to the
    // compiler probe. Checking every file's type would refuse a configuration
    // Cargo accepts.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = false\n")?;
    write_config(
        &root.join("near"),
        "config.toml",
        "[build]\nrustc = \"near-rustc\"\n",
    )?;
    let near = root.join("near");
    fs::create_dir_all(near.join("deeper"))?;
    let environment = environment(&[])?;

    let selected = compiler_program(&environment, &near.join("deeper"))?;
    assert_eq!(
        selected,
        PathBuf::from("near-rustc"),
        "the nearer string must be selected without rejecting the farther boolean"
    );
    Ok(())
}

#[test]
fn a_winning_non_string_build_rustc_is_an_error() -> io::Result<()> {
    // The reverse case must still refuse: this is the value Cargo reads.
    let (_directory, root) = checkout()?;
    write_config(&root, "config.toml", "[build]\nrustc = false\n")?;
    let environment = environment(&[])?;

    let error = compiler_program(&environment, &root)
        .expect_err("the winning build.rustc must be a string");
    assert!(
        error.to_string().contains("build.rustc"),
        "the refusal must name the key, got: {error}"
    );
    Ok(())
}

#[cfg(not(windows))]
#[test]
fn an_omitted_home_refuses_when_this_process_has_one() -> io::Result<()> {
    // The child's omitted home cannot be reproduced from a parent home: on
    // Unix the two may be different accounts. Driving the seam directly keeps
    // the branch reachable without touching the ambient environment.
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&unique_temp_path("target")?),
        ProfileDestination::Caller,
    )?;

    let error = child_cargo_home_with(&environment, &root, || Some(ParentHome::Named))
        .expect_err("a parent home the child does not receive must refuse");
    assert_eq!(
        error.kind(),
        io::ErrorKind::InvalidInput,
        "the refusal must report the missing home variables: {error}"
    );
    Ok(())
}

#[cfg(not(windows))]
#[test]
fn an_omitted_home_resolves_the_account_entry_when_this_process_has_none() -> io::Result<()> {
    // Only the account-entry branch may resolve: it is the home the child's
    // own passwd entry would supply.
    let (_directory, root) = checkout()?;
    let environment = env_from_vars(
        vec![],
        Some(&unique_temp_path("target")?),
        ProfileDestination::Caller,
    )?;

    let resolved = child_cargo_home_with(&environment, &root, || {
        Some(ParentHome::Account(PathBuf::from("/account/home")))
    })?;
    assert_eq!(
        resolved,
        Some(PathBuf::from("/account/home/.cargo")),
        "the account-entry branch must supply the Cargo home"
    );
    Ok(())
}
