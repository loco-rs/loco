//! `finder_test.rb`: the `find_by_<column>` dynamic finders (D575, were `na(R02)`).
//!
//! `Topic.find_by_title(x)` is `Topic::find_by(Topic::title.eq(x), db)`: the column is a typed
//! constant, so a missing column or a bad method name is a compile error, not a `NoMethodError`.

use loco_orm_conformance::ar::assoc::q3::AliasedAccount as Account;
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::models::Dog;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// The recorded `Account` carries the wide `aaaa..` column that no model lists (64 characters on
/// SQLite, cut to 63 by PostgreSQL): added, NULL, under the dialect's own name.
fn recorded(cx: &Cx, found: loco_orm::Result<Option<Account>>) -> serde_json::Value {
    let mut value = loco_orm_conformance::ser::Ser::ser(&found.unwrap());
    let width = if matches!(cx.dialect(), OracleDialect::Sqlite) {
        64
    } else {
        63
    };
    if !value.is_null() {
        value["__record"] = serde_json::Value::from("Account");
        value["attributes"][&"a".repeat(width)] = serde_json::Value::Null;
    }
    value
}

#[tokio::test]
async fn finder__test_find_by_one_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L1667",
        &Topic::find_by(Topic::title.eq("The First Topic"), &tx).await,
    );
    check(
        "L1668",
        &Topic::find_by(Topic::title.eq("The First Topic!"), &tx).await,
    );
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_bang() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let found = Topic::find_by(Topic::title.eq("The First Topic"), &tx)
        .await
        .required();
    check("L1672", &found);
    let missing = Topic::find_by(Topic::title.eq("The First Topic!"), &tx)
        .await
        .required();
    check_err("L1673", &missing);
}

#[tokio::test]
async fn finder__test_find_by_on_attribute_that_is_a_reserved_word() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Dog::new().alias("Dog").create(&tx).await.unwrap();
    check(
        "L1682",
        &Dog::find_by(Dog::alias.eq("Dog"), &tx).await.unwrap(),
    );
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_that_is_an_alias() {
    // `alias_attribute :heading, :title`: the alias is a second constant for the column.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check(
        "L1686",
        &Topic::find_by(Topic::title.eq("The First Topic"), &tx).await,
    );
    check(
        "L1687",
        &Topic::find_by(Topic::title.eq("The First Topic!"), &tx).await,
    );
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_with_conditions() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let found = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50), &tx)
        .await;
    check("L1696", &recorded(&cx, found));
}

#[tokio::test]
async fn finder__test_dynamic_finder_on_one_attribute_with_conditions_returns_same_results_after_caching(
) {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let first = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50), &tx)
        .await;
    let first = recorded(&cx, first);
    let again = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50), &tx)
        .await;
    let again = recorded(&cx, again);
    check("L1737", &(first == again).then_some(again));
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_with_several_options() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let found = Account::query()
        .order_by(Account::id.desc())
        .filter(Account::id.ne(Id::new(3)))
        .find_by(Account::credit_limit.eq(50), &tx)
        .await;
    check("L1741", &recorded(&cx, found));
}

#[tokio::test]
async fn finder__test_find_by_two_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let both = |author| {
        Topic::find_by(
            Cond::all_of([
                Topic::title.eq("The First Topic").into(),
                Topic::author_name.eq(author).into(),
            ]),
            &tx,
        )
    };
    check("L1756", &both("David").await);
    check("L1757", &both("Mary").await);
}

#[tokio::test]
async fn finder__test_find_by_nil_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find_by(Topic::last_read.is_null(), &tx)
        .await
        .unwrap();
    check("L1766", &topic);
    check("L1767", &topic.and_then(|t| t.last_read));
}

#[tokio::test]
async fn finder__test_find_by_nil_and_not_nil_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find_by(
        Cond::all_of([
            Topic::last_read.is_null().into(),
            Topic::author_name.eq("Mary").into(),
        ]),
        &tx,
    )
    .await
    .unwrap();
    check("L1772", &topic.and_then(|t| t.author_name));
}
