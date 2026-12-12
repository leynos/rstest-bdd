//! Refusals for incomplete or unreachable fixture evidence.
//!
//! A record is admitted only when its closure, metadata and resolved graph
//! agree. These cases write raw records or publish directly, exercising the
//! validation that must run before either admission or publication.

use rstest::rstest;

use super::{
    super::{FixtureGraph, load, store},
    METADATA_WITHOUT_FIXTURE,
    METADATA_WITHOUT_REACHABLE_DEPENDENCY,
    fixture_root,
    metadata_with,
    scratch,
    write_raw,
};

/// Write a record for `"inputs"`, bypassing [`store`]'s validation.
///
/// # Errors
///
/// Returns the serialization or write error.
fn write_record(
    scratch: &tempfile::TempDir,
    closure: &[&str],
    metadata_json: &str,
) -> eyre::Result<()> {
    let record = serde_json::json!({
        "format": 1,
        "inputs": "inputs",
        "closure": closure,
        "metadata_json": metadata_json,
    });
    write_raw(scratch, &serde_json::to_vec(&record)?)
}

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
fn publishing_an_incomplete_graph_is_refused(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The refusal has to happen before publication: a record that cannot be
    // admitted would otherwise replace a good one and leave every timed
    // reader refusing until the next cold preparation.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;

    let empty = FixtureGraph {
        closure: Vec::new(),
        metadata_json: metadata_with(&["rstest-bdd"]),
    };
    let error = store(root, "inputs", &empty).expect_err("an empty closure must not publish");
    assert!(
        format!("{error:#}").contains("complete evidence"),
        "the refusal must name the missing evidence: {error:#}"
    );

    let unparsable = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: "not json".to_owned(),
    };
    let error =
        store(root, "inputs", &unparsable).expect_err("unparsable evidence must not publish");
    assert!(
        format!("{error:#}").contains("must parse"),
        "the refusal must name the metadata: {error:#}"
    );
    let unrelated = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: METADATA_WITHOUT_FIXTURE.to_owned(),
    };
    let error = store(root, "inputs", &unrelated)
        .expect_err("metadata without the fixture must not publish");
    assert!(
        format!("{error:#}").contains("fixture package"),
        "the refusal must name the missing package: {error:#}"
    );
    let unreachable = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: METADATA_WITHOUT_REACHABLE_DEPENDENCY.to_owned(),
    };
    let error = store(root, "inputs", &unreachable)
        .expect_err("a closure the graph does not reach must not publish");
    assert!(
        format!("{error:#}").contains("does not reach"),
        "the refusal must name the unreachable closure: {error:#}"
    );
    assert!(
        load(root, "inputs")?.is_none(),
        "a refused publication must not leave a record behind"
    );
    Ok(())
}
