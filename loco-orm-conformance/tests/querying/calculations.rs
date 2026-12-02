//! `calculations_test.rb`.

use loco_orm_conformance::models::Account;
use loco_orm_conformance::prelude::*;

/// `fixtures :companies, :accounts, ...` (`calculations_test.rb:32`).
const FIXTURES: &[&str] = &[
    "companies",
    "accounts",
    "authors",
    "author_addresses",
    "topics",
    "speedometers",
    "minivans",
    "books",
    "posts",
    "comments",
    "cpk_books",
    "cpk_orders",
];

#[tokio::test]
async fn calculations__test_should_sum_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails: Account.where("firm_id = 6").sum(:credit_limit). loco-orm has no raw
    // SQL condition, so the statement differs (`= ?` vs `(firm_id = 6)`): value only.
    let q = Account::filter(Account::firm_id.eq(6)).select(sum(Account::credit_limit));
    let sum = q.all(&tx).await.map(|v| v.into_iter().next().flatten());
    check("L496", &sum);
}

#[tokio::test]
async fn calculations__test_should_count_manual_with_count_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().count(&tx)).await;
    check("L687", &n);
    check_sql("L687", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_column_parameter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(count_of(Account::firm_id));
    let (n, sql) = capture(q.all(&tx)).await;
    let n = n.map(|v| v.into_iter().next());
    check("L703", &n);
    check_sql("L703", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_and_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query()
        .select(Account::credit_limit)
        .distinct()
        .order_by(Account::credit_limit.asc());
    let (limits, sql) = capture(q.all(&tx)).await;
    check("L997", &limits);
    check_sql("L997", &sql);
}
