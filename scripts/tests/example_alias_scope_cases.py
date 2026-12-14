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
