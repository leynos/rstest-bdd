"""Rust source spellings that import a step through an alias.

These cases exercise the facade alias, prelude, rebinding and module-path
spellings the checker resolves before deciding whether a source is in scope.
"""

GROUPED_ALIAS_SOURCE = """\
use {rstest_bdd as bdd, rstest_bdd::prelude::*};

#[bdd::given("a step")]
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

RAW_ATTRIBUTE_SOURCE = """\
use rstest_bdd::given;

#[r#given("a step")]
fn a_step() {}
"""

PRELUDE_GROUPED_SELF_ALIAS_SOURCE = """\
use rstest_bdd::prelude::{self as steps};
use steps::given as setup;

#[setup("a step")]
fn a_step() {}
"""

MULTI_PRELUDE_ALIAS_SOURCE = """\
use rstest_bdd::prelude::{given as setup, when as act};

#[setup("a step")]
fn a_step() {}
"""

FACADE_ALIAS_SOURCE = """\
use rstest_bdd as bdd;
use rstest_bdd::prelude::*;

#[bdd::when("a step")]
fn a_step() {}
"""

GROUPED_PRELUDE_MODULE_ALIAS_SOURCE = """\
use rstest_bdd::{prelude as steps};
use steps::given as setup;

#[setup("a step")]
fn a_step() {}
"""

QUALIFIED_REBIND_SOURCE = """\
use rstest_bdd::given as setup;
use self::setup as arrange;

#[arrange("a step")]
fn a_step() {}
"""

RAW_MEMBER_SOURCE = """\
use rstest_bdd::r#given as setup;

#[setup("a step")]
fn a_step() {}
"""

GLOB_REBIND_SOURCE = """\
use rstest_bdd::prelude::*;
use rstest_bdd::Slot;
use given as setup;

#[setup("a step")]
fn a_step() {}
"""

RAW_DESTINATION_SOURCE = """\
use rstest_bdd::given as r#setup;

#[setup("a step")]
fn a_step() {}
"""

RAW_FACADE_DESTINATION_SOURCE = """\
use rstest_bdd as r#bdd;
use rstest_bdd::prelude::*;

#[bdd::given("a step")]
fn a_step() {}
"""

ALIASED_GLOB_SOURCE = """\
use rstest_bdd as bdd;
use bdd::prelude::*;
use given as setup;

#[setup("a step")]
fn a_step() {}
"""

CFG_ATTR_ALIAS_SOURCE = """\
use rstest_bdd::given as setup;

#[cfg_attr(all(), setup("a step"))]
fn a_step() {}
"""

RAW_CRATE_PRELUDE_SOURCE = """\
use r#rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}
"""

PRELUDE_RAW_MEMBER_SOURCE = """\
use rstest_bdd::prelude::r#given as setup;

#[setup("a step")]
fn a_step() {}
"""

NESTED_PRELUDE_ALIAS_SOURCE = """\
use rstest_bdd::{prelude::{self as p}};
use p::given as setup;

#[setup("a step")]
fn a_step() {}
"""

IMPLICIT_PRELUDE_SOURCE = """\
use rstest_bdd::prelude;
use prelude::given as setup;

#[setup("a step")]
fn a_step() {}
"""

IMPLICIT_PRELUDE_ROOT_SOURCE = """\
use rstest_bdd::prelude;
use prelude::given as setup;

fn helper() {
    rstest_bdd::helper();
}

#[setup("a step")]
fn a_step() {}
"""

GROUPED_SELF_STEP_ALIAS_SOURCE = """\
use rstest_bdd::prelude::*;
use self::{scenario as check};

#[check("a step")]
fn a_step() {}
"""

SUPER_CHAIN_ALIAS_SOURCE = """\
use rstest_bdd::given;

mod inner {
    mod deeper {
        use super::super::given as arrange;

        #[arrange("a step")]
        fn a_step() {}
    }
}
"""

UNICODE_ALIAS_SOURCE = """\
use rstest_bdd::given as préparer;

#[préparer("a step")]
fn a_step() {}
"""

PRELUDE_SELF_SOURCE = """\
use rstest_bdd::prelude::{self};
use prelude::scenarios as cases;
use rstest_bdd::Slot;

cases!("a scenario", fn a_step() {});
"""

UNICODE_CFG_ATTR_SOURCE = """\
use rstest_bdd::prelude::given as préparer;
use rstest_bdd::Slot;

#[cfg_attr(test, préparer("a step"))]
fn a_step() {}
"""

NAMED_MODULE_ALIAS_SOURCE = """\
mod steps {
    pub use rstest_bdd::prelude::given as setup;
}

use steps::setup as arrange;

#[arrange("an empty basket")]
fn empty_basket() {
    let _: Option<rstest_bdd::Slot<u8>> = None;
}
"""

COMBINING_ALIAS_SOURCE = """\
use rstest_bdd::prelude::given as step\u0301;
use step\u0301 as arrange;
use rstest_bdd::Slot;

#[arrange("a step")]
fn a_step() {}
"""

COMBINING_ONLY_ALIAS_SOURCE = """\
use rstest_bdd::prelude::given as x\u0301;
use x\u0301 as arrange;
use rstest_bdd::Slot;

#[arrange("a step")]
fn a_step() {}
"""

LOCAL_FACADE_MODULE_SOURCE = """\
use crate::support::rstest_bdd as helper;
use rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}
"""

UNICODE_FACADE_ALIAS_SOURCE = """\
use rstest_bdd as bddé;
use bddé::prelude::*;
use given as setup;

#[setup("a step")]
fn a_step() {}
"""

BRACED_USE_ALIAS_SOURCE = """\
use{rstest_bdd as bdd};
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

ABSOLUTE_GROUP_ALIAS_SOURCE = """\
use ::{rstest_bdd as bdd};
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

NESTED_GROUP_ALIAS_SOURCE = """\
use support::{Thing, rstest_bdd as helper};
use rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}

fn _uses_helper(_: Thing) {}
"""

OUTER_GROUP_ALIAS_SOURCE = """\
use {support::{Thing, rstest_bdd as helper}};
use rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}

fn _uses_helper(_: Thing) {}
"""
