//! Isolated-process heap allocation measurements for the name allocators.
//!
//! A test-only counting global allocator observes allocation events and
//! requested bytes while a single workload runs in a fresh child of this test
//! binary. The child runs one helper test, so no sibling test allocates while
//! the counters are active.

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    hint::black_box,
    process::Command,
    time::Duration,
};

use rstest_bdd_harness::nested_cargo;

use super::{
    alloc_counter::measure_allocations,
    oracle::{
        LegacyOutlineAllocator,
        LegacyScenarioAllocator,
        outline_with_ceiling,
        scenario_with_ceiling,
    },
};

/// Environment variable telling the child helper which scenario to measure.
const CHILD_SCENARIO_ENV: &str = "RSTEST_BDD_NAME_ALLOCATION_CHILD";
/// Output path passed to the isolated measurement child.
const CHILD_OUTPUT_ENV: &str = "RSTEST_BDD_NAME_ALLOCATION_OUT";
/// Wall-clock bound for one isolated measurement child.
const CHILD_TIMEOUT: Duration = Duration::from_secs(60);

/// Report from one isolated allocation measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AllocationReport {
    /// Number of allocation events observed.
    pub(super) count: usize,
    /// Cumulative requested bytes of those events.
    pub(super) bytes: usize,
    /// Checksum of the allocated names so the optimizer cannot elide the work.
    pub(super) checksum: u64,
}

impl AllocationReport {
    /// Render the report as a stable `count,bytes,checksum` token.
    fn render(self) -> String { format!("{},{},{}\n", self.count, self.bytes, self.checksum) }

    /// Parse a rendered report token.
    fn parse(text: &str) -> Self {
        let mut fields = text.trim().split(',');
        let count = fields
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or_default();
        let bytes = fields
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or_default();
        let checksum = fields
            .next()
            .and_then(|value| value.parse().ok())
            .unwrap_or_default();
        Self {
            count,
            bytes,
            checksum,
        }
    }
}

/// Which isolated workload the child helper measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChildWorkload {
    /// Shared scenario allocator on 1,000 identical requests.
    SharedScenario1000,
    /// Shared scenario allocator on 10,000 identical requests.
    SharedScenario10000,
    /// Original scenario allocator on 1,000 identical requests.
    LegacyScenario1000,
    /// Shared outline allocator on 1,000 identical requests.
    SharedOutline1000,
    /// Shared outline allocator on 10,000 identical requests.
    SharedOutline10000,
    /// Original outline allocator on 10,000 identical requests.
    LegacyOutline10000,
}

impl ChildWorkload {
    /// Environment value selecting this workload.
    fn name(self) -> &'static str {
        match self {
            Self::SharedScenario1000 => "shared_scenario_1000",
            Self::SharedScenario10000 => "shared_scenario_10000",
            Self::LegacyScenario1000 => "legacy_scenario_1000",
            Self::SharedOutline1000 => "shared_outline_1000",
            Self::SharedOutline10000 => "shared_outline_10000",
            Self::LegacyOutline10000 => "legacy_outline_10000",
        }
    }

    /// Resolve a child environment value back to its workload.
    fn from_name(name: &str) -> Option<Self> {
        [
            Self::SharedScenario1000,
            Self::SharedScenario10000,
            Self::LegacyScenario1000,
            Self::SharedOutline1000,
            Self::SharedOutline10000,
            Self::LegacyOutline10000,
        ]
        .into_iter()
        .find(|workload| workload.name() == name)
    }

    /// Number of identical requests this workload runs.
    fn requests(self) -> usize {
        match self {
            Self::SharedScenario1000 | Self::LegacyScenario1000 | Self::SharedOutline1000 => 1_000,
            Self::SharedScenario10000 | Self::SharedOutline10000 | Self::LegacyOutline10000 => {
                10_000
            }
        }
    }

    /// Execute the workload inside the counting scope.
    fn run(self) -> AllocationReport {
        let requests = self.requests();
        let (checksum, totals) = measure_allocations(|| {
            let mut hasher = DefaultHasher::new();
            match self {
                Self::SharedScenario1000 | Self::SharedScenario10000 => {
                    let mut allocator = scenario_with_ceiling(20_000);
                    let mut keep = Vec::with_capacity(requests);
                    for _ in 0..requests {
                        let name = black_box(allocator.allocate("same").expect("ceiling is ample"));
                        name.hash(&mut hasher);
                        keep.push(name);
                    }
                    black_box(keep);
                }
                Self::SharedOutline1000 | Self::SharedOutline10000 => {
                    let mut allocator = outline_with_ceiling(20_000);
                    let mut keep = Vec::with_capacity(requests);
                    for _ in 0..requests {
                        let name = black_box(allocator.allocate("same").expect("ceiling is ample"));
                        name.hash(&mut hasher);
                        keep.push(name);
                    }
                    black_box(keep);
                }
                Self::LegacyScenario1000 => {
                    let mut allocator = LegacyScenarioAllocator::default();
                    let mut keep = Vec::with_capacity(requests);
                    for _ in 0..requests {
                        let name = black_box(allocator.allocate("same"));
                        name.hash(&mut hasher);
                        keep.push(name);
                    }
                    black_box(keep);
                }
                Self::LegacyOutline10000 => {
                    let mut allocator = LegacyOutlineAllocator::default();
                    let mut keep = Vec::with_capacity(requests);
                    for _ in 0..requests {
                        let name = black_box(allocator.allocate("same"));
                        name.hash(&mut hasher);
                        keep.push(name);
                    }
                    black_box(keep);
                }
            }
            hasher.finish()
        });
        AllocationReport {
            count: totals.count,
            bytes: totals.bytes,
            checksum,
        }
    }
}

/// Child entry point: runs one workload and writes its report to the path in
/// `RSTEST_BDD_NAME_ALLOCATION_OUT`.
///
/// When the child workload variable is unset the test returns early, so an
/// ordinary libtest run of the suite treats it as a no-op.
#[test]
fn allocation_measurement_child() {
    let Ok(workload_name) = std::env::var(CHILD_SCENARIO_ENV) else {
        return;
    };
    let workload = ChildWorkload::from_name(&workload_name)
        .expect("child environment must name a known workload");
    let report = workload.run();
    let path =
        std::env::var(CHILD_OUTPUT_ENV).expect("child environment must supply the report path");
    std::fs::write(path, report.render()).expect("child report path must be writable");
}

/// Spawn an isolated child to measure one workload.
pub(super) fn measure_in_child(workload: ChildWorkload) -> AllocationReport {
    let Ok(executable) = std::env::current_exe() else {
        panic!("the test binary path should resolve");
    };
    let temp = tempfile::tempdir().expect("child report directory should be writable");
    let report_path = temp.path().join("report.txt");
    let mut command = Command::new(executable);
    command
        .args([
            "--exact",
            "utils::name_allocation::isolated_measurements::allocation_measurement_child",
            "--nocapture",
        ])
        .env(CHILD_SCENARIO_ENV, workload.name())
        .env(CHILD_OUTPUT_ENV, &report_path);
    let Ok(output) = nested_cargo::run_bounded_with_timeout(&mut command, CHILD_TIMEOUT) else {
        panic!("measurement child should start and finish within its bound");
    };
    assert!(
        output.status.success(),
        "measurement child failed: {}",
        String::from_utf8_lossy(&output.stderr),
    );
    let Ok(report) = std::fs::read_to_string(&report_path) else {
        panic!("child must write its allocation report");
    };
    AllocationReport::parse(&report)
}
