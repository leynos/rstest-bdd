"""Shared manifests, sources, and writers for the example-policy tests.

The manifest and source rules are exercised against the same small corpus, so
the fixtures live here rather than in either test module. Duplicating them by
rule would repeat the text whose shape each rule is about.
"""

import typing as typ

if typ.TYPE_CHECKING:
    from pathlib import Path

FACADE_MANIFEST = """\
[package]
name = "compliant-example"
version = "0.1.0"

[dev-dependencies]
rstest-bdd.workspace = true
"""

MACROS_MANIFEST = """\
[package]
name = "violating-example"
version = "0.1.0"

[dependencies]
rstest-bdd-macros = "0.7.0"
"""

TEST_MACROS_MANIFEST = """\
[package]
name = "test-macros-example"
version = "0.1.0"

[dev-dependencies]
rstest-bdd-test-macros = { path = "crates/rstest-bdd-test-macros" }
"""

RENAMED_TEST_MACROS_MANIFEST = """\
[package]
name = "renamed-test-macros-example"
version = "0.1.0"

[dev-dependencies.lints]
package = "rstest-bdd-test-macros"
path = "crates/rstest-bdd-test-macros"
"""

TARGET_TEST_MACROS_MANIFEST = """\
[package]
name = "target-test-macros-example"
version = "0.1.0"

[target.'cfg(unix)'.dependencies]
rstest-bdd-test-macros = { path = "crates/rstest-bdd-test-macros" }
"""

INHERITED_TEST_MACROS_MANIFEST = """\
[package]
name = "inherited-test-macros-example"
version = "0.1.0"

[dev-dependencies]
rstest-bdd-test-macros.workspace = true
"""

WORKSPACE_MANIFEST = """\
[workspace.dependencies]
rstest-bdd-test-macros = { path = "crates/rstest-bdd-test-macros" }
"""

PRELUDE_SOURCE = """\
use rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}
"""

CRATE_ROOT_SOURCE = """\
use rstest_bdd::{given};

#[given("a step")]
fn a_step() {}
"""

BRACED_PRELUDE_SOURCE = """\
use rstest_bdd::prelude::{given};

#[given("a step")]
fn a_step() {}
"""

GROUPED_PRELUDE_SOURCE = """\
use rstest_bdd::{prelude::given};

#[given("a step")]
fn a_step() {}
"""

WHITESPACE_ATTRIBUTE_SOURCE = """\
use rstest_bdd::given;

#[ given("a step")]
fn a_step() {}
"""

COMMENTED_PRELUDE_SOURCE = """\
use some_other_crate::Thing;

#[scenario(path = "tests/steps.feature")]
fn a_scenario() {}

// use rstest_bdd::prelude::*;
"""

STRING_PRELUDE_SOURCE = """\
use some_other_crate::Thing;

#[scenario(path = "tests/steps.feature")]
fn a_scenario() {}

const HINT: &str = "use rstest_bdd::prelude::*;";
"""

GROUPED_ROOT_MEMBER_SOURCE = """\
use rstest_bdd::{prelude::when, given};

#[given("a step")]
fn a_step() {}
"""

SPACED_PRELUDE_SOURCE = """\
use rstest_bdd:: prelude::*;

#[given("a step")]
fn a_step() {}
"""

SCENARIO_MACRO_SOURCE = """\
use rstest_bdd::scenarios;

scenarios!("tests/steps.feature");
"""

ABSOLUTE_ATTRIBUTE_SOURCE = """\
use rstest_bdd::prelude::*;

#[::rstest_bdd::given("a step")]
fn a_step() {}
"""

MACROS_SOURCE = """\
use rstest_bdd_macros::given;

#[given("a step")]
fn a_step() {}
"""

MACROS_ONLY_SOURCE = """\
use rstest_bdd_macros::given;
"""

QUALIFIED_ATTRIBUTE_SOURCE = """\
use rstest_bdd::prelude::*;

#[rstest_bdd::given("a step")]
fn a_step() {}
"""

RAW_MACROS_PATH_SOURCE = """\
use rstest_bdd::prelude::*;

rstest_bdd_macros::scenarios!("tests/steps.feature");
"""

RENAMED_MACROS_MANIFEST = """\
[package]
name = "renamed-example"
version = "0.1.0"

[dev-dependencies]
macros = { package = "rstest-bdd-macros", version = "0.7.0" }
"""

TARGET_MACROS_MANIFEST = """\
[package]
name = "target-table-example"
version = "0.1.0"

[target.'cfg(unix)'.dependencies]
rstest-bdd-macros = "0.7.0"
"""

NO_FACADE_SOURCE = """\
use some_other_crate::Thing;

#[scenario(path = "tests/steps.feature")]
fn a_scenario() {}
"""

DRIVER_SOURCE = """\
use rstest_bdd_harness::binary_test_support::locate_or_build_binary;

#[test]
fn the_binary_runs() {}
"""

PRIVATE_ATTRIBUTE_SOURCE = """\
use rstest::fixture;

#[rstest_bdd_test_macros::allow_fixture_expansion_lints]
#[fixture]
fn counter() -> u32 { 0 }
"""

STATEMENT_FIXTURE_SOURCE = """\
use rstest::fixture;
use rstest_bdd::prelude::*;

#[fixture]
fn counter() -> u32 {
    let counter = 0_u32;
    std::hint::black_box(&counter);
    counter
}

#[given("a counter")]
fn a_counter(counter: u32) { let _ = counter; }
"""


def write_example(
    root: Path, name: str, manifest: str, sources: dict[str, str]
) -> None:
    """
    Write one example crate beneath *root*.

    Parameters
    ----------
    root : Path
        The temporary repository root.
    name : str
        The example crate's directory name.
    manifest : str
        The manifest text to write.
    sources : dict[str, str]
        Relative source paths mapped to their contents.
    """
    crate = root / "examples" / name
    (crate / "tests").mkdir(parents=True)
    root_manifest = root / "Cargo.toml"
    if not root_manifest.exists():
        # The gate reads the workspace manifest for inherited aliases, so a
        # temporary repository root needs one.
        root_manifest.write_text("[workspace]\n", encoding="utf-8")
    (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")
    for relative, source in sources.items():
        (crate / relative).write_text(source, encoding="utf-8")


CFG_ATTR_SOURCE = """\
use rstest_bdd::prelude::*;

#[cfg_attr(all(), rstest_bdd::given("a step"))]
fn a_step() {}
"""

QUALIFIED_PRELUDE_ATTRIBUTE_SOURCE = """\
#[rstest_bdd::prelude::given("a step")]
fn a_step() {}
"""

INTERIOR_PATH_SOURCE = """\
use rstest_bdd::prelude::*;

fn helper() {
    support::rstest_bdd::helper();
}

#[given("a step")]
fn a_step() {}
"""

RAW_CRATE_PATH_SOURCE = """\
#[r#rstest_bdd::given("a step")]
fn a_step() {}
"""

CFG_ATTR_PREDICATE_SOURCE = """\
#[cfg_attr(given, derive(Debug))]
#[derive(Debug)]
struct Config;
"""

CFG_ATTR_ROOT_SOURCE = """\
#[cfg_attr(test, rstest_bdd::given("a step"))]
fn a_step() {}
"""

NESTED_CFG_ATTR_PREDICATE_SOURCE = """\
use rstest_bdd::prelude::*;

#[cfg_attr(test, cfg_attr(given, allow(dead_code)))]
fn helper() {}
"""

CFG_ATTR_CANONICAL_SOURCE = """\
#[cfg_attr(test, given("a step"))]
fn a_step() {}
"""

GROUPED_INTERIOR_PRELUDE_SOURCE = """\
use {support::rstest_bdd::prelude::*};

#[given("a step")]
fn a_step() {}
"""

CFG_ATTR_MULTI_SOURCE = """\
#[cfg_attr(test, allow(dead_code), given("a step"))]
fn a_step() {}
"""

CFG_ATTR_RAW_SOURCE = """\
#[r#cfg_attr(test, rstest_bdd::given("a value"))]
fn value() {}
"""

FIXTURE_ONLY_SOURCE = """\
#[support::scenario::fixture]
fn helper() {}
"""

RENAMED_FACADE_MANIFEST = """\
[package]
name = "renamed-facade-example"
version = "0.1.0"

[dev-dependencies]
bdd = { package = "rstest-bdd", version = "0.7.0" }
"""

LOCAL_SCENARIO_MACRO_SOURCE = """\
macro_rules! scenarios {
    () => {};
}

scenarios!();
"""

QUALIFIED_SCENARIO_MACRO_SOURCE = """\
rstest_bdd::scenarios!("tests/steps.feature");
"""

SELECTIVE_PRELUDE_SCENARIO_SOURCE = """\
use rstest_bdd::prelude::Slot;
use rstest_bdd::Slot;

macro_rules! scenarios {
    () => {};
}

scenarios!();
"""

LOCAL_GIVEN_MACRO_SOURCE = """\
use rstest_bdd::prelude::*;
use rstest_bdd::Slot;

macro_rules! given {
    () => {};
}

given!();
"""
