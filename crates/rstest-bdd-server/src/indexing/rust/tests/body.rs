//! Step-indexing unit and property tests.

use proptest::prelude::*;
use rstest::rstest;

use super::*;

#[path = "diagnostics.rs"]
mod diagnostics;
#[path = "property.rs"]
mod property;
#[path = "unit.rs"]
mod unit;
