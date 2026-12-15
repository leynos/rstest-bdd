//! Argument-preparation test cases and supporting modules.

#[path = "bindings.rs"]
mod bindings;
#[path = "helpers.rs"]
mod helpers;
#[path = "prop_tests.rs"]
mod prop_tests;

use helpers::{
    PlaceholderPattern,
    bind_args,
    bind_fixture_args,
    build_arguments,
    build_bindings,
    generate_step_parse_for_single_arg,
    generate_step_parse_with_hint,
    parse_declared_args,
    sample_meta,
};
use quote::{format_ident, quote};
use rstest::rstest;
use syn::parse_quote;

use super::*;
use crate::codegen::wrapper::args::Arg;

#[path = "fixture_declarations.rs"]
mod fixture_declarations;
#[path = "preparation.rs"]
mod preparation;
#[path = "step_parsing.rs"]
mod step_parsing;
