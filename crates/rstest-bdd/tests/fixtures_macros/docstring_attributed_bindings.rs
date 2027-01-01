//! Compile-time fixture validating owned and decoded `#[docstring]` bindings.
//!
//! The scenario parses one feature with two docstrings: one bound as an owned
//! `DocString`, and one decoded into a non-Serde foreign type (`BTreeMap`) by
//! a caller-provided fallible decoder resolved through an alias. A successful compile proves the
//! macro accepts non-`String` targets and decoders in caller scope without requiring
//! Serde; runtime behaviour is covered by `tests/docstring_attributed.rs`.
use std::{collections::BTreeMap, convert::Infallible};

// The decoder path is resolved in caller scope, so a consumer alias works.
use decode as custom_decoder;
use rstest_bdd::DocString;
use rstest_bdd_macros::{given, scenario};

mod decode {
    //! Caller-owned decoder for the compile-time attributed-binding fixture.

    use super::{BTreeMap, Infallible};

    pub fn pairs(
        value: rstest_bdd::DocStringRef<'_>,
    ) -> Result<BTreeMap<String, String>, Infallible> {
        Ok(value
            .content()
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, val)| (key.to_owned(), val.to_owned()))
            .collect())
    }
}

#[given("a docstring is owned")]
fn docstring_is_owned(#[docstring] document: DocString) { let _ = document; }

#[given("a docstring is decoded")]
fn docstring_is_decoded(
    #[docstring(with = custom_decoder::pairs)] pairs: BTreeMap<String, String>,
) {
    let _ = pairs;
}

#[scenario(path = "docstring_attributed_bindings.feature")]
fn docstring_attributed_bindings() {}

const _: &str = include_str!("docstring_attributed_bindings.feature");

fn main() {}
