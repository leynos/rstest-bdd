//! Tests for the scenario and outline-row namespace adapters.
//!
//! Each adapter's base rule, initial suffix, namespace separation, and
//! requested suffix ceiling is checked directly through the production
//! adapters.

use super::{
    NameAllocationError,
    oracle::{OUTLINE, SCENARIO, outline_with_ceiling, scenario_with_ceiling},
};

#[test]
fn scenario_adapter_keeps_base_and_uses_suffix_one() {
    let mut allocator = scenario_with_ceiling(8);
    let first = allocator.allocate("billing_pay").expect("base is free");
    let second = allocator
        .allocate("billing_pay")
        .expect("suffix one is free");
    assert_eq!(first, "billing_pay", "the first name keeps its base");
    assert_eq!(
        second, "billing_pay_1",
        "the scenario adapter starts suffixes at one",
    );
}

#[test]
fn outline_adapter_trims_keyword_underscore_and_uses_suffix_two() {
    let mut allocator = outline_with_ceiling(8);
    let first = allocator.allocate("type_").expect("keyword label is free");
    let second = allocator.allocate("type_").expect("suffix two is free");
    assert_eq!(first, "type_", "the keyword label keeps its underscore");
    assert_eq!(
        second, "type_2",
        "the outline adapter starts suffixes at two without doubling underscores",
    );
}

#[test]
fn namespaces_stay_separate_between_adapters() {
    let mut scenarios = scenario_with_ceiling(8);
    let mut rows = outline_with_ceiling(8);
    let scenario_name = scenarios.allocate("same").expect("scenario base is free");
    let row_name = rows.allocate("same").expect("row base is free");
    assert_eq!(scenario_name, "same", "scenario namespace is empty");
    assert_eq!(
        row_name, "same",
        "the row namespace must not see scenario allocations",
    );
}

#[test]
fn with_max_suffix_uses_the_requested_ceiling() {
    for policy in [SCENARIO, OUTLINE] {
        let max_suffix = policy.initial + 1;
        let mut allocator = policy.adapter(max_suffix);
        assert_eq!(
            allocator.allocate("same"),
            Ok("same".to_owned()),
            "{}: first allocation returns the base",
            policy.name,
        );
        assert_eq!(
            allocator.allocate("same"),
            Ok(format!("same_{}", policy.initial)),
            "{}: the first suffix in the bounded range is free",
            policy.name,
        );
        assert_eq!(
            allocator.allocate("same"),
            Ok(format!("same_{max_suffix}")),
            "{}: the ceiling suffix is still eligible",
            policy.name,
        );
        // A `Default::default()` substitution would use `usize::MAX` and
        // succeed here instead of reporting exhaustion at the requested bound.
        assert_eq!(
            allocator.allocate("same"),
            Err(NameAllocationError::Exhausted {
                stem: "same".to_owned(),
                last_suffix: max_suffix,
            }),
            "{}: the requested ceiling must bound the suffix search",
            policy.name,
        );
    }
}
