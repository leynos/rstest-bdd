"""Alias cases that classify a spelling as in or out of source scope."""

MIXED_NESTED_ROOT_ALIAS_SOURCE = """\
use {support::{Thing, rstest_bdd as helper}, rstest_bdd as bdd};
use rstest_bdd::prelude::*;

#[bdd::given("a step")]
fn a_step() {}

fn _uses(_: Thing) {}
"""

TAB_SEPARATED_ALIAS_SOURCE = """\
use rstest_bdd as\tbdd;
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

GROUPED_TAB_SEPARATED_ALIAS_SOURCE = """\
use {rstest_bdd as\tbdd};
use bdd::given as setup;

#[setup("a step")]
fn a_step() {}
"""

PRELUDE_MODULE_ALIAS_GLOB_SOURCE = """\
use rstest_bdd::prelude as p;
use p::*;
use given as setup;
use rstest_bdd::Slot;

#[setup("a step")]
fn a_step() {}
"""

GROUPED_PRELUDE_ALIAS_SOURCE = """\
use rstest_bdd::{prelude as p, prelude as q};
use p::given as setup;
use rstest_bdd::Slot;

#[setup("a step")]
fn a_step() {}
"""

CURRENT_CRATE_ALIAS_SOURCE = """\
extern crate self as local;
use rstest_bdd::prelude::*;

#[given("a step")]
fn a_step() {}
"""

CHAINED_PRELUDE_ALIAS_SOURCE = """\
use rstest_bdd::prelude as p;
use p as q;
use q::*;
use given as setup;
use rstest_bdd::Slot;

#[setup("a step")]
fn a_step() {}
"""
