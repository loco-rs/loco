//! `base_test.rb` rows recheck (D2629): what a Rust model can observe of the Rails tests that are about class machinery.
use loco_orm::{Composed, NewRow};
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// `composed_of :salary, class_name: "DeveloperSalary", mapping: [%w(salary amount)]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DeveloperSalary {
    amount: i32,
}

impl Composed<Developer> for DeveloperSalary {
    fn matches(&self) -> Cond<Developer> {
        Developer::salary.eq(self.amount)
    }
    fn blank() -> Cond<Developer> {
        Developer::salary.is_null()
    }
    fn compose(row: &Developer) -> Option<Self> {
        row.salary.map(|amount| Self { amount })
    }
    fn aggregate() -> loco_orm::AggregateInfo {
        loco_orm::AggregateInfo::new::<Developer, Self>("salary").map(Developer::salary, "amount")
    }
}

/// `assert_kind_of DeveloperSalary, value`.
fn kind(value: Option<DeveloperSalary>) -> Value {
    value.map_or(
        Value::Null,
        |_| json!({ "__class": "BasicsTest::DeveloperSalary" }),
    )
}

/// `dev.dup`: a copy of a record starts from its values, the aggregate over `salary` included, and has a value of its own.
#[tokio::test]
async fn base__test_dup_with_aggregate_of_same_name_as_attribute() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let dev = Developer::find(1).on(&tx).await.unwrap();
    let of_dev = DeveloperSalary::compose(&dev);
    check("L1014", &kind(of_dev));
    let dup = Developer::new_from(&dev);
    let held = dup.clone().unsaved(&tx).await;
    check_held("L1017", &["assert_nothing_raised"], held.is_ok());
    // A value object is composed of a record, and a copy that is not stored is none: `dup.salary` is not checked as a
    // read of the aggregate, only made of the column the copy holds.
    let of_dup = dup
        .attribute(Developer::salary)
        .map(|amount| DeveloperSalary { amount });
    check("L1018", &kind(of_dup));
    check(
        "L1019",
        &of_dup.filter(|_| of_dev == of_dup).map(|s| s.amount),
    );
    check(
        "L1020",
        &!held.is_ok_and(|new| new.primary_key_values_present()),
    );
    // The copy holds the amount it was given, whatever happens to the value object afterwards.
    let mut salary = DeveloperSalary { amount: 42 };
    let dup = dup.set(Developer::salary, salary.amount);
    salary.amount = 1;
    let held_amount = dup.attribute(Developer::salary);
    check("L1026", &held_amount.filter(|a| *a != salary.amount));
    let saved = dup.create().on(&tx).await;
    check("L1028", &saved.is_ok());
    let saved = saved.unwrap();
    check("L1029", &Developer::find(saved.id).on(&tx).await.is_ok());
    check_held("L1030", &["refute_equal"], saved.id != dev.id);
}
