//! Shared helper declarations for the Glancer differential fixture.
//!
//! The feature files and helper functions live here so the integration
//! tests, and the editor queries, resolve the same written declarations.

/// Parse a decimal count from a data-table cell or step placeholder.
pub fn number(value: &str) -> Result<u32, std::num::ParseIntError> {
    value.parse()
}

/// Parse a decimal count for a step argument.
pub fn parse_count(value: &str) -> Result<u32, std::num::ParseIntError> {
    value.parse()
}
