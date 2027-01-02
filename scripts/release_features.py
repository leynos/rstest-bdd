"""Identify which optional Cargo dependencies enabled features activate.

A resolved node lists every optional dependency that was resolved into the
lockfile even when no enabled feature uses it. This module expands a package's
feature table the way Cargo does — ``dep:name`` markers and strong
``key/feature`` items — so the graph code can tell a compiled edge from a
merely resolved one. A weak ``key?/feature`` item only forwards to a feature
when *key* is already activated by some other item, so it does not activate the
dependency by itself.
"""

import dataclasses as dc
import typing as typ

if typ.TYPE_CHECKING:
    import collections.abc as cabc


@dc.dataclass(frozen=True, slots=True)
class DependencySpec:
    """One declaration from a package's ``dependencies`` array.

    Attributes
    ----------
    name:
        Real package name the declaration resolves to.
    rename:
        Dependency key in the manifest when it differs from *name*.
    optional:
        Whether the declaration is optional.
    target:
        Target cfg expression the declaration is gated on, when any.
    kind:
        ``cargo metadata`` dependency kind: ``None`` for a normal dependency,
        ``"build"`` or ``"dev"`` otherwise.
    """

    name: str
    rename: str | None
    optional: bool
    target: str | None = None
    kind: str | None = None

    @property
    def key(self) -> str:
        """Dependency key as Cargo writes it in the resolve node."""
        return self.rename or self.name


def feature_enables_dependency(
    features: cabc.Mapping[str, tuple[str, ...]],
    feature: str,
    key: str,
) -> bool:
    """Whether enabling *feature* (transitively) activates dependency *key*.

    Parameters
    ----------
    features:
        The package's feature table.
    feature:
        An enabled feature name.
    key:
        The optional dependency's manifest key.

    Returns
    -------
    bool
        Whether a ``dep:key`` or strong ``key/feature`` item is reachable from
        *feature*. A weak ``key?/feature`` item does not activate *key*.
    """
    seen: set[str] = set()
    pending = [feature]
    while pending:
        current = pending.pop()
        if current in seen:
            continue
        seen.add(current)
        items = features.get(current, ())
        if any(_item_enables(item, key) for item in items):
            return True
        pending.extend(item for item in items if item in features)
    return False


def _item_enables(item: str, key: str) -> bool:
    """Whether one feature *item* activates *key* by itself."""
    return item == f"dep:{key}" or item.startswith(f"{key}/")


def has_explicit_dep(features: cabc.Mapping[str, tuple[str, ...]], key: str) -> bool:
    """Whether any feature definition contains ``dep:key``.

    When explicit, Cargo creates no implicit feature for the optional
    dependency; otherwise enabling the feature named *key* enables it.

    Returns
    -------
    bool
        Whether ``dep:key`` appears in the feature table.
    """
    marker = f"dep:{key}"
    return any(marker in items for items in features.values())


def optional_dependency_active(
    features: cabc.Mapping[str, tuple[str, ...]],
    key: str,
    enabled: cabc.Sequence[str],
) -> bool:
    """Whether optional dependency *key* is enabled by *enabled* features.

    Parameters
    ----------
    features:
        The package's feature table.
    key:
        The optional dependency's manifest key.
    enabled:
        Feature names enabled on the resolved node.

    Returns
    -------
    bool
        Whether Cargo compiles the optional dependency.
    """
    enabled_set = set(enabled)
    if key in enabled_set and not has_explicit_dep(features, key):
        return True
    return any(feature_enables_dependency(features, name, key) for name in enabled_set)
