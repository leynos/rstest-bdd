//! Admission of a cached record, its staleness rules and its diagnostics.
//!
//! Each case drives `load` or `load_or_resolve` with an injected resolver, so
//! the matched path is proven not to spawn Cargo. The miss paths cover the two
//! runners separately: a named refusal under nextest, a lazy resolution under
//! plain `cargo test`.

use rstest::rstest;

use super::{
    super::{FixtureGraph, load, load_or_resolve, store},
    METADATA_JSON,
    METADATA_WITHOUT_FIXTURE,
    fixture_root,
    graph,
    names,
    scratch,
    write_raw,
};

#[rstest]
fn a_current_record_is_admitted_without_running_the_resolver(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The whole point of the cache: the timed path must reach its answer
    // without spawning Cargo. The resolver fails the case if it runs at all,
    // so the assertion is about the production admission path rather than
    // about a predicate called beside it.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    store(root, "inputs-a", &graph(&["rstest-bdd"]))?;

    let mut resolved = false;
    let admitted = load_or_resolve(root, "inputs-a", true, || {
        resolved = true;
        Ok(graph(&["wrong"]))
    })?;

    assert!(
        !resolved,
        "a record written for the current inputs must be admitted without invoking the resolver"
    );
    assert_eq!(
        names(&admitted),
        ["rstest-bdd"],
        "the admitted graph must be the cached record, not a live answer"
    );
    Ok(())
}

#[rstest]
fn a_record_for_other_inputs_is_never_used(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A record that does not match the current key must be treated as absent.
    // Using it would let a graph resolved before a fixture edit speak for the
    // edited fixture, which is exactly the stale-declaration defect the cache
    // must not introduce.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    store(root, "inputs-old", &graph(&["old"]))?;

    let mut resolutions = 0;
    let admitted = load_or_resolve(root, "inputs-new", false, || {
        resolutions += 1;
        Ok(graph(&["new"]))
    })?;

    assert_eq!(
        resolutions, 1,
        "a stale record must not be admitted; the resolver must run for the current inputs"
    );
    assert_eq!(
        names(&admitted),
        ["new"],
        "the admitted graph must belong to the current inputs"
    );
    assert_eq!(
        names(&load(root, "inputs-new")?.expect("the resolved graph must be stored")),
        ["new"],
        "the lazy resolution must be stored for later timed readers"
    );
    assert!(
        load(root, "inputs-old")?.is_none(),
        "the record must carry the new key, so the old key cannot match it"
    );
    Ok(())
}

#[rstest]
fn a_missing_record_under_nextest_refuses_with_the_remedy(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // Under nextest the test cannot prepare, so a miss must fail by name
    // rather than spend the assertion's period on a package-cache query. The
    // message has to name the remedy, because it is the only instruction a
    // reader gets.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let error = load_or_resolve(root, "inputs", true, || {
        panic!("nextest must refuse a cache miss rather than resolving it")
    })
    .expect_err("a cache miss under nextest must be refused");

    let text = format!("{error:#}");
    assert!(
        text.contains("make prepare-nested-fixtures"),
        "the refusal must name the preparation command: {text}"
    );
    assert!(
        text.contains("make prefetch-fixture-deps"),
        "the refusal must also name the fetch a cold cache needs: {text}"
    );
    Ok(())
}

#[rstest]
fn a_missing_record_under_cargo_test_resolves_and_stores_the_graph(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // Plain `cargo test` is the documented lazy path: a family that has never
    // been prepared may prepare inside the run. The cache must therefore
    // resolve a miss there and leave the record for the timed assertions that
    // follow it.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;

    let mut resolutions = 0;
    let admitted = load_or_resolve(root, "inputs", false, || {
        resolutions += 1;
        Ok(graph(&["rstest-bdd"]))
    })?;

    assert_eq!(resolutions, 1, "the lazy path must resolve the miss once");
    assert_eq!(
        names(&admitted),
        ["rstest-bdd"],
        "the lazy path must return the graph it resolved"
    );
    let stored = load(root, "inputs")?.expect("the lazy resolution must be stored");
    assert_eq!(
        names(&stored),
        ["rstest-bdd"],
        "the record must carry the graph the lazy path resolved"
    );
    Ok(())
}

#[rstest]
fn a_corrupt_record_is_reported_with_a_recovery(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // A file that exists but cannot be parsed is not the same fact as a
    // missing one. Reporting it as absent would silently discard the evidence
    // the record was supposed to carry, so the read error has to survive.
    // The recovery must name the record itself: the preparation targets do
    // not replace a corrupt file, so a bare `make prepare-nested-fixtures`
    // would fail at this same read for ever.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    write_raw(&scratch, b"not json")?;

    let error = load(root, "inputs").expect_err("a corrupt record must be reported");
    let text = format!("{error:#}");
    assert!(
        text.contains("not valid JSON"),
        "the error must name the malformed record: {text}"
    );
    assert!(
        text.contains("delete that file"),
        "the error must tell the reader to remove the corrupt record: {text}"
    );
    assert!(
        text.contains("make prepare-nested-fixtures"),
        "the error must tell the reader how to replace it: {text}"
    );
    Ok(())
}

#[rstest]
fn a_record_from_an_older_format_is_a_miss(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // The format field lets a later change retire an old shape without a
    // migration step: the record is a miss, and the next preparation rewrites
    // it in the current shape. The body here deliberately omits every field
    // the current shape needs, so the case fails if the version is checked
    // only after the whole record is deserialized.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    let stale = serde_json::json!({
        "format": 0,
    });
    write_raw(&scratch, &serde_json::to_vec(&stale)?)?;

    assert!(
        load(root, "inputs")?.is_none(),
        "a record written in an older format must not be admitted"
    );
    Ok(())
}

#[rstest]
fn a_warm_record_is_reused_by_a_second_warmup_and_the_timed_reader(
    scratch: std::io::Result<tempfile::TempDir>,
) -> eyre::Result<()> {
    // `make test` runs the preparation test on every invocation. On a warm
    // target that run must reuse the record rather than resolve the graph
    // again, and the timed readers that follow it must reuse it as well. A
    // resolver that fails the case if it runs proves both admissions.
    let scratch = scratch?;
    let root = fixture_root(&scratch)?;
    store(root, "inputs", &graph(&["rstest-bdd"]))?;

    let warmup = load_or_resolve(root, "inputs", false, refuse_to_resolve)?;
    assert_eq!(
        names(&warmup),
        ["rstest-bdd"],
        "the second warmup must reuse the record rather than resolve the graph"
    );
    let timed = load_or_resolve(root, "inputs", true, refuse_to_resolve)?;
    assert_eq!(
        names(&timed),
        ["rstest-bdd"],
        "the timed reader must reuse the record the warmup wrote"
    );
    Ok(())
}

/// A resolver that fails the case when a cached record was not reused.
fn refuse_to_resolve() -> eyre::Result<FixtureGraph> {
    panic!("a current record must be admitted without invoking the resolver")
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
    write_record(&scratch, &[], METADATA_JSON)?;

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
        metadata_json: METADATA_JSON.to_owned(),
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
    assert!(
        load(root, "inputs")?.is_none(),
        "a refused publication must not leave a record behind"
    );
    Ok(())
}
