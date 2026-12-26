//! `calculations_test.rb`: rows left `na` whose behaviour a typed query still has.

use loco_orm::sql::{count, sum};
use loco_orm_conformance::ar::assoc;
use loco_orm_conformance::models::Account;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

/// `calculations_test.rb:695`: "Only MySQL supports COUNT with multiple columns"; Rails skips it
/// on SQLite and PostgreSQL, so the port has nothing to ask (the recorded trace is `skip`).
#[tokio::test]
async fn calculations__test_count_selected_arel_attributes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Account::query()
        .select((Account::id, Account::firm_id))
        .distinct()
        .count()
        .on(&tx)
        .await;
    check("L698", &rows);
}

/// `Account.count { |account| account.credit_limit.modulo(10).zero? }`: Rails loads the
/// records and counts the block, so the port loads them and counts in Rust.
#[tokio::test]
async fn calculations__test_count_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The generated `Account` has a 64-character column SQLite lacks; read the one it uses.
    let limits = Account::query()
        .select(Account::credit_limit)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let n = limits
        .iter()
        .filter(|c| c.is_some_and(|c| c % 10 == 0))
        .count();
    check("L785", &n);
}

/// `relation.sum { .. }` on a loaded relation reads the rows in hand: no statement, and the block runs.
#[tokio::test]
async fn calculations__test_sum_uses_enumerable_version_when_block_is_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let relation = assoc::Client::query().load().on(&tx).await.unwrap();
    let mut block_called = false;
    let (total, sql) = capture(async {
        relation
            .records()
            .iter()
            .map(|_| {
                block_called = true;
                0
            })
            .sum::<i64>()
    })
    .await;
    check("L1499", &sql.statements.len());
    check("L1499/0:assert_equal", &total);
    check("L1502", &block_called);
}

/// `some_companies = companies(:rails_core).companies.order(:id)` summed through Enumerable
/// (`sum(&:id)`, `sum(10, &:id)`, `sum("companies: ", &:name)`). The `[1, 2, 3].sum` line and the
/// `TypeError` of `sum(&:name)` are Ruby arithmetic with no counterpart: a `String` is not an
/// `i64` at compile time.
#[tokio::test]
async fn calculations__test_should_not_overshadow_enumerable_sum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked(
        "L604",
        &["assert_equal"],
        "`[1, 2, 3].sum(&:abs)` is Ruby's own `Array#sum`, no relation",
    );
    let core = assoc::Company::query().find(6).on(&tx).await.unwrap();
    let some = core
        .related(assoc::Company::companies)
        .order(assoc::Company::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: i64 = some.iter().map(|c| *c.id.get()).sum();
    check("L605", &ids);
    check("L606", &(10 + ids));
    unchecked(
        "L607",
        &["assert_raises"],
        "the sum of a `String` column is a compile error: `i64: Sum<String>` does not hold",
    );
    let names = some.iter().fold("companies: ".to_owned(), |acc, c| {
        acc + c.name.as_deref().unwrap_or("")
    });
    check("L610", &names);
}
