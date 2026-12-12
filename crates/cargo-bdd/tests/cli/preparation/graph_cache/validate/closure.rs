//! The selected-target closure a cached graph must declare.
//!
//! `cargo tree` prunes target-gated and optional edges that are not selected,
//! while `cargo metadata` resolves every target and lists optional packages the
//! build graph may not enable. The walk here reproduces the selected tree from
//! the record's target, cfg and each package's enabled features, so admission
//! refuses a closure that omits a compiled unit without rejecting a valid one.

use std::collections::{BTreeMap, BTreeSet};

use cargo_metadata::{
    Dependency,
    DependencyKind,
    Node,
    NodeDep,
    Package,
    PackageId,
    cargo_platform::Cfg,
};
use eyre::Result;

/// One target the tree query resolved, with its parsed cfg set.
pub(super) struct ResolvedTarget<'a> {
    /// The name Cargo's platform expressions compare against.
    pub(super) name: &'a str,
    /// The target's cfg set.
    pub(super) cfg: Vec<Cfg>,
}

/// The resolved graph and target selection a walk uses.
pub(super) struct Selection<'a> {
    /// The resolved graph's nodes, by package id.
    pub(super) nodes: &'a BTreeMap<PackageId, &'a Node>,
    /// The metadata's packages, by package id.
    pub(super) packages: &'a BTreeMap<PackageId, &'a Package>,
    /// The workspace members, whose dev-dependencies `cargo tree` includes.
    pub(super) members: &'a BTreeSet<&'a PackageId>,
    /// The targets the tree query resolved.
    pub(super) targets: &'a [ResolvedTarget<'a>],
    /// The host triple build dependencies and proc macros compile for.
    pub(super) host: &'a str,
    /// The host's cfg set.
    pub(super) host_cfg: &'a [Cfg],
}

/// Refuse a closure that omits a package the selected target resolves.
///
/// `cargo tree` prunes target-gated and optional edges that are not selected,
/// while `cargo metadata` resolves every target and lists optional packages the
/// build graph may not enable. A containment check against the whole metadata
/// graph would therefore reject a valid record; evaluating the recorded target
/// and cfg, and the packages' enabled features, reproduces the selected tree.
pub(super) fn ensure_selected_closure_is_declared(
    closure: &[String],
    root: &PackageId,
    selection: &Selection,
) -> Result<()> {
    ensure_declared(
        closure,
        selected_ids(root, selection)
            .into_iter()
            .filter_map(|id| selection.packages.get(&id))
            .map(|package| package.name.as_str()),
        "a package the selected target resolves",
    )
}

/// Refuse a closure that omits any of `names`.
fn ensure_declared<'a>(
    closure: &[String],
    names: impl Iterator<Item = &'a str>,
    what: &str,
) -> Result<()> {
    let declared: BTreeSet<&str> = closure.iter().map(String::as_str).collect();
    let missing = names
        .filter(|name| *name != crate::preparation::FIXTURE_PACKAGE)
        .find(|name| !declared.contains(name));
    missing.map_or_else(
        || Ok(()),
        |name| Err(eyre::eyre!("the cached closure omits {what}: {name}")),
    )
}

/// The package ids reachable from `root` through the selected-target edges.
fn selected_ids(root: &PackageId, selection: &Selection) -> BTreeSet<PackageId> {
    let mut seen = BTreeSet::new();
    let mut pending = vec![(root.clone(), false)];
    while let Some((id, host_unit)) = pending.pop() {
        if seen.insert((id.clone(), host_unit)) {
            queue_selected(&id, host_unit, selection, &mut pending);
        }
    }
    seen.into_iter().map(|(id, _)| id).collect()
}

/// Queue `id`'s dependencies the selected target resolves.
fn queue_selected(
    id: &PackageId,
    host_unit: bool,
    selection: &Selection,
    pending: &mut Vec<(PackageId, bool)>,
) {
    let Some(node) = selection.nodes.get(id) else {
        return;
    };
    let Some(parent) = selection.packages.get(id) else {
        return;
    };
    for dependency in &node.deps {
        for kind in &dependency.dep_kinds {
            let edge = Edge {
                parent,
                node,
                dependency,
                kind,
                host_unit,
            };
            // The same package can be both a normal and a build dependency of
            // one parent. Cargo then compiles it once for the target and once
            // for the host, and each unit has its own selected edges, so every
            // distinct active unit is queued rather than only the first.
            if let Some(child_host) = selected_child(&edge, selection) {
                pending.push((dependency.pkg.clone(), child_host));
            }
        }
    }
}

/// One resolved dependency edge, and whether it belongs to a host unit.
struct Edge<'a> {
    /// The package the edge leaves.
    parent: &'a Package,
    /// The parent's resolved node.
    node: &'a Node,
    /// The resolved dependency.
    dependency: &'a NodeDep,
    /// The resolved kind and platform.
    kind: &'a cargo_metadata::DepKindInfo,
    /// Whether the parent unit is compiled for the host.
    host_unit: bool,
}

/// Whether the edge is selected, and whether its child is a host unit.
///
/// The returned boolean is `None` when the edge is not selected. Build
/// dependencies and proc-macro packages are compiled for the host, so their
/// edges are evaluated against the host cfg and their children remain host
/// units.
fn selected_child(edge: &Edge, selection: &Selection) -> Option<bool> {
    edge_is_active(edge, selection).then(|| child_is_host(edge, selection))
}

/// Whether the edge's platform, kind and optional activation select it.
///
/// Cargo resolves every requested target and shows the union of their trees,
/// so a target-gated edge is selected when it matches any recorded target. A
/// build dependency or a host unit is compiled for the host regardless, so its
/// platform is evaluated against the host cfg alone.
fn edge_is_active(edge: &Edge, selection: &Selection) -> bool {
    let host_edge = edge.host_unit || edge.kind.kind == DependencyKind::Build;
    let platform = edge.kind.target.as_ref();
    let platform_selected = platform.is_none_or(|platform| {
        if host_edge {
            platform.matches(selection.host, selection.host_cfg)
        } else {
            selection
                .targets
                .iter()
                .any(|target| platform.matches(target.name, &target.cfg))
        }
    });
    if !platform_selected {
        return false;
    }
    let allow_dev = selection.members.contains(&edge.parent.id);
    if !allow_dev && edge.kind.kind == DependencyKind::Development {
        return false;
    }
    manifest_dependency(edge.parent, edge.dependency, edge.kind, selection.packages).is_none_or(
        |(manifest, key)| !manifest.optional || feature_activates(edge.parent, edge.node, key),
    )
}

/// Whether the edge's child is a host unit.
fn child_is_host(edge: &Edge, selection: &Selection) -> bool {
    let host_edge = edge.host_unit || edge.kind.kind == DependencyKind::Build;
    host_edge
        || selection
            .packages
            .get(&edge.dependency.pkg)
            .copied()
            .is_some_and(is_proc_macro)
}

/// Whether a package is a proc-macro, which compiles for the host.
fn is_proc_macro(package: &Package) -> bool {
    package
        .targets
        .iter()
        .any(|target| target.kind.contains(&cargo_metadata::TargetKind::ProcMacro))
}

/// The manifest dependency entry a resolved kind refers to.
///
/// The kind and target must match so an optional normal edge is not confused
/// with a non-optional dev or target-gated entry for the same package.
fn manifest_dependency<'a>(
    parent: &'a Package,
    dependency: &NodeDep,
    kind: &cargo_metadata::DepKindInfo,
    packages: &BTreeMap<PackageId, &Package>,
) -> Option<(&'a Dependency, &'a str)> {
    let child = packages
        .get(&dependency.pkg)
        .map(|package| package.name.as_str());
    let named = |manifest: &&Dependency| {
        child.is_some_and(|child| manifest.name == child)
            || manifest.rename.as_deref() == Some(dependency.name.as_str())
    };
    let manifest = parent
        .dependencies
        .iter()
        .find(|manifest| {
            named(manifest)
                && manifest.kind == kind.kind
                && manifest.target.as_ref() == kind.target.as_ref()
        })
        .or_else(|| {
            parent
                .dependencies
                .iter()
                .find(|manifest| named(manifest) && manifest.kind == kind.kind)
        })?;
    // Feature definitions use the manifest dependency key, which may be a
    // rename and may contain hyphens; `NodeDep.name` is the library target
    // name and can use underscores instead.
    let key = manifest.rename.as_deref().unwrap_or(manifest.name.as_str());
    Some((manifest, key))
}

/// Whether the package's enabled features activate `dep_key`.
///
/// `dep:name` and `name/feature` activate an optional dependency;
/// `name?/feature` only forwards a feature when the dependency is already
/// active, so it does not.
fn feature_activates(parent: &Package, node: &Node, dep_key: &str) -> bool {
    let mut pending: Vec<&str> = node.features.iter().map(AsRef::as_ref).collect();
    let mut seen = BTreeSet::new();
    while let Some(feature) = pending.pop() {
        if seen.insert(feature) && activates_dependency(parent, feature, dep_key, &mut pending) {
            return true;
        }
    }
    false
}

/// Whether one enabled feature definition activates `dep_key`.
fn activates_dependency<'a>(
    parent: &'a Package,
    feature: &str,
    dep_key: &str,
    pending: &mut Vec<&'a str>,
) -> bool {
    let Some(items) = parent.features.get(feature) else {
        return false;
    };
    let mut activates = false;
    for item in items {
        if let Some(dependency) = item.strip_prefix("dep:") {
            activates |= dependency == dep_key;
        } else if let Some((base, _)) = item.split_once('/') {
            activates |= !base.ends_with('?') && base == dep_key;
        } else {
            pending.push(item.as_str());
        }
    }
    activates
}
