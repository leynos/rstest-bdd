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
        mixed_requests,
        outline_with_ceiling,
        scenario_with_ceiling,
        typical_requests,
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

/// Failure to parse a rendered `count,bytes,checksum` report token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AllocationReportParseError;

impl AllocationReport {
    /// Render the report as a stable `count,bytes,checksum` token.
    fn render(self) -> String { format!("{},{},{}\n", self.count, self.bytes, self.checksum) }

    /// Parse a rendered report token, rejecting malformed fields and extra
    /// fields so a broken reporting protocol cannot pass as evidence.
    fn parse(text: &str) -> Result<Self, AllocationReportParseError> {
        let mut fields = text.trim().split(',');
        let count = parse_report_number(fields.next())?;
        let bytes = parse_report_number(fields.next())?;
        let checksum = parse_report_number(fields.next())?;
        if fields.next().is_some() {
            return Err(AllocationReportParseError);
        }
        Ok(Self {
            count,
            bytes,
            checksum,
        })
    }
}

/// Parse one numeric report field, rejecting absent or malformed values.
fn parse_report_number<T>(field: Option<&str>) -> Result<T, AllocationReportParseError>
where
    T: std::str::FromStr,
{
    field
        .ok_or(AllocationReportParseError)?
        .parse()
        .map_err(|_| AllocationReportParseError)
}

/// The four allocator implementations an isolated workload can drive.
enum MeasuredAllocator {
    /// Shared scenario allocator.
    SharedScenario(super::ScenarioNameAllocator),
    /// Shared outline allocator.
    SharedOutline(super::OutlineRowNameAllocator),
    /// Original scenario allocator.
    LegacyScenario(LegacyScenarioAllocator),
    /// Original outline allocator.
    LegacyOutline(LegacyOutlineAllocator),
}

impl MeasuredAllocator {
    /// Build the allocator selected by `workload`.
    fn for_workload(workload: ChildWorkload) -> Self {
        if workload.is_legacy() {
            if workload.is_outline() {
                Self::LegacyOutline(LegacyOutlineAllocator::default())
            } else {
                Self::LegacyScenario(LegacyScenarioAllocator::default())
            }
        } else if workload.is_outline() {
            Self::SharedOutline(outline_with_ceiling(20_000))
        } else {
            Self::SharedScenario(scenario_with_ceiling(20_000))
        }
    }

    /// Allocate one name, panicking only when the bounded ceiling is reached.
    fn allocate(&mut self, raw: &str) -> String {
        match self {
            Self::SharedScenario(inner) => {
                let Ok(name) = inner.allocate(raw) else {
                    panic!("ceiling is ample for the measurement workloads");
                };
                name
            }
            Self::SharedOutline(inner) => {
                let Ok(name) = inner.allocate(raw) else {
                    panic!("ceiling is ample for the measurement workloads");
                };
                name
            }
            Self::LegacyScenario(inner) => inner.allocate(raw),
            Self::LegacyOutline(inner) => inner.allocate(raw),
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
    /// Original scenario allocator on 10,000 identical requests.
    LegacyScenario10000,
    /// Shared outline allocator on 1,000 identical requests.
    SharedOutline1000,
    /// Shared outline allocator on 10,000 identical requests.
    SharedOutline10000,
    /// Original outline allocator on 1,000 identical requests.
    LegacyOutline1000,
    /// Original outline allocator on 10,000 identical requests.
    LegacyOutline10000,
    /// Shared scenario allocator on the mixed literal/typical request stream.
    SharedScenarioMixed,
    /// Original scenario allocator on the mixed literal/typical request stream.
    LegacyScenarioMixed,
    /// Shared outline allocator on the mixed literal/typical request stream.
    SharedOutlineMixed,
    /// Original outline allocator on the mixed literal/typical request stream.
    LegacyOutlineMixed,
    /// Shared scenario allocator on typical feature bases requested twice.
    SharedScenarioTypical,
    /// Original scenario allocator on typical feature bases requested twice.
    LegacyScenarioTypical,
    /// Shared outline allocator on typical feature bases requested twice.
    SharedOutlineTypical,
    /// Original outline allocator on typical feature bases requested twice.
    LegacyOutlineTypical,
}

impl ChildWorkload {
    /// Environment value selecting this workload.
    fn name(self) -> &'static str {
        match self {
            Self::SharedScenario1000 => "shared_scenario_1000",
            Self::SharedScenario10000 => "shared_scenario_10000",
            Self::LegacyScenario1000 => "legacy_scenario_1000",
            Self::LegacyScenario10000 => "legacy_scenario_10000",
            Self::SharedOutline1000 => "shared_outline_1000",
            Self::SharedOutline10000 => "shared_outline_10000",
            Self::LegacyOutline1000 => "legacy_outline_1000",
            Self::LegacyOutline10000 => "legacy_outline_10000",
            Self::SharedScenarioMixed => "shared_scenario_mixed",
            Self::LegacyScenarioMixed => "legacy_scenario_mixed",
            Self::SharedOutlineMixed => "shared_outline_mixed",
            Self::LegacyOutlineMixed => "legacy_outline_mixed",
            Self::SharedScenarioTypical => "shared_scenario_typical",
            Self::LegacyScenarioTypical => "legacy_scenario_typical",
            Self::SharedOutlineTypical => "shared_outline_typical",
            Self::LegacyOutlineTypical => "legacy_outline_typical",
        }
    }

    /// Resolve a child environment value back to its workload.
    fn from_name(name: &str) -> Option<Self> {
        [
            Self::SharedScenario1000,
            Self::SharedScenario10000,
            Self::LegacyScenario1000,
            Self::LegacyScenario10000,
            Self::SharedOutline1000,
            Self::SharedOutline10000,
            Self::LegacyOutline1000,
            Self::LegacyOutline10000,
            Self::SharedScenarioMixed,
            Self::LegacyScenarioMixed,
            Self::SharedOutlineMixed,
            Self::LegacyOutlineMixed,
            Self::SharedScenarioTypical,
            Self::LegacyScenarioTypical,
            Self::SharedOutlineTypical,
            Self::LegacyOutlineTypical,
        ]
        .into_iter()
        .find(|workload| workload.name() == name)
    }

    /// Whether this workload uses the outline policy.
    fn is_outline(self) -> bool { self.name().contains("_outline_") }

    /// Whether this workload uses the original allocator.
    fn is_legacy(self) -> bool { self.name().starts_with("legacy_") }

    /// Number of identical requests for the identical-name workloads.
    fn requests(self) -> usize {
        match self {
            Self::SharedScenario1000
            | Self::LegacyScenario1000
            | Self::SharedOutline1000
            | Self::LegacyOutline1000 => 1_000,
            Self::SharedScenario10000
            | Self::LegacyScenario10000
            | Self::SharedOutline10000
            | Self::LegacyOutline10000 => 10_000,
            _ => 0,
        }
    }

    /// Build the request list for this workload.
    fn request_list(self) -> Vec<String> {
        let requests = self.requests();
        if requests > 0 {
            return std::iter::repeat_n("same".to_owned(), requests).collect();
        }
        if matches!(
            self,
            Self::SharedScenarioTypical
                | Self::LegacyScenarioTypical
                | Self::SharedOutlineTypical
                | Self::LegacyOutlineTypical
        ) {
            return typical_requests();
        }
        let initial = if self.is_outline() { 2 } else { 1 };
        mixed_requests(initial)
    }

    /// Execute the workload inside the counting scope.
    fn run(self) -> AllocationReport {
        let requests = self.request_list();
        let (checksum, totals) = measure_allocations(|| {
            let mut hasher = DefaultHasher::new();
            {
                let mut allocator = MeasuredAllocator::for_workload(self);
                let mut keep = Vec::with_capacity(requests.len());
                for raw in &requests {
                    let name = black_box(allocator.allocate(raw));
                    name.hash(&mut hasher);
                    keep.push(name);
                }
                black_box(keep);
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
///
/// The child is this test binary restricted to `allocation_measurement_child`
/// through `--exact`, with the workload and report path supplied through
/// environment variables so the parent process's counters stay idle.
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
    AllocationReport::parse(&report).expect("child must write a well-formed report")
}

#[cfg(test)]
mod report_parsing_tests {
    //! Parsing tests for the isolated measurement report token.

    use super::{AllocationReport, AllocationReportParseError};

    #[test]
    fn valid_report_round_trips() {
        let report = AllocationReport {
            count: 12,
            bytes: 3456,
            checksum: 78,
        };
        let parsed = AllocationReport::parse(&report.render());
        assert_eq!(
            parsed,
            Ok(report),
            "a rendered report must parse back to the same values",
        );
    }

    #[test]
    fn malformed_reports_are_rejected() {
        let cases = ["1,2,invalid", "1,2", "1,2,3,4", "", "1,x,3", "a,2,3"];
        for text in cases {
            assert_eq!(
                AllocationReport::parse(text),
                Err(AllocationReportParseError),
                "malformed report `{text}` must be rejected",
            );
        }
    }
}
