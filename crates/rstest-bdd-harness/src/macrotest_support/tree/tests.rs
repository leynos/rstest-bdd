//! Regression coverage for `TrybuildTree`.

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use super::TrybuildTree;

#[test]
fn a_sibling_target_is_recorded_beside_the_shared_trybuild_root() {
    // The family's stamp has to vouch for the target its timed cases compile
    // into. A stamp that named only the shared tree would admit a run whose
    // sibling target was evicted, and the timed assertion would rebuild the
    // generated crate's graph inside its own deadline.
    let tree = TrybuildTree::new(
        Path::new("crates/under-test"),
        "under-test",
        "family",
        "variant",
    )
    .vouching_for_sibling_target("generated-check");
    let target_root = PathBuf::from("target").join("tests").join("trybuild");
    let directories = tree
        .artefact_directories(&target_root)
        .expect("artefact directories");
    assert_eq!(
        directories,
        vec![
            target_root,
            PathBuf::from("target")
                .join("tests")
                .join("generated-check"),
        ],
        "the stamp must vouch for the shared trybuild root and the sibling target"
    );
}

#[test]
fn a_tree_without_a_sibling_target_stays_limited_to_the_trybuild_root() {
    // The other harness families build only in the shared tree; naming a
    // sibling for them would make their stamps refuse a directory their
    // preparation never fills.
    let tree = TrybuildTree::new(
        Path::new("crates/under-test"),
        "under-test",
        "family",
        "variant",
    );
    let target_root = PathBuf::from("target").join("tests").join("trybuild");
    let directories = tree
        .artefact_directories(&target_root)
        .expect("artefact directories");
    assert_eq!(
        directories,
        vec![target_root],
        "only the shared trybuild root is vouched for"
    );
}

#[test]
fn trybuild_inputs_include_the_workspace_cargo_configuration() {
    // `trybuild` builds the generated crate beneath the workspace, so Cargo
    // discovers the workspace `.cargo/config.toml` and applies its profile
    // and linker settings. A stamp that ignored it would survive a
    // configuration-only edit, and the timed case would compile the changed
    // graph inside its own deadline.
    let workspace = tempfile::tempdir().expect("workspace dir");
    // The input probe canonicalizes the directory it walks from, so every
    // configuration path it reports is spelled through the resolved form.
    // On Windows that carries a `\\?\` verbatim prefix and may shorten an
    // 8.3 temporary name, so a path built from the raw temporary directory
    // never equals the reported one. The fixture is therefore built from
    // the resolved root, which is the same tree.
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");
    fs::create_dir(root.join(".cargo")).expect("cargo dir");
    let config = root.join(".cargo/config.toml");
    fs::write(&config, "[profile.dev]\nincremental = false\n").expect("config");

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant");
    let inputs = tree.inputs_from(&crate_root, None).expect("inputs");
    assert!(
        inputs.contains(&config),
        "the workspace Cargo configuration must be a preparation input: {inputs:?}"
    );
}

#[test]
fn a_relative_cargo_home_is_read_from_the_generated_crate() {
    // The finding this covers: `trybuild` invokes Cargo inside the
    // generated crate, so a relative `CARGO_HOME` names a directory
    // *there*. Discovery rooted at the workspace would report the
    // workspace's copy instead — a different tree — and because the
    // generated crate lives under `target/`, which `input_hash` skips,
    // that mistake would leave the real Cargo home's configuration out of
    // the fingerprint entirely. An edit to it would then move dependency
    // compilation into a timed assertion.
    let workspace = tempfile::tempdir().expect("workspace dir");
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");

    // Two Cargo homes named by the same relative value: one beneath the
    // workspace, one beneath the generated crate the build runs in.
    let workspace_home = root.join("cargo-home");
    fs::create_dir_all(&workspace_home).expect("workspace cargo home");
    fs::write(
        workspace_home.join("config.toml"),
        "[build]\nrustflags = [\"-Copt-level=0\"]\n",
    )
    .expect("workspace home config");

    let generated = root.join("target/tests/trybuild/under-test");
    let generated_home = generated.join("cargo-home");
    fs::create_dir_all(&generated_home).expect("generated cargo home");
    let generated_config = generated_home.join("config.toml");
    fs::write(
        &generated_config,
        "[build]\nrustflags = [\"-Copt-level=1\"]\n",
    )
    .expect("generated home config");

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant");
    let inputs = tree
        .inputs_from(&generated, Some(OsStr::new("cargo-home")))
        .expect("inputs");
    assert!(
        inputs.contains(&generated_config),
        "a relative CARGO_HOME must be read from the generated crate the build runs in, not from \
         the workspace; the probe reported {inputs:?}"
    );
}

#[test]
fn a_rustflags_edit_in_the_generated_crate_refuses_the_stamp() {
    // The composition the path check above cannot make on its own: a stamp is
    // judged by the fingerprint, so a `CARGO_HOME` read from the right
    // directory still has to change the hash when a file in it changes.
    // Discovery rooted at the workspace would satisfy a path assertion about
    // the generated crate only if it reported it, and would leave the stamp
    // valid across an edit that rebuilds dependency artefacts.
    let workspace = tempfile::tempdir().expect("workspace dir");
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");

    let generated = root.join("target/tests/trybuild/under-test");
    let generated_home = generated.join("cargo-home");
    fs::create_dir_all(&generated_home).expect("generated cargo home");
    let generated_config = generated_home.join("config.toml");
    fs::write(
        &generated_config,
        "[build]\nrustflags = [\"-Copt-level=1\"]\n",
    )
    .expect("generated home config");

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant");
    let cargo_home = Some(OsStr::new("cargo-home"));
    let before = tree
        .fingerprint_from(&generated, cargo_home)
        .expect("fingerprint before");
    fs::write(
        &generated_config,
        "[build]\nrustflags = [\"-Copt-level=2\"]\n",
    )
    .expect("edited generated home config");
    let after = tree
        .fingerprint_from(&generated, cargo_home)
        .expect("fingerprint after");

    assert_ne!(
        before, after,
        "an edit to the Cargo home the nested build reads must invalidate the stamp"
    );
}

#[test]
fn configuration_between_the_generated_crate_and_the_workspace_is_an_input() {
    // Cargo climbs from the directory the command runs in, so a `.cargo`
    // directory anywhere between the generated crate and the workspace applies
    // to the nested build. None of them is reachable from a walk that starts at
    // the workspace, and `input_hash` skips a `target` directory during a walk,
    // so before the generated crate was walked too, an edit to one of these
    // files left the stamp matching while the build picked up new settings.
    let workspace = tempfile::tempdir().expect("workspace dir");
    let root = fs::canonicalize(workspace.path()).expect("resolved workspace");
    let crate_root = root.join("crates/under-test");
    fs::create_dir_all(&crate_root).expect("crate dir");
    fs::write(root.join("Cargo.toml"), "[workspace]\n").expect("manifest");

    // The file the old walk could not see: beneath `target/`, above the
    // generated crate.
    let between = root.join("target/tests/trybuild");
    let between_cargo = between.join(".cargo");
    fs::create_dir_all(&between_cargo).expect("nested cargo dir");
    let between_config = between_cargo.join("config.toml");
    fs::write(
        &between_config,
        "[build]\nrustflags = [\"-Copt-level=1\"]\n",
    )
    .expect("nested config");

    let generated = between.join("under-test");
    fs::create_dir_all(&generated).expect("generated crate");

    let tree = TrybuildTree::new(&crate_root, "under-test", "family", "variant");
    let cargo_home = Some(OsStr::new("cargo-home"));
    let before = tree
        .fingerprint_from(&generated, cargo_home)
        .expect("fingerprint before");
    let inputs = tree.inputs_from(&generated, cargo_home).expect("inputs");
    assert!(
        inputs.contains(&between_config),
        "configuration between the generated crate and the workspace applies to the nested build \
         and must be a preparation input; the probe reported {inputs:?}"
    );

    fs::write(
        &between_config,
        "[build]\nrustflags = [\"-Copt-level=2\"]\n",
    )
    .expect("edited nested config");
    let after = tree
        .fingerprint_from(&generated, cargo_home)
        .expect("fingerprint after");

    assert_ne!(
        before, after,
        "an edit to configuration beneath the target directory must invalidate the stamp"
    );
}
