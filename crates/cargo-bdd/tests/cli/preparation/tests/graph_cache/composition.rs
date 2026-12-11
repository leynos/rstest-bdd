//! Composition of the admission key from its parts.
//!
//! Escaping is what makes the composition injective: a separator inside one
//! value must not forge the boundary before another. The properties here
//! exercise that with generated values rather than named examples.

use proptest::prelude::*;

use super::super::record::{KeyParts, compose_key};

/// Compose a key for a fixed host, so a property case reads as its parts.
fn composed(
    inputs: &str,
    target: &str,
    environment: &str,
    toolchain: &str,
    specifications: &str,
) -> String {
    compose_key(KeyParts {
        inputs,
        target,
        host: "linux/x86_64/gnu",
        environment,
        toolchain,
        specifications,
    })
}

/// Compose a key for a fixed environment, varying the target and host.
fn composed_with(inputs: &str, target: &str, host: &str) -> String {
    compose_key(KeyParts {
        inputs,
        target,
        host,
        environment: "env",
        toolchain: "toolchain",
        specifications: "specs",
    })
}

#[test]
fn a_separator_in_one_field_cannot_forge_another_field() {
    // Without escaping, the host field can be forged by a target that ends
    // in the host separator: these two distinct pairs both compose to
    // `|target=a|host=y|host=z|`. A single-field property cannot expose this,
    // so the collision is pinned by varying two fields together.
    let forged = composed_with("inputs", "a|host=y", "z");
    let genuine = composed_with("inputs", "a", "y|host=z");

    assert_ne!(
        forged, genuine,
        "escaping must keep a separator inside one value from forging another field"
    );
}

proptest! {
    /// Distinct source digests must never compose the same key.
    #[test]
    fn distinct_source_digests_never_share_a_key(
        first in "[0-9a-f]{0,16}",
        second in "[0-9a-f]{0,16}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed(&first, "host", "env", "toolchain", "specs"),
            composed(&second, "host", "env", "toolchain", "specs")
        );
    }

    /// A separator in a value must not be able to forge another value's key.
    #[test]
    fn distinct_target_selections_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", &first, "env", "toolchain", "specs"),
            composed("inputs", &second, "env", "toolchain", "specs")
        );
    }

    /// Distinct toolchain identities must never compose the same key.
    #[test]
    fn distinct_toolchains_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", "host", "env", &first, "specs"),
            composed("inputs", "host", "env", &second, "specs")
        );
    }

    /// Distinct specification hashes must never compose the same key.
    #[test]
    fn distinct_specifications_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", "host", "env", "toolchain", &first),
            composed("inputs", "host", "env", "toolchain", &second)
        );
    }

    /// A named specification must always change the key.
    #[test]
    fn a_specification_always_changes_the_key(specification in ".{1,32}") {
        prop_assert_ne!(
            composed("inputs", "host", "env", "toolchain", ""),
            composed("inputs", "host", "env", "toolchain", &specification)
        );
    }

    /// Distinct build environments must never compose the same key.
    #[test]
    fn distinct_environments_never_share_a_key(
        first in ".{0,32}",
        second in ".{0,32}",
    ) {
        prop_assume!(first != second);
        prop_assert_ne!(
            composed("inputs", "host", &first, "toolchain", "specs"),
            composed("inputs", "host", &second, "toolchain", "specs")
        );
    }
}
