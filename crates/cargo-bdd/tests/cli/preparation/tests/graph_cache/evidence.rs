//! Refusals for incomplete or unreachable fixture evidence.
//!
//! A record is admitted only when its closure, metadata and resolved graph
//! agree. These cases write raw records or publish directly, exercising the
//! validation that must run before either admission or publication.

use rstest::rstest;

use super::{
    super::load,
    METADATA_WITHOUT_FIXTURE,
    METADATA_WITHOUT_REACHABLE_DEPENDENCY,
    fixture_root,
    metadata_with,
    package_id,
    scratch,
    write_raw,
};

#[path = "evidence/gates.rs"]
mod gates;
#[path = "evidence/host.rs"]
mod host;
#[path = "evidence/publish.rs"]
mod publish;
#[path = "evidence/selected.rs"]
mod selected;
#[path = "evidence/units.rs"]
mod units;

/// A defect a refusal case injects into synthetic metadata.
#[derive(Clone, Copy)]
enum MetadataDefect<'a> {
    /// The named dependency's id has no resolved node.
    MissingDependencyNode(&'a str),
    /// The fixture itself, the resolve root, has no node.
    MissingRootNode,
    /// The named dependency is unconditional and comes from the registry.
    RegistryDependency(&'a str),
}

/// A metadata document carrying `defect`.
///
/// The package stays listed and any edge that names a removed node stays in
/// place, so a missing node is an unresolved id rather than a different graph.
///
/// # Errors
///
/// Returns the parse, shape or serialization error of the synthetic document.
fn metadata_with_defect(defect: MetadataDefect<'_>) -> eyre::Result<String> {
    let (mut value, missing): (serde_json::Value, Option<serde_json::Value>) = match defect {
        MetadataDefect::MissingDependencyNode(name) => (
            serde_json::from_str(&metadata_with(&[name]))?,
            Some(serde_json::Value::String(package_id(name))),
        ),
        MetadataDefect::MissingRootNode => {
            let fixture = crate::preparation::FIXTURE_PACKAGE;
            (
                serde_json::from_str(&metadata_with(&["rstest-bdd"]))?,
                Some(serde_json::Value::String(package_id(fixture))),
            )
        }
        MetadataDefect::RegistryDependency(name) => (
            serde_json::from_str(&metadata_with(&["rstest-bdd", name]))?,
            None,
        ),
    };
    if let Some(missing) = missing {
        let nodes = value
            .get_mut("resolve")
            .and_then(|resolve| resolve.get_mut("nodes"))
            .and_then(serde_json::Value::as_array_mut)
            .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
        nodes.retain(|node| node.get("id") != Some(&missing));
    } else if let MetadataDefect::RegistryDependency(name) = defect {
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
    }
    Ok(serde_json::to_string(&value)?)
}

/// Write a record for `"inputs"`, bypassing `store`'s validation.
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
        "format": 4,
        "inputs": "inputs",
        "closure": closure,
        "metadata_json": metadata_json,
        "targets": [{"name": "", "cfg": []}],
        "host": "",
        "host_cfg": [],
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
        &metadata_with_defect(MetadataDefect::MissingDependencyNode("rstest-bdd"))?,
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
    write_record(
        &scratch,
        &["rstest-bdd"],
        &metadata_with_defect(MetadataDefect::MissingRootNode)?,
    )?;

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
        &metadata_with_defect(MetadataDefect::RegistryDependency("serde"))?,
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

/// A metadata document whose legacy and resolved dependency lists disagree.
fn metadata_with_disagreeing_dependency_lists() -> eyre::Result<String> {
    let fixture = crate::preparation::FIXTURE_PACKAGE;
    let mut value: serde_json::Value =
        serde_json::from_str(&metadata_with(&["rstest-bdd", "serde"]))?;
    let nodes = value
        .get_mut("resolve")
        .and_then(|resolve| resolve.get_mut("nodes"))
        .and_then(serde_json::Value::as_array_mut)
        .ok_or_else(|| eyre::eyre!("the synthetic metadata must have resolved nodes"))?;
    for node in nodes {
        if node.get("id").and_then(serde_json::Value::as_str) != Some(&package_id(fixture)) {
            continue;
        }
        if let Some(object) = node.as_object_mut() {
            object.insert("deps".to_owned(), serde_json::json!([]));
        }
    }
    Ok(serde_json::to_string(&value)?)
}

#[rstest]
fn recorded_metadata_with_disagreeing_dependency_lists_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The legacy list still names `serde`, but the resolved list omits it. The
    // selected walk reads only `deps`, so without a cross-check it would admit
    // a closure that omits a package reachability still finds.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_record(
        &scratch,
        &["rstest-bdd"],
        &metadata_with_disagreeing_dependency_lists()?,
    )?;

    let error = load(root, "inputs")
        .expect_err("disagreeing dependency lists must be refused at admission");
    assert!(
        format!("{error:#}").contains("dependency lists that disagree"),
        "the refusal must name the disagreeing lists: {error:#}"
    );
    Ok(())
}

#[rstest]
fn a_record_without_a_target_selection_is_refused_at_admission(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The walk would otherwise treat an empty selection as the host and admit
    // a closure that omits a target-only package.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let record = serde_json::json!({
        "format": 4,
        "inputs": "inputs",
        "closure": ["rstest-bdd"],
        "metadata_json": metadata_with(&["rstest-bdd"]),
        "targets": [],
        "host": "",
        "host_cfg": [],
    });
    write_raw(&scratch, &serde_json::to_vec(&record)?)?;
    let error = load(root, "inputs").expect_err("an empty target selection must be refused");
    assert!(
        format!("{error:#}").contains("no target selection"),
        "the refusal must name the missing selection: {error:#}"
    );
    Ok(())
}
