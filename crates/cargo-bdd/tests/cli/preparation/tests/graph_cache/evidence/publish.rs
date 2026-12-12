//! Publication refusals for incomplete or unresolved graph evidence.
//!
//! These cases store a graph that admission would refuse, so the refusal has
//! to happen before the record replaces a good one.

use rstest::rstest;

use super::{
    super::graph,
    METADATA_WITHOUT_FIXTURE,
    METADATA_WITHOUT_REACHABLE_DEPENDENCY,
    MetadataDefect,
    fixture_root,
    metadata_with,
    metadata_with_defect,
    scratch,
};
use crate::preparation::graph_cache::{FixtureGraph, TargetSpec, load, store};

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
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
    };
    let error = store(root, "inputs", &empty).expect_err("an empty closure must not publish");
    assert!(
        format!("{error:#}").contains("complete evidence"),
        "the refusal must name the missing evidence: {error:#}"
    );

    let unreachable = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: METADATA_WITHOUT_REACHABLE_DEPENDENCY.to_owned(),
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
    };

    // A refused replacement must preserve the record that was already good:
    // deleting it before validation would leave every timed reader refusing.
    let good = graph(&["rstest-bdd"]);
    let packages = good.metadata()?.packages.len();
    store(root, "inputs", &good)?;
    let error = store(root, "inputs", &unreachable)
        .expect_err("a closure the graph does not reach must not publish");
    assert!(
        format!("{error:#}").contains("does not reach"),
        "the refusal must name the unreachable closure: {error:#}"
    );
    let preserved = load(root, "inputs")?
        .ok_or_else(|| eyre::eyre!("the refused replacement must preserve the record"))?;
    assert_eq!(
        preserved.closure(),
        ["rstest-bdd"],
        "the preserved record must keep its closure"
    );
    assert_eq!(
        preserved.metadata()?.packages.len(),
        packages,
        "the preserved record must keep its metadata"
    );
    Ok(())
}

#[rstest]
fn publishing_unparsable_or_unrelated_metadata_is_refused(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;

    let unparsable = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: "not json".to_owned(),
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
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
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
    };
    let error = store(root, "inputs", &unrelated)
        .expect_err("metadata without the fixture must not publish");
    assert!(
        format!("{error:#}").contains("fixture package"),
        "the refusal must name the missing package: {error:#}"
    );
    Ok(())
}

#[rstest]
fn publishing_an_unresolved_or_partial_graph_is_refused(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;

    let unresolved = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: metadata_with_defect(MetadataDefect::MissingDependencyNode("rstest-bdd"))?,
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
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
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
    };
    let error = store(root, "inputs", &partial).expect_err("a partial closure must not publish");
    assert!(
        format!("{error:#}").contains("a package the selected target resolves"),
        "the refusal must name the omitted package: {error:#}"
    );

    let registry = FixtureGraph {
        closure: vec!["rstest-bdd".to_owned()],
        metadata_json: metadata_with_defect(MetadataDefect::RegistryDependency("serde"))?,
        targets: vec![TargetSpec {
            name: "x86_64-unknown-linux-gnu".to_owned(),
            cfg: Vec::new(),
        }],
        host: String::new(),
        host_cfg: Vec::new(),
    };
    let error = store(root, "inputs", &registry)
        .expect_err("an omitted unconditional registry dependency must not publish");
    assert!(
        format!("{error:#}").contains("a package the selected target resolves"),
        "the refusal must name the omitted dependency: {error:#}"
    );
    Ok(())
}
