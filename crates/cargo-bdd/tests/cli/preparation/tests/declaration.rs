//! Regression coverage for the prepared CLI fixture.
//!
//! The family's input hash includes the workspace's Cargo configuration, so a
//! profile or linker change forces preparation instead of being absorbed by a
//! warm stamp. And the witness the preparation test asserts on — the fixture's
//! own test binaries in the profile — is shown to reject a tree that holds
//! unrelated artefacts instead, because a check that only ever runs against a
//! warm tree cannot distinguish a real preparation from a no-op.
//!
//! Declared beside `withdrawal` and `ownership` rather than inline in
//! `preparation.rs`, which keeps that file inside the repository's line budget.

use super::{
    FIXTURE_PACKAGE,
    budget::{self, Budget},
    family_roots,
    nested_cargo,
};
use crate::workspace_root;

#[test]
fn the_workspace_cargo_configuration_is_an_input() {
    // The fixture build runs beneath the workspace, so Cargo applies the
    // committed `.cargo/config.toml`: its development profile options and
    // Linux linker flags rebuild dependency artefacts without changing a
    // fixture source. A stamp that ignored it would survive such an edit and
    // the timed CLI test would compile the graph inside its own 180 s limit.
    //
    // Both sides are the family's *own* root list, so a root the family
    // stopped naming disappears from both and the case fails rather than
    // passing on a restated copy. A restated control would keep its own copy
    // of every root, and the hashes would then differ for a reason unrelated
    // to the configuration.
    let workspace = workspace_root();
    let roots = family_roots().expect("the family's roots should resolve");
    // Both sides are cut down by the same predicate, and the only root they
    // differ in is the committed `.cargo` one. Dropping every non-workspace
    // root instead — the obvious control — also removes `$CARGO_HOME/config.toml`
    // on a host that has one, and a family that stopped hashing the workspace
    // file would still report two different hashes: the case would pass over
    // the regression it exists to catch. Removing the Cargo home entry from
    // both sides keeps that one root as the single difference, without copying
    // a file outside the checkout.
    let committed = workspace.join(".cargo");
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cargo"))
        });
    let shared = |root: &std::path::PathBuf| {
        cargo_home
            .as_ref()
            .is_none_or(|home| !root.starts_with(home))
    };
    // `workspace_root` resolves, so both sides of this comparison are already
    // in one path form and a plain prefix test asks the question the caller
    // means — is this the same file — rather than the one the spelling
    // suggests. Comparing spellings is what failed on the Windows lane: the
    // probe reports the committed configuration through a `\\?\` verbatim
    // prefix, which no plainly spelled prefix matches, so the file was read as
    // absent while it sat in the list.
    let within_workspace = |root: &std::path::PathBuf| root.starts_with(&committed);
    let workspace_configuration: Vec<std::path::PathBuf> = roots
        .iter()
        .filter(|root| within_workspace(root))
        .cloned()
        .collect();
    assert!(
        workspace_configuration
            .iter()
            .any(|path| path.ends_with("config.toml")),
        "this checkout commits `.cargo/config.toml`, so the family must name it; the roots were \
         {roots:?}"
    );
    let control: Vec<std::path::PathBuf> =
        roots.iter().filter(|root| shared(root)).cloned().collect();
    // Filtered by the same predicate the removal is described with, not by
    // whole-path inequality: `control` holds the configuration's resolved form,
    // which differs from `committed` in every component the resolution added.
    // Comparing whole paths would leave the entry in place and this case would
    // then assert that a set equals itself.
    let without: Vec<std::path::PathBuf> = control
        .iter()
        .filter(|root| !within_workspace(root))
        .cloned()
        .collect();
    // The configuration is named as a root itself, so its full path reaches
    // the hash. That is deliberate — `input_hash` records a named root's
    // provenance because `build.rustc` and the other path-valued keys resolve
    // against the configuration's own directory — and it is why the two forms
    // are *not* interchangeable to the hash. Spelling cannot be what this case
    // pins: `family_roots` supplies the resolved form, so a stamp written
    // against it stays stable across a re-clone, which is the property the
    // fixture tests rely on.
    assert!(
        control
            .iter()
            .filter(|root| within_workspace(root))
            .all(|root| root.is_absolute()),
        "the configuration must be named absolutely, or the stamp would depend on where the \
         fixture happened to run: {control:?}"
    );
    let with_hash =
        nested_cargo::input_hash(&control).expect("hash with the workspace configuration");
    let without_hash =
        nested_cargo::input_hash(&without).expect("hash without the workspace configuration");
    assert_ne!(
        with_hash, without_hash,
        "the workspace Cargo configuration must change the CLI input hash; removing \
         {workspace_configuration:?} left it unchanged"
    );
}

#[test]
fn the_timed_graph_query_keeps_its_own_smaller_budget() {
    // A live graph query is now reached only on a lazy `cargo test` cache
    // miss, but it still runs inside the timed binary: the preparation budget
    // is 25 minutes, and this binary's period is 180 s, so under the
    // preparation bound a contended query could not return before nextest
    // killed the test, discarding the captured child output that names the
    // wait. The two bounds must therefore stay distinct, and this is the
    // comparison that keeps a later edit from re-merging them.
    //
    // The `.config/nextest.toml` period is not parsed here — this crate has no
    // TOML reader among its dev-dependencies — so the 180 s figure below is
    // the CLI override's period, restated. Keeping the two bounds apart is
    // what the assertion pins; a change to either figure belongs beside the
    // configuration entry that sets it, and must be mirrored here.
    //
    // Only the query's own bound is checked against the period here, because
    // the query and the probes are no longer charged separately: a cache miss
    // creates one `Deadline` and charges both graph queries and both identity
    // probes against it, so their sum cannot exceed the budget however each
    // command fares. A query that succeeds just inside its limit therefore
    // leaves the probes the remainder rather than a fresh allowance. A cache
    // hit is a local file read and charges nothing.
    //
    // This was not true before the deadline existed. Holding only the query's
    // bound below the period left a slow *success* free to hand both probes a
    // budget that was already spent; a query that *failed* was safe, which is
    // what the old comment generalized from, and the case in between is the
    // one that reached the runner's kill.
    let query = super::closure::TIMED_GRAPH_QUERY_TIMEOUT.as_secs();
    let preparation = nested_cargo::PREPARATION_COMMAND_TIMEOUT.as_secs();
    let cli_period = 180;
    assert!(
        query < preparation,
        "the timed graph query must keep a budget below the preparation test's {preparation}s, or \
         nextest kills the test before the query can report its own timeout"
    );
    assert!(
        query < cli_period,
        "a {query}s query under the CLI override's {cli_period}s period would be killed by \
         nextest before it could report its own timeout"
    );
}

#[test]
fn the_owned_packages_cover_the_whole_dependency_closure_and_reach_the_gate() {
    // Both halves of the fixture's build have to be declared, and the case
    // is written against the cached graph rather than against a literal so it
    // cannot drift from the fixture. The workspace crates are the transitive
    // path dependencies the manifest never names; the registry crates are
    // `inventory`, `serial_test` and their trees, whose units are compiled
    // into the same profile and are evictable in exactly the same way even
    // though their sources cannot change.
    //
    // `timed_preparation` is the production composition every timed gate
    // reaches, so the owned list asserted below is the one the gate is
    // actually handed rather than a set rebuilt beside it. The fixture's test
    // targets are part of that list as well: they are units named for the
    // target rather than for any package, so the closure alone leaves their
    // outputs unowned.
    let ((preparation, _environment, _deadline), graph) = budget::timed_preparation(
        super::closure::TIMED_GRAPH_QUERY_TIMEOUT,
        nested_cargo::running_under_nextest(),
    )
    .expect("preparation description should resolve");
    let closure = graph.closure();
    let declared: std::collections::BTreeSet<&str> = std::iter::once(FIXTURE_PACKAGE)
        .chain(closure.iter().map(String::as_str))
        .collect();
    let owned: std::collections::BTreeSet<&str> = preparation
        .owned_packages
        .iter()
        .map(String::as_str)
        .collect();
    let expected: std::collections::BTreeSet<&str> = closure
        .iter()
        .map(String::as_str)
        .chain(super::witness::FIXTURE_TEST_BINARIES)
        .collect();
    assert_eq!(
        owned, expected,
        "the preparation must hand the gate exactly the fixture's dependency closure and its test \
         targets"
    );

    // The registry half specifically: a list built from the manifests alone
    // holds the path crates and neither of these.
    for package in ["inventory", "serial_test"] {
        assert!(
            declared.contains(package),
            "the declaration must cover the fixture's registry dependencies; {package} is \
             compiled into the shared profile and its eviction would pass the gate"
        );
    }
    // And the transitive workspace half, which the manifests also omit.
    for package in [
        "rstest-bdd-harness",
        "rstest-bdd-patterns",
        "rstest-bdd-policy",
    ] {
        assert!(
            declared.contains(package),
            "the declaration must cover the fixture's transitive workspace dependencies; \
             {package} is built here and its eviction would pass the gate"
        );
    }
}

#[test]
fn the_closure_query_is_charged_against_the_budget_the_gate_receives() {
    // The hand-off the lazy cache-miss path depends on, driven through the
    // production composition. `timed_preparation_with` pays for the injected
    // acquisition and returns the deadline the probes are then charged
    // against, so what it returns must be the budget it was given less the
    // query — not a fresh allowance. The acquisition is injected rather than
    // the production loader so a cache hit, which runs no query, cannot make
    // this comparison vacuous; the sleep is what makes its cost observable
    // without taking the shared package-cache lock.
    let inputs = super::cli_preparation().expect("the family's inputs should resolve");
    let period = super::closure::TIMED_GRAPH_QUERY_TIMEOUT;
    let gate_budget = Budget::starting_now(period);
    let started = std::time::Instant::now();
    let ((_preparation, _environment, handed_on), _graph) =
        budget::timed_preparation_with(inputs, gate_budget, |_inputs, budget| {
            budget
                .deadline
                .cap(budget.query_limit, "the fixture dependency closure")?;
            std::thread::sleep(std::time::Duration::from_millis(50));
            Ok(super::graph_cache::FixtureGraph::synthetic(vec![
                "rstest-bdd".to_owned(),
            ]))
        })
        .expect("the description should resolve");
    let spent = started.elapsed();
    let left = handed_on
        .remaining()
        .expect("a two-minute budget outlives one graph query");
    assert!(
        left + spent <= period,
        "the probes must be left the budget less the query ({spent:?}), not a fresh allowance: \
         {left:?} remains of {period:?}"
    );
}
