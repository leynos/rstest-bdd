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

/// The compile kind of a unit in the selected tree walk.
///
/// Cargo resolves every requested target separately, so a unit reached
/// through the x86_64 target stays x86_64-scoped and its platform-gated
/// children are evaluated against that target alone. Host units cover build
/// dependencies and proc macros.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum UnitKind {
    /// A unit compiled for the host.
    Host,
    /// A unit compiled for the recorded target at this index.
    Target(usize),
}

/// The package ids reachable from `root` through the selected-target edges.
fn selected_ids(root: &PackageId, selection: &Selection) -> BTreeSet<PackageId> {
    let mut seen = BTreeSet::new();
    let mut pending = Vec::new();
    if selection.targets.is_empty() {
        pending.push((root.clone(), UnitKind::Host));
    } else {
        for index in 0..selection.targets.len() {
            pending.push((root.clone(), UnitKind::Target(index)));
        }
    }
    while let Some((id, kind)) = pending.pop() {
        if seen.insert((id.clone(), kind)) {
            queue_selected(&id, kind, selection, &mut pending);
        }
    }
    seen.into_iter().map(|(id, _)| id).collect()
}

/// Queue `id`'s dependencies the unit's target resolves.
fn queue_selected(
    id: &PackageId,
    unit: UnitKind,
    selection: &Selection,
    pending: &mut Vec<(PackageId, UnitKind)>,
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
                unit,
            };
            // The same package can be both a normal and a build dependency of
            // one parent. Cargo then compiles it once for the target and once
            // for the host, and each unit has its own selected edges, so every
            // distinct active unit is queued rather than only the first.
            if let Some(child) = selected_child(&edge, selection) {
                pending.push((dependency.pkg.clone(), child));
            }
        }
    }
}

/// One resolved dependency edge, and the unit kind it leaves.
struct Edge<'a> {
    /// The package the edge leaves.
    parent: &'a Package,
    /// The parent's resolved node.
    node: &'a Node,
    /// The resolved dependency.
    dependency: &'a NodeDep,
    /// The resolved kind and platform.
    kind: &'a cargo_metadata::DepKindInfo,
    /// The compile kind of the unit the edge leaves.
    unit: UnitKind,
}

/// Whether the edge is selected, and the compile kind of its child.
///
/// The child is `None` when the edge is not selected.
fn selected_child(edge: &Edge, selection: &Selection) -> Option<UnitKind> {
    edge_is_active(edge, selection).then(|| child_kind(edge, selection))
}

/// Whether the edge's platform, kind and optional activation select it.
///
/// A unit's platform is evaluated against its own target, which is what Cargo's
/// recursive walk does; a host unit uses the host cfg. An edge with no platform
/// is selected everywhere.
fn edge_is_active(edge: &Edge, selection: &Selection) -> bool {
    let platform_selected = match platform_kind(edge) {
        UnitKind::Host => edge
            .kind
            .target
            .as_ref()
            .is_none_or(|platform| platform.matches(selection.host, selection.host_cfg)),
        UnitKind::Target(index) => edge.kind.target.as_ref().is_none_or(|platform| {
            selection
                .targets
                .get(index)
                .is_some_and(|target| platform.matches(target.name, &target.cfg))
        }),
    };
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

/// The compile kind the edge's platform is evaluated against.
///
/// Cargo evaluates a build dependency against the host even when its parent is
/// a target unit. A proc-macro package changes the child's feature context but
/// does not change how the edge itself is gated.
fn platform_kind(edge: &Edge) -> UnitKind {
    match edge.unit {
        UnitKind::Host => UnitKind::Host,
        UnitKind::Target(_) if edge.kind.kind == DependencyKind::Build => UnitKind::Host,
        UnitKind::Target(index) => UnitKind::Target(index),
    }
}

/// The compile kind of the edge's child.
///
/// A build dependency and every dependency of a host unit compile for the
/// host, and so does a proc-macro package. Everything else inherits the
/// parent's target.
fn child_kind(edge: &Edge, selection: &Selection) -> UnitKind {
    match edge.unit {
        UnitKind::Host => UnitKind::Host,
        UnitKind::Target(_) if edge.kind.kind == DependencyKind::Build => UnitKind::Host,
        UnitKind::Target(index) => {
            let is_proc_macro = selection
                .packages
                .get(&edge.dependency.pkg)
                .copied()
                .is_some_and(is_proc_macro);
            if is_proc_macro {
                UnitKind::Host
            } else {
                UnitKind::Target(index)
            }
        }
    }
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
