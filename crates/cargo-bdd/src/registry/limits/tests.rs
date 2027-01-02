//! Pins the production limits and their derivation rule.
//!
//! Every constant is a power of two above the measured representative inputs,
//! and the defaults are exactly those constants. A mutation that changes a
//! constant (for example turning a multiplication into addition) or mismatches
//! a default field is rejected here.

use super::{RECORD_BYTES, REGISTRY_BYTES, REGISTRY_ENTRIES, RegistryLimits, STREAM_BYTES};

/// The measured `cargo metadata` stdout size on this workspace, in bytes.
const MEASURED_METADATA_BYTES: usize = 1_626_494;

/// The largest measured metadata package record, in bytes.
const MEASURED_PACKAGE_RECORD_BYTES: usize = 51_713;

#[test]
fn production_limits_are_the_documented_powers_of_two() {
    assert_eq!(STREAM_BYTES, 8 * 1024 * 1024, "the per-stream cap is 8 MiB");
    assert_eq!(RECORD_BYTES, 256 * 1024, "the per-record cap is 256 KiB");
    assert_eq!(
        REGISTRY_BYTES,
        64 * 1024 * 1024,
        "the aggregate byte budget is 64 MiB",
    );
    assert_eq!(
        REGISTRY_ENTRIES, 65_536,
        "the aggregate entry budget is 65,536 per collection",
    );
    for bound in [STREAM_BYTES, RECORD_BYTES, REGISTRY_BYTES, REGISTRY_ENTRIES] {
        assert!(
            bound.is_power_of_two(),
            "every limit is a power of two: {bound}",
        );
    }
}

// Compile-time checks: each limit is fixed, so the derivation holds only if
// these constants still do.
const STREAM_CARRIES_FOUR_TIMES_MEASURED_METADATA: bool =
    STREAM_BYTES >= 4 * MEASURED_METADATA_BYTES;
const RECORD_CARRIES_FOUR_TIMES_MEASURED_PACKAGE: bool =
    RECORD_BYTES >= 4 * MEASURED_PACKAGE_RECORD_BYTES;
const REGISTRY_HOLDS_A_MAXIMUM_DUMP: bool = REGISTRY_BYTES >= STREAM_BYTES;

const _: () = assert!(
    STREAM_CARRIES_FOUR_TIMES_MEASURED_METADATA,
    "the stream cap carries four times the measured metadata stdout",
);
const _: () = assert!(
    RECORD_CARRIES_FOUR_TIMES_MEASURED_PACKAGE,
    "the record cap carries four times the largest measured package record",
);
const _: () = assert!(
    REGISTRY_HOLDS_A_MAXIMUM_DUMP,
    "the aggregate byte budget holds at least one maximum-size dump",
);

#[test]
fn defaults_are_exactly_the_named_constants() {
    let defaults = RegistryLimits::DEFAULT;
    assert_eq!(
        defaults.stream_bytes, STREAM_BYTES,
        "the default stream cap is the named constant",
    );
    assert_eq!(
        defaults.record_bytes, RECORD_BYTES,
        "the default record cap is the named constant",
    );
    assert_eq!(
        defaults.registry_bytes, REGISTRY_BYTES,
        "the default aggregate byte budget is the named constant",
    );
    assert_eq!(
        defaults.registry_entries, REGISTRY_ENTRIES,
        "the default aggregate entry budget is the named constant",
    );
}
