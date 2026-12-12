//! Refusals for incomplete or unreachable fixture evidence.
//!
//! A record is admitted only when its closure, metadata and resolved graph
//! agree. These cases write raw records or publish directly, exercising the
//! validation that must run before either admission or publication.

use rstest::rstest;
use support::{
    metadata_with_registry_dependency,
    metadata_without_dependency_node,
    metadata_without_root_node,
    write_record,
};

use super::{
    super::load,
    METADATA_WITHOUT_FIXTURE,
    METADATA_WITHOUT_REACHABLE_DEPENDENCY,
    fixture_root,
    metadata_with,
    package_id,
    scratch,
};

#[path = "evidence/publish.rs"]
mod publish;
#[path = "evidence/selected.rs"]
mod selected;
#[path = "evidence/support.rs"]
mod support;

#[rstest]
fn an_empty_recorded_closure_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A truncated or handwritten record can match the key while carrying no
    // evidence at all. Admitting it would let the ownership regression compare
    // the declaration against an empty package set and pass vacuously.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(&scratch, &[], &metadata_with(&["rstest-bdd"]))?;

    let error = load(root, "inputs").expect_err("an empty closure must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("incomplete"),
        "the error must name the record as incomplete: {text}"
    );
    assert!(
        text.contains("closure is empty"),
        "the error must name the missing evidence: {text}"
    );
    Ok(())
}

#[rstest]
fn recorded_metadata_that_does_not_parse_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The metadata is stored as the bytes Cargo printed rather than as a
    // struct, so a record can match the key while its evidence is malformed.
    // The parse failure must name the evidence rather than read as an empty
    // graph.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(&scratch, &["rstest-bdd"], "not json")?;

    let error = load(root, "inputs").expect_err("malformed evidence must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("incomplete"),
        "the error must name the record as incomplete: {text}"
    );
    assert!(
        text.contains("cached `cargo metadata`"),
        "the error must name the evidence it could not parse: {text}"
    );
    Ok(())
}

#[rstest]
fn recorded_metadata_without_the_fixture_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // Parseable metadata is not enough: the record must resolve the fixture
    // the ownership regression reads. Accepting an unrelated document would
    // let the comparison pass against the wrong graph.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(&scratch, &["rstest-bdd"], METADATA_WITHOUT_FIXTURE)?;

    let error = load(root, "inputs").expect_err("metadata without the fixture must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("does not contain the fixture package"),
        "the error must name the missing package: {text}"
    );
    Ok(())
}

#[rstest]
fn recorded_metadata_without_a_reachable_dependency_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A graph can name the fixture as its root and still omit the edges that
    // make the closure its evidence. The admission must refuse that partial
    // graph rather than let the ownership comparison run against it.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(
        &scratch,
        &["rstest-bdd"],
        METADATA_WITHOUT_REACHABLE_DEPENDENCY,
    )?;

    let error =
        load(root, "inputs").expect_err("a closure the graph does not reach must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("does not reach"),
        "the error must name the unreachable closure: {text}"
    );
    Ok(())
}

#[rstest]
fn recorded_metadata_without_a_dependency_node_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The edge names an id that is listed in `packages` but has no resolved
    // node. The walk would stop there and treat the missing subtree as absent,
    // so admission must refuse the graph rather than count it as reached.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(
        &scratch,
        &["rstest-bdd"],
        &metadata_without_dependency_node("rstest-bdd")?,
    )?;

    let error = load(root, "inputs").expect_err("a missing dependency node must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("does not resolve"),
        "the error must name the unresolved edge: {text}"
    );
    Ok(())
}

#[rstest]
fn recorded_metadata_without_a_root_node_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A non-empty node set is not enough: the fixture itself must be resolved,
    // or the walk has no starting point.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(&scratch, &["rstest-bdd"], &metadata_without_root_node()?)?;

    let error = load(root, "inputs").expect_err("a missing root node must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("resolve root has no resolved node"),
        "the error must name the missing root node: {text}"
    );
    Ok(())
}

#[rstest]
fn a_partial_recorded_closure_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The closure is the declaration the gate vouches for. A closure that
    // names only one of two reachable local packages leaves the other's units
    // outside the declaration, which is the stale-declaration defect the
    // ownership case exists to catch.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(
        &scratch,
        &["rstest-bdd"],
        &metadata_with(&["rstest-bdd", "rstest-bdd-macros"]),
    )?;

    let error = load(root, "inputs").expect_err("a partial closure must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("a package the selected target resolves"),
        "the error must name the omitted package: {text}"
    );
    Ok(())
}

#[rstest]
fn an_omitted_unconditional_registry_dependency_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The local packages are all declared, but an unconditional registry
    // dependency is not. Its units are compiled into the same profile, so an
    // evicted fingerprint would pass the gate and rebuild in a timed test.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(
        &scratch,
        &["rstest-bdd"],
        &metadata_with_registry_dependency("serde")?,
    )?;

    let error = load(root, "inputs")
        .expect_err("an omitted unconditional registry dependency must be refused");
    let text = format!("{error:#}");
    assert!(
        text.contains("a package the selected target resolves"),
        "the error must name the omitted dependency: {text}"
    );
    Ok(())
}
