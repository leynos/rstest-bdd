//! Contract that the GPUI adapter has no production edge to the runtime crate.
//!
//! The adapter needs the runtime's panic renderer, which would pull the facade
//! and its procedural macros into every GPUI user's build. The harness owns that
//! renderer instead, so this test pins the resulting graph: `rstest-bdd` may be
//! a development dependency, because generated test bodies name runtime items,
//! but it must never be a normal or build dependency.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::Command,
    time::Duration,
};

use camino::Utf8PathBuf;
use cap_std::fs_utf8::Dir;
use cargo_metadata::{Dependency, DependencyKind, Metadata, MetadataCommand};
use rstest_bdd_harness::nested_cargo::{
    ProcessCapture,
    ProfileDestination,
    build_child_env,
    cargo_command,
    run_bounded_capture,
};

/// Wall-clock bound for the manifest probe.
///
/// Aligned below Nextest's 60-second hang detector: the helper kills and reaps
/// the child and drains its captured output within a couple of seconds, so its
/// cleanup completes before the runner would terminate the whole test. A probe
/// that exceeds this bound fails with the captured stderr instead of a generic
/// runner timeout.
const METADATA_TIMEOUT: Duration = Duration::from_secs(50);

/// Explain an incomplete stdout capture with both retained prefixes.
fn incomplete_stdout(context: &str, capture: &ProcessCapture) -> String {
    let stdout = capture.stdout();
    format!(
        concat!(
            "{} stdout was incomplete ({}; {} bytes retained; ",
            "excess discarded: {}); stdout:\n{}\nstderr ({}):\n{}"
        ),
        context,
        stdout.terminal_description(),
        stdout.bytes().len(),
        stdout.discarded_excess(),
        String::from_utf8_lossy(stdout.bytes()),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    )
}

/// The `cargo metadata` command for this crate's manifest, before the caller
/// applies its time bound.
fn metadata_command() -> Command {
    MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .no_deps()
        .cargo_command()
}

/// The adapter's declared dependencies, read without resolving the graph.
///
/// `--no-deps` keeps this check independent of the package cache and of any
/// sibling build. The probe runs through the harness's bounded runner, which
/// drains both output pipes and kills the child, and its descendants, on
/// timeout.
fn adapter_dependencies() -> Result<Vec<Dependency>, Box<dyn std::error::Error>> {
    let mut command = metadata_command();
    let capture = run_bounded_capture(&mut command, METADATA_TIMEOUT, usize::MAX)?;
    if !capture.child().succeeded() {
        return Err(format!(
            "cargo metadata must read the adapter manifest; child {}; stderr ({}):\n{}",
            capture.child(),
            capture.stderr().terminal_description(),
            String::from_utf8_lossy(capture.stderr().bytes()),
        )
        .into());
    }
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(incomplete_stdout("cargo metadata adapter query", &capture).into());
    };
    let metadata: Metadata = serde_json::from_slice(stdout)?;
    let package = metadata
        .packages
        .iter()
        .find(|package| package.name == "rstest-bdd-harness-gpui")
        .ok_or("metadata must include the adapter package")?;

    Ok(package.dependencies.clone())
}

#[test]
fn gpui_adapter_has_no_production_dependency_on_the_runtime()
-> Result<(), Box<dyn std::error::Error>> {
    let production_edges: Vec<_> = adapter_dependencies()?
        .into_iter()
        .filter(|dependency| dependency.name == "rstest-bdd")
        .filter(|dependency| {
            matches!(
                dependency.kind,
                DependencyKind::Normal | DependencyKind::Build | DependencyKind::Unknown
            )
        })
        .collect();

    assert!(
        production_edges.is_empty(),
        concat!(
            "rstest-bdd-harness-gpui must keep rstest-bdd as a development-only ",
            "dependency; found production edges: {:?}",
        ),
        production_edges,
    );

    Ok(())
}

#[test]
fn gpui_adapter_enables_the_harness_localization_feature() -> Result<(), Box<dyn std::error::Error>>
{
    let harness = adapter_dependencies()?
        .into_iter()
        .find(|dependency| {
            dependency.name == "rstest-bdd-harness" && dependency.kind == DependencyKind::Normal
        })
        .ok_or("the adapter must declare a normal rstest-bdd-harness dependency")?;

    assert!(
        harness
            .features
            .iter()
            .any(|feature| feature == "localization"),
        concat!(
            "the panic renderer and its catalogue are gated by the harness ",
            "localization feature; enabled features: {:?}",
        ),
        harness.features,
    );

    Ok(())
}

/// Metadata for every workspace member, read without resolving the graph.
///
/// The same bounded `--no-deps` probe the other tests use. Resolution through
/// `cargo metadata` runs a `rustc --print` target probe that waits in the
/// shared compile-admission queue, so a resolved graph is not a usable test
/// input on a busy host; the declared manifests are.
fn workspace_metadata() -> Result<Metadata, Box<dyn std::error::Error>> {
    let mut command = MetadataCommand::new()
        .manifest_path(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
        .no_deps()
        .cargo_command();
    let capture = run_bounded_capture(&mut command, METADATA_TIMEOUT, usize::MAX)?;
    assert!(
        capture.child().succeeded(),
        "cargo metadata must read the workspace manifests; child {}; stderr ({}):\n{}",
        capture.child(),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    );
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(incomplete_stdout("cargo metadata workspace query", &capture).into());
    };

    Ok(serde_json::from_slice(stdout)?)
}

/// Workspace packages reachable from this crate over normal and build edges.
///
/// Development edges are excluded on purpose: they are the adapter's own test
/// toolchain and never enter a consumer's build. Reachability is computed over
/// the members' declared manifests, which is sufficient because every crate in
/// this workspace that could carry the facade is itself a member. Reaching
/// `rstest-bdd` or `rstest-bdd-macros` would put the facade and its procedural
/// macros back into every GPUI user's graph.
fn consumer_graph_packages() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let metadata = workspace_metadata()?;
    let declared: HashMap<&str, Vec<&str>> = metadata
        .packages
        .iter()
        .map(|package| {
            let edges = package
                .dependencies
                .iter()
                .filter(|dependency| {
                    matches!(
                        dependency.kind,
                        DependencyKind::Normal | DependencyKind::Build | DependencyKind::Unknown
                    )
                })
                .map(|dependency| dependency.name.as_str())
                .collect();
            (package.name.as_str(), edges)
        })
        .collect();
    let members: HashSet<&str> = declared.keys().copied().collect();
    let mut reachable = HashSet::new();
    let mut pending = vec!["rstest-bdd-harness-gpui"];
    while let Some(name) = pending.pop() {
        if !reachable.insert(name) {
            continue;
        }
        if let Some(edges) = declared.get(name) {
            pending.extend(edges.iter().copied().filter(|edge| members.contains(edge)));
        }
    }
    Ok(reachable.into_iter().map(str::to_owned).collect())
}

#[test]
fn gpui_consumer_graph_excludes_the_runtime() -> Result<(), Box<dyn std::error::Error>> {
    let reachable = consumer_graph_packages()?;

    assert!(
        reachable
            .iter()
            .any(|package| package == "rstest-bdd-harness"),
        "the consumer graph walk must reach the harness, proving it is not vacuous",
    );
    for forbidden in ["rstest-bdd", "rstest-bdd-macros"] {
        assert!(
            !reachable.iter().any(|package| package == forbidden),
            concat!(
                "the adapter's normal and build graph must not reach `{}`, but the ",
                "resolved consumer graph includes it",
            ),
            forbidden,
        );
    }

    Ok(())
}

/// Scratch directory holding the generated standalone consumer.
///
/// Removed through its parent capability handle on drop, so a failed assertion
/// cannot leave the generated crate behind for the next run.
struct ScratchDir {
    /// Capability handle for the directory containing the generated tree.
    parent: Dir,
    /// Name of the generated tree within the parent.
    name: String,
    /// Standard-library path handed to the Cargo command.
    path: PathBuf,
}

impl Drop for ScratchDir {
    fn drop(&mut self) { let _ = self.parent.remove_dir_all(self.name.as_str()); }
}

/// Generate a consumer crate outside the workspace that depends on the adapter.
///
/// The workspace lockfile seeds the resolution: without it, offline mode
/// refuses to select a yanked version that the lock already pins (for example
/// `pin-project-lite 0.2.17`), and the consumer probe fails. `[workspace]`
/// makes the generated package its own workspace so it sees exactly a
/// consumer's normal and build graph, never the adapter's development
/// toolchain.
fn generate_standalone_consumer() -> Result<ScratchDir, Box<dyn std::error::Error>> {
    let base = Utf8PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let name = "standalone-consumer";
    let parent = Dir::open_ambient_dir(&base, cap_std::ambient_authority())?;
    let _ = parent.remove_dir_all(name);
    parent.create_dir_all(format!("{name}/src"))?;
    let workspace_root = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let Some(root) = workspace_root.parent().and_then(camino::Utf8Path::parent) else {
        return Err("the GPUI crate lives two levels below the workspace root".into());
    };
    let root_dir = Dir::open_ambient_dir(root, cap_std::ambient_authority())?;
    parent.write(format!("{name}/Cargo.lock"), root_dir.read("Cargo.lock")?)?;
    let adapter = Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let adapter = adapter.as_str().replace('\\', "/");
    let mut manifest = concat!(
        "[package]\n",
        "name = \"gpui-consumer-graph\"\n",
        "version = \"0.0.0\"\n",
        "edition = \"2024\"\n\n",
        "[workspace]\n\n",
        "[dependencies]\n",
        "rstest-bdd-harness-gpui = { path = \"",
    )
    .to_owned();
    manifest.push_str(&adapter);
    manifest.push_str("\" }\n");
    parent.write(format!("{name}/Cargo.toml"), manifest)?;
    parent.write(format!("{name}/src/lib.rs"), "")?;

    Ok(ScratchDir {
        parent,
        name: name.to_owned(),
        path: base.join(name).into_std_path_buf(),
    })
}

#[test]
fn standalone_consumer_graph_excludes_the_runtime() -> Result<(), Box<dyn std::error::Error>> {
    let consumer = generate_standalone_consumer()?;
    let env = build_child_env(&consumer.path, ProfileDestination::ChildScratch)?;
    let mut command = cargo_command(&env, &consumer.path);
    command.args([
        "tree",
        "-e",
        "normal,build",
        "--prefix",
        "none",
        "--offline",
    ]);
    let capture = run_bounded_capture(&mut command, METADATA_TIMEOUT, usize::MAX)?;
    assert!(
        capture.child().succeeded(),
        "cargo tree must read the standalone consumer graph; child {}; stderr ({}):\n{}",
        capture.child(),
        capture.stderr().terminal_description(),
        String::from_utf8_lossy(capture.stderr().bytes()),
    );
    let Some(stdout) = capture.stdout().complete_bytes() else {
        return Err(incomplete_stdout("cargo tree standalone consumer query", &capture).into());
    };
    let tree = String::from_utf8(stdout.to_vec())?;

    assert!(
        tree.lines()
            .any(|line| line.starts_with("rstest-bdd-harness-gpui v")),
        "the standalone consumer graph must include the adapter, proving the check is not vacuous",
    );
    for forbidden in ["rstest-bdd v", "rstest-bdd-macros v"] {
        assert!(
            !tree.lines().any(|line| line.starts_with(forbidden)),
            concat!("the standalone consumer graph must not include `{}`, but cargo tree lists it",),
            forbidden,
        );
    }

    Ok(())
}
