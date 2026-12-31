//! Shared step-attribute coverage for the differential fixture.
//!
//! Every documented step shape appears once so the compiler's real expansion
//! and the bundle's projection can be compared declaration by declaration.

use rstest_bdd::{Slot, StepArgs as _};
use rstest_bdd_macros::{
    DataTable,
    DataTableRow,
    ScenarioState,
    StepArgs,
    given,
    step_library,
    then,
    when,
};

#[derive(Default, ScenarioState)]
pub struct CartState {
    pub total: Slot<i32>,
}

#[derive(Debug, PartialEq, StepArgs)]
pub struct Transfer {
    pub recipient: String,
    #[step_args(placeholder = "sender")]
    pub from: String,
    pub amount: u64,
}

#[derive(Debug, StepArgs)]
pub struct Money {
    #[step_args(trim, parse_with = number)]
    pub amount: u64,
}

#[derive(Debug, PartialEq, Eq, DataTableRow)]
pub struct Record {
    #[datatable(column = "count", parse_with = number)]
    pub count: u32,
    pub label: String,
}

#[derive(Debug, DataTable)]
pub struct Records(pub Vec<Record>);

#[derive(Debug, DataTable)]
#[datatable(row = "Record", map = into_summary)]
pub struct Summary(pub Vec<Record>);

pub fn number(value: &str) -> Result<u32, std::num::ParseIntError> {
    value.parse()
}

pub fn into_summary(rows: rstest_bdd::Rows<Record>) -> Summary {
    Summary(rows.into_vec())
}

#[given("a message")]
fn message() {}

#[when(expr = "it arrives")]
pub fn arrives(#[from] count: u32) {
    let _ = count;
}

#[then("it is stored")]
async fn stored(#[harness_context] ctx: &mut u32) {
    let _ = ctx;
}

#[given("{sender} transfers {amount:u64} to {recipient}")]
fn capture_reordered_transfer(#[step_args] transfer: Transfer) {
    let _ = transfer;
}

#[given("an amount {amount} is normalized")]
fn capture_normalized(#[step_args] money: Money) {
    let _ = money;
}

#[when("a typed table arrives")]
fn typed_table(#[datatable] rows: rstest_bdd::Rows<Record>) {
    let _ = rows;
}

#[step_library]
pub mod lib_steps {
    use rstest_bdd_macros::given;

    #[given("a library step")]
    fn library_step() {}
}

#[step_library]
pub mod external_steps;

#[test]
fn step_args_shape_is_visible() {
    assert_eq!(Transfer::FIELD_COUNT, 3, "Transfer declares three fields");
}
