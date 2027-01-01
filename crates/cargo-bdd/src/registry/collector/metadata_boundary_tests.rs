//! Metadata-phase boundary tests for registry collection.
//!
//! These cases drive the real supervised `cargo metadata` path with a fake
//! `cargo` script, so failure modes, the exact stream-limit boundary and the
//! wall-clock timeout stay distinguishable at the CLI boundary.
#![cfg(unix)]

use std::{io, path::Path};

use super::{
    boundary::support::{FakeProject, SHORT_TIMEOUT, TIMEOUT, limits, metadata_json, write_script},
    collect_registry_using,
};

#[test]
fn metadata_failure_modes_are_distinguishable() -> io::Result<()> {
    let project = FakeProject::new()?;
    let cargo = project.cargo("unused", "  :\n")?;
    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        "echo 'metadata exploded' >&2\nexit 3",
    )?;
    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("a failing metadata call must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("cargo metadata") && message.contains("metadata exploded"),
        "a non-zero metadata exit carries its stderr: {message}",
    );

    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        "printf '%s\\n' '{\"packages\": ['",
    )?;
    let error = collect_registry_using(&cargo, limits(), TIMEOUT)
        .expect_err("malformed metadata JSON must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("failed to parse `cargo metadata`"),
        "a malformed metadata body is a parse error: {message}",
    );

    let oversized = metadata_json(project.root(), &["only"]);
    write_script(
        project.dir(),
        Path::new("fake-cargo"),
        format!("printf '%s\\n' '{oversized}'"),
    )?;
    let mut bounds = limits();
    bounds.stream_bytes = oversized.len() - 1;
    let error = collect_registry_using(&cargo, bounds, TIMEOUT)
        .expect_err("an oversized metadata stream must abort");
    let message = format!("{error:#}");
    assert!(
        message.contains("cargo metadata") && message.contains("incomplete"),
        "the metadata stream is bounded before parsing: {message}",
    );
    Ok(())
}

#[test]
fn metadata_line_exactly_at_the_limit_is_accepted() {
    let metadata = metadata_json(Path::new("/fake"), &["only"]);
    let details = super::parse_metadata(metadata.as_bytes(), metadata.len())
        .expect("a metadata line exactly at its limit is accepted");
    assert_eq!(
        details.workspace_members.len(),
        1,
        "the parsed document keeps the workspace member",
    );

    let error = super::parse_metadata(metadata.as_bytes(), metadata.len() - 1)
        .expect_err("a metadata line one byte over its limit must be refused");
    let message = format!("{error:#}");
    assert!(
        message.contains("stream limit"),
        "the refusal names the limit it exceeded: {message}",
    );
}

#[test]
fn a_build_that_outlives_its_timeout_is_reported_as_timed_out() -> io::Result<()> {
    let project = FakeProject::new()?;
    let cargo = project.cargo(&metadata_json(project.root(), &["only"]), "  sleep 30\n")?;

    let error = collect_registry_using(&cargo, limits(), SHORT_TIMEOUT)
        .expect_err("a hung build must be terminated at its bound");
    let message = format!("{error:#}");
    assert!(
        message.contains("wall-clock bound"),
        "the harness timeout is distinguishable from parse failures: {message}",
    );
    Ok(())
}
