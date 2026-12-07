//! LSP smoke test fixtures, helpers, and assertions.

use super::{stderr, wire};

#[path = "cases.rs"]
mod cases;
#[path = "clearing.rs"]
mod clearing;
#[path = "fixtures.rs"]
mod fixtures;
#[path = "helpers.rs"]
mod helpers;

pub(crate) use std::{
    path::{Path, PathBuf},
    process::ChildStdin,
};

pub(crate) use fixtures::*;
pub(crate) use helpers::*;
pub(crate) use rstest::rstest;
pub(crate) use serde_json::{Value, json};
pub(crate) use wire::{MessageReceiver, did_save, is_non_empty_diagnostics};
