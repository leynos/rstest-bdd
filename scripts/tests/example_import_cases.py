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

GROUPED_ALIAS_SOURCE = """\
use {rstest_bdd as bdd, rstest_bdd::prelude::*};

#[bdd::given("a step")]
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

RENAMED_ATTRIBUTE_SOURCE = """\
use rstest_bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

GROUPED_RENAMED_ATTRIBUTE_SOURCE = """\
use rstest_bdd::{given as setup};

#[setup("a step")]
fn a_step() {}
"""

RENAMED_SCENARIO_MACRO_SOURCE = """\
use rstest_bdd::scenarios as cases;

cases!("tests/steps.feature");
"""

PRELUDE_DIRECT_RENAMED_SOURCE = """\
use rstest_bdd::prelude::given as setup;

#[setup("a step")]
fn a_step() {}
"""

PRELUDE_GROUPED_RENAMED_SOURCE = """\
use rstest_bdd::prelude::{given as setup};

#[setup("a step")]
fn a_step() {}
"""

FACADE_CHAIN_ALIAS_SOURCE = """\
use rstest_bdd as bdd;
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

GROUPED_SELF_ALIAS_SOURCE = """\
use rstest_bdd::{self as bdd};
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

TRANSITIVE_ALIAS_SOURCE = """\
use rstest_bdd as a;
use a as b;
use b::given as setup;

#[setup("a step")]
fn a_step() {}
"""

MODULE_QUALIFIED_ALIAS_SOURCE = """\
use rstest_bdd::given as setup;

#[self::setup("a step")]
fn a_step() {}
"""

REBOUND_ALIAS_SOURCE = """\
use rstest_bdd::given as setup;
use setup as arrange;

#[arrange("a step")]
fn a_step() {}
"""

RAW_PRELUDE_SOURCE = """\
use rstest_bdd::r#prelude::*;

#[given("a step")]
fn a_step() {}
"""

ABSOLUTE_ALIAS_SOURCE = """\
use ::rstest_bdd as bdd;
use rstest_bdd::prelude::*;

#[bdd::given("a step")]
fn a_step() {}
"""

PRELUDE_MODULE_ALIAS_SOURCE = """\
use rstest_bdd as bdd;
use bdd::prelude as steps;
use steps::given as setup;

#[setup("a step")]
fn a_step() {}
"""

SUPER_ALIAS_SOURCE = """\
use rstest_bdd::given as setup;

mod nested {
    #[super::setup("a step")]
    fn a_step() {}
}
"""

MODULE_SCOPED_ALIAS_SOURCE = """\
mod steps {
    pub use rstest_bdd::given as setup;
}

#[steps::setup("a step")]
fn a_step() {}
"""

REBOUND_ORDINARY_SOURCE = """\
use rstest_bdd::given;
use given as setup;

#[setup("a step")]
fn a_step() {}
"""

MULTI_PRELUDE_ALIAS_SOURCE = """\
use rstest_bdd::prelude::{given as setup, when as act};

#[setup("a step")]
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

FACADE_ALIAS_SOURCE = """\
use rstest_bdd as bdd;
use rstest_bdd::prelude::*;

#[bdd::when("a step")]
fn a_step() {}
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
    (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")
    for relative, source in sources.items():
        (crate / relative).write_text(source, encoding="utf-8")
