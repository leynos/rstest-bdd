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
    package_id,
    scratch,
    write_raw,
};

/// Remove the resolved node for `name` from a metadata document.
///
/// The package stays listed and any edge that names it stays in place, so the
/// result is a graph with an unresolved id rather than a different graph.
fn without_resolved_node(metadata: &str, name: &str) -> eyre::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(metadata)?;
    let id = serde_json::Value::String(package_id(name));
    let nodes = value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
    nodes.retain(|node| node.get("id") != Some(&id));
    Ok(serde_json::to_string(&value)?)
}

/// A metadata document whose dependency id has no resolved node.
fn metadata_without_dependency_node(name: &str) -> eyre::Result<String> {
    without_resolved_node(&metadata_with(&[name]), name)
}

/// A metadata document whose resolve root has no node.
fn metadata_without_root_node() -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    without_resolved_node(&metadata_with(&["rstest-bdd"]), fixture)
}

/// A metadata document with an unconditional registry dependency.
fn metadata_with_registry_dependency(name: &str) -> eyre::Result<String> {
    let mut value: serde_json::Value = serde_json::from_str(&metadata_with(&["rstest-bdd", name]))?;
    let packages = value
        .get_mut("packages")
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must list packages"))?;
    for package in packages {
        if package.get("name").and_then(serde_json::Value::as_str) == Some(name) {
            package["source"] = serde_json::Value::String(
                "registry+https://github.com/rust-lang/crates.io-index".to_owned(),
            );
        }
    }
    Ok(serde_json::to_string(&value)?)
}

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
        text.contains("omits a locally sourced package"),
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
        text.contains("resolves unconditionally"),
        "the error must name the omitted dependency: {text}"
    );
    Ok(())
}

#[rstest]
fn publishing_an_incomplete_closure_is_refused(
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

#[rstest]
fn publishing_unresolved_metadata_is_refused(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;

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

    let unresolved = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: metadata_without_dependency_node("rstest-bdd")?,
    };
    let error = store(root, "inputs", &unresolved)
        .expect_err("a graph with an unresolved dependency node must not publish");
    assert!(
        format!("{error:#}").contains("does not resolve"),
        "the refusal must name the unresolved edge: {error:#}"
    );

    let partial = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: metadata_with(&["rstest-bdd", "rstest-bdd-macros"]),
    };
    let error = store(root, "inputs", &partial).expect_err("a partial closure must not publish");
    assert!(
        format!("{error:#}").contains("omits a locally sourced package"),
        "the refusal must name the omitted package: {error:#}"
    );

    let registry = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: metadata_with_registry_dependency("serde")?,
    };
    let error = store(root, "inputs", &registry)
        .expect_err("an omitted unconditional registry dependency must not publish");
    assert!(
        format!("{error:#}").contains("resolves unconditionally"),
        "the refusal must name the omitted dependency: {error:#}"
    );
    Ok(())
}
