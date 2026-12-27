//! `finder_test.rb`: the `find_by_<column>` dynamic finders (D575, were `na(R02)`).
//!
//! `Topic.find_by_title(x)` is `Topic::find_by(Topic::title.eq(x), db)`: the column is a typed
//! constant, so a missing column or a bad method name is a compile error, not a `NoMethodError`.

use loco_orm_conformance::ar::assoc::q3::AliasedAccount as Account;
use loco_orm_conformance::ar::assoc::q3::AliasedTopic;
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
        &Topic::find_by(Topic::title.eq("The First Topic"))
            .on(&tx)
            .await,
    );
    check(
        "L1668",
        &Topic::find_by(Topic::title.eq("The First Topic!"))
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_bang() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let found = Topic::find_by(Topic::title.eq("The First Topic"))
        .on(&tx)
        .await
        .required();
    check("L1672", &found);
    let missing = Topic::find_by(Topic::title.eq("The First Topic!"))
        .on(&tx)
        .await
        .required();
    check_err("L1673", &missing);
    let message = missing.unwrap_err().to_string();
    check("L1673/1:assert", &message.contains("Couldn't find Topic"));
}

#[tokio::test]
async fn finder__test_find_by_on_attribute_that_is_a_reserved_word() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Dog::new()
        .set(Dog::alias, "Dog")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1682",
        &Dog::find_by(Dog::alias.eq("Dog")).on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_that_is_an_alias() {
    // `alias_attribute :heading, :title`: the alias is a second constant for the column.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `AliasedTopic` has the aliased column only: the whole record is read by the id it found.
    let found = AliasedTopic::find_by(AliasedTopic::heading.eq("The First Topic"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let id = Id::new(found.id.into_inner());
    check("L1686", &Topic::find(id).on(&tx).await);
    let missing = AliasedTopic::find_by(AliasedTopic::heading.eq("The First Topic!"))
        .on(&tx)
        .await;
    check("L1687", &missing);
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_with_conditions() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let found = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50))
        .on(&tx)
        .await;
    check("L1696", &recorded(&cx, found));
}

#[tokio::test]
async fn finder__test_dynamic_finder_on_one_attribute_with_conditions_returns_same_results_after_caching(
) {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let first = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50))
        .on(&tx)
        .await;
    let first = recorded(&cx, first);
    let again = Account::filter(Account::firm_id.eq(6))
        .find_by(Account::credit_limit.eq(50))
        .on(&tx)
        .await;
    let again = recorded(&cx, again);
    check("L1737", &(first == again).then_some(again));
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_with_several_options() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let found = Account::query()
        .order(Account::id.desc())
        .filter(Account::id.ne(Id::new(3)))
        .find_by(Account::credit_limit.eq(50))
        .on(&tx)
        .await;
    check("L1741", &recorded(&cx, found));
}

#[tokio::test]
async fn finder__test_find_by_two_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let both = |author| {
        Topic::find_by(Cond::all_of([
            Topic::title.eq("The First Topic"),
            Topic::author_name.eq(author),
        ]))
        .on(&tx)
    };
    check("L1756", &both("David").await);
    check("L1757", &both("Mary").await);
}

#[tokio::test]
async fn finder__test_find_by_nil_attribute() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find_by(Topic::last_read.is_null())
        .on(&tx)
        .await
        .unwrap();
    // Rails asserts only that some row matched (`refute_nil`); which row a LIMIT 1 without
    // ORDER BY returns depends on scan order, so the row itself is not compared.
    loco_orm_conformance::oracle::check_passes("L1766", topic.is_some());
    check("L1767", &topic.and_then(|t| t.last_read));
}

#[tokio::test]
async fn finder__test_find_by_nil_and_not_nil_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find_by(Cond::all_of([
        Topic::last_read.is_null(),
        Topic::author_name.eq("Mary"),
    ]))
    .on(&tx)
    .await
    .unwrap();
    check("L1772", &topic.and_then(|t| t.author_name));
}

// ---- aggregates: `composed_of` is `impl Composed<Customer>`; `find_by_address(a)` is `find_by(a.matches())`.

mod aggregate {
    use loco_orm::Composed;
    use loco_orm_conformance::ar::assoc::q3::{Address, Customer, Money};
    use loco_orm_conformance::prelude::*;

    /// `assert_kind_of Klass, value`: the class when the value is one, else nothing.
    #[allow(
        clippy::ref_option,
        reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
    )]
    fn kind<T>(value: &Option<T>, class: &str) -> serde_json::Value {
        match value {
            Some(_) => serde_json::json!({ "__class": class }),
            None => serde_json::Value::Null,
        }
    }

    async fn david(tx: &Transaction<'_>) -> Customer {
        Customer::find(Id::new(1)).on(tx).await.unwrap()
    }

    #[tokio::test]
    async fn finder__test_find_by_one_attribute_that_is_an_aggregate() {
        let cx = Cx::new(&["customers"]).await;
        let tx = cx.tx().await;
        let address = Address::compose(&david(&tx).await);
        check("L1701", &kind(&address, "Address"));
        let found = Customer::find_by(address.unwrap().matches()).on(&tx).await;
        check("L1703", &found);
    }

    #[tokio::test]
    async fn finder__test_find_by_one_attribute_that_is_an_aggregate_with_one_attribute_difference()
    {
        let cx = Cx::new(&["customers"]).await;
        let tx = cx.tx().await;
        let a = Address::compose(&david(&tx).await);
        check("L1708", &kind(&a, "Address"));
        let a = a.unwrap();
        let bump = |s: &str| format!("{s}1");
        let country = Address {
            country: bump(&a.country),
            ..a.clone()
        };
        let city = Address {
            city: bump(&a.city),
            ..a.clone()
        };
        let street = Address {
            street: bump(&a.street),
            ..a.clone()
        };
        check("L1710", &Customer::find_by(country.matches()).on(&tx).await);
        check("L1712", &Customer::find_by(city.matches()).on(&tx).await);
        check("L1714", &Customer::find_by(street.matches()).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_find_by_two_attributes_that_are_both_aggregates() {
        let cx = Cx::new(&["customers"]).await;
        let tx = cx.tx().await;
        let row = david(&tx).await;
        let balance = Money::compose(&row);
        let address = Address::compose(&row);
        check("L1720", &kind(&balance, "Money"));
        check("L1721", &kind(&address, "Address"));
        let found = Customer::find_by(Cond::all_of([
            balance.unwrap().matches(),
            address.unwrap().matches(),
        ]))
        .on(&tx)
        .await;
        check("L1723", &found);
    }

    #[tokio::test]
    async fn finder__test_find_by_two_attributes_with_one_being_an_aggregate() {
        let cx = Cx::new(&["customers"]).await;
        let tx = cx.tx().await;
        let row = david(&tx).await;
        let balance = Money::compose(&row);
        check("L1728", &kind(&balance, "Money"));
        let found = Customer::find_by(Cond::all_of([
            balance.unwrap().matches(),
            Customer::name.eq(row.name.clone().unwrap()),
        ]))
        .on(&tx)
        .await;
        check("L1730", &found);
    }
}

#[tokio::test]
async fn finder__test_find_by_one_attribute_bang_with_blank_defined() {
    use loco_orm_conformance::ar::assoc::t3::BlankTopic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    BlankTopic::new()
        .set(BlankTopic::title, "The Blank One")
        .set(BlankTopic::author_email_address, "test@test.com")
        .set(BlankTopic::written_on, tx.now().naive_utc())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = BlankTopic::find_by(BlankTopic::title.eq("The Blank One"))
        .on(&tx)
        .await
        .required();
    check("L1692", &found);
}
