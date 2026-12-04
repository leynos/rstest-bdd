//! Unit tests for workspace discovery.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io,
};

use rstest::{fixture, rstest};
use tempfile::TempDir;

use super::*;

/// Creates a valid temporary Cargo workspace for discovery tests.
#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn create_test_workspace() -> io::Result<TempDir> {
    let dir = TempDir::new()?;
    let cargo_toml = dir.path().join("Cargo.toml");
    fs::write(
        &cargo_toml,
        r#"[package]
name = "test-project"
version = "0.1.0"
edition = "2024"
"#,
    )?;

    // Create a simple src/lib.rs so the package is valid
    let src_dir = dir.path().join("src");
    fs::create_dir_all(&src_dir)?;
    fs::write(src_dir.join("lib.rs"), "")?;

    Ok(dir)
}

/// Discovers the workspace root and package when invoked from its root.
#[rstest]
fn discovers_workspace_from_root(create_test_workspace: io::Result<TempDir>) {
    let workspace = create_test_workspace.expect("test setup should succeed");
    let result = discover_workspace(workspace.path());
    assert!(result.is_ok());
    let info = result.expect("should discover workspace");
    assert_eq!(info.root, workspace.path());
    assert!(info.packages.contains(&"test-project".to_owned()));
}

/// Discovers the workspace root when invoked from a nested source directory.
#[rstest]
fn discovers_workspace_from_subdirectory(create_test_workspace: io::Result<TempDir>) {
    let workspace = create_test_workspace.expect("test setup should succeed");
    let subdir = workspace.path().join("src");
    let result = discover_workspace(&subdir);
    assert!(result.is_ok());
    let info = result.expect("should discover workspace");
    assert_eq!(info.root, workspace.path());
}

/// Reports that workspace discovery fails when no Cargo manifest is present.
#[rstest]
fn fails_when_no_manifest_found() {
    let dir = TempDir::new().expect("failed to create temp dir");
    let result = discover_workspace(dir.path());
    let err = result.expect_err("workspace discovery should fail when no Cargo.toml exists");
    assert!(err.to_string().contains("no Cargo.toml found"));
}

/// A feature file to create within a test workspace.
struct FeatureFixture {
    /// Path segments relative to the workspace root.
    relative_dir: &'static [&'static str],
    /// Name of the feature file to create.
    filename: &'static str,
    /// Content to write to the feature file.
    content: &'static str,
}

/// Creates a test workspace containing the fixture's feature file.
fn create_workspace_with_feature(fixture: &FeatureFixture) -> Result<Vec<PathBuf>, ServerError> {
    let workspace = create_test_workspace()?;
    let mut dir = workspace.path().to_path_buf();
    for segment in fixture.relative_dir {
        dir = dir.join(segment);
    }
    fs::create_dir_all(&dir)?;
    fs::write(dir.join(fixture.filename), fixture.content)?;

    find_feature_files(workspace.path())
}

/// Discovers feature files in supported directories, including nested paths.
#[rstest]
#[case(FeatureFixture {
    relative_dir: &["tests", "features"],
    filename: "example.feature",
    content: "Feature: Test",
})]
#[case(FeatureFixture {
    relative_dir: &["tests", "features", "nested"],
    filename: "nested.feature",
    content: "Feature: Nested",
})]
fn finds_feature_files_in_various_locations(#[case] fixture: FeatureFixture) {
    let features = create_workspace_with_feature(&fixture)
        .expect("test setup and feature discovery should succeed");

    assert_eq!(features.len(), 1);
    assert!(
        features
            .first()
            .expect("should have one feature")
            .ends_with(fixture.filename)
    );
}

/// Returns no feature files when the workspace contains none.
#[rstest]
fn returns_empty_when_no_feature_files(create_test_workspace: io::Result<TempDir>) {
    let workspace = create_test_workspace.expect("test setup should succeed");
    let features = find_feature_files(workspace.path()).expect("feature discovery should succeed");
    assert_eq!(features, Vec::<std::path::PathBuf>::new());
}

/// Creates and removes a temporary directory, returning its missing path.
fn create_missing_path() -> PathBuf {
    let temporary_directory = match TempDir::new() {
        Ok(temporary_directory) => temporary_directory,
        Err(error) => panic!("failed to create temp dir: {error}"),
    };
    let missing_path = temporary_directory.path().to_path_buf();
    if let Err(error) = temporary_directory.close() {
        panic!("failed to remove temp dir: {error}");
    }

    missing_path
}

/// Asserts that an error is `ServerError::Io` with `io::ErrorKind::NotFound`.
fn assert_not_found_error(error: ServerError) {
    assert_io_error_kind(error, io::ErrorKind::NotFound);
}

/// Asserts that a `ServerError::Io` wraps the expected I/O error kind.
pub(crate) fn assert_io_error_kind(error: ServerError, expected_kind: io::ErrorKind) {
    let ServerError::Io(source) = error else {
        panic!("expected an I/O error");
    };

    assert_eq!(source.kind(), expected_kind);
}

/// Selects a deterministic operation in the in-memory workspace model.
#[path = "workspace_tests/model.rs"]
mod model;

pub(crate) use model::{FailureSite, in_memory_workspace};

#[test]
fn reports_workspace_read_failure() {
    let missing_path = create_missing_path();

    let error = find_feature_files(&missing_path)
        .expect_err("missing workspace should return an I/O error");

    assert_not_found_error(error);
}

/// Returns `ServerError::Io` with `io::ErrorKind::NotFound` for a missing feature directory.
#[test]
fn reports_recursive_directory_read_failure() {
    let missing_path = create_missing_path();
    let mut features = Vec::new();

    let error =
        collect_feature_files_recursive(&StandardDirectoryReader, &missing_path, &mut features)
            .expect_err("missing feature directory should return an I/O error");

    assert_not_found_error(error);
}
