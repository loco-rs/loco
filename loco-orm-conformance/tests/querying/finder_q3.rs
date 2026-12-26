//! `finder_test.rb`: the rows D61 had deferred (unit Q3, D162).
//!
//! - `composed_of` is `impl Composed<Customer> for Address` (`ar::assoc::q3`);
//!   `where(address: addr)` is `filter(addr.matches())`, an array is
//!   `filter(Cond::any_of(..))`, `nil` is `filter(Address::blank())`. `customers(:david).address` is `Address::compose(&row)`.
//! - `implicit_order_column` is `#[model(implicit_order_column = [..])]`; `query_constraints` is the same
//!   ordering columns (`none` ends the list).
//!
//! The fixture lookup `customers(:david)` is a statement of the recorded window, so these
//! rows check values; the ordering rows check the statement text that Rails asserted.

use loco_orm::Composed;
use loco_orm_conformance::ar::assoc::q3::*;
use loco_orm_conformance::oracle::{check_pair_equal, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

const CUSTOMERS: &[&str] = &["customers"];
const DAVID: i64 = 1;
const ZAPHOD: i64 = 2;
const BARNEY: i64 = 3;

async fn customer(tx: &Transaction<'_>, id: i64) -> Customer {
    Customer::find(Id::new(id)).on(tx).await.unwrap()
}

async fn address_of(tx: &Transaction<'_>, id: i64) -> Address {
    Address::compose(&customer(tx, id).await).unwrap()
}

#[tokio::test]
async fn finder__test_exists_with_aggregate_having_three_mappings() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let existing = address_of(&tx, DAVID).await;
    let found = Customer::query()
        .filter(existing.matches())
        .exists()
        .on(&tx)
        .await;
    check("L438", &found);
}

#[tokio::test]
async fn finder__test_exists_with_aggregate_having_three_mappings_with_one_difference() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let a = address_of(&tx, DAVID).await;
    let differ = |f: fn(&mut Address)| {
        let mut b = a.clone();
        f(&mut b);
        b
    };
    let country = differ(|b| b.country.push('1'));
    let city = differ(|b| b.city.push('1'));
    let street = differ(|b| b.street.push('1'));
    check(
        "L443",
        &Customer::query()
            .filter(country.matches())
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L444",
        &Customer::query()
            .filter(city.matches())
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L445",
        &Customer::query()
            .filter(street.matches())
            .exists()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_explicit_table_name_and_aggregate() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    let address = Address::compose(&david).unwrap();
    let name = david.name.clone().unwrap();
    let found = Customer::query()
        .filter(Customer::name.eq(name.clone()))
        .filter(address.matches())
        .find(DAVID)
        .on(&tx)
        .await;
    check("L1419", &found);
    let missing = Customer::query()
        .filter(Customer::name.eq(format!("{name}1")))
        .filter(address.matches())
        .find(DAVID)
        .on(&tx)
        .await;
    check_err("L1420", &missing);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_having_one_mapping() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let balance = Money::compose(&customer(&tx, DAVID).await);
    check("L1513", &balance);
    let found = Customer::query()
        .filter(balance.unwrap().matches())
        .first()
        .on(&tx)
        .await;
    check("L1515", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_having_three_mappings_array() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let david = address_of(&tx, DAVID).await;
    let zaphod = address_of(&tx, ZAPHOD).await;
    let barney = address_of(&tx, BARNEY).await;
    check("L1522", &david);
    check("L1523", &zaphod);
    let mut found = Customer::query()
        .filter(Cond::any_of(
            [&david, &zaphod, &barney]
                .into_iter()
                .map(Composed::matches),
        ))
        .all()
        .on(&tx)
        .await;
    if let Ok(rows) = found.as_mut() {
        rows.sort_by_key(|c| c.id);
    }
    check("L1525", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_having_one_mapping_array() {
    if known_gap(OracleDialect::Sqlite, "composed-in-list") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "composed-in-list") {
        return;
    }
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let david = Money::compose(&customer(&tx, DAVID).await).unwrap();
    let zaphod = Money::compose(&customer(&tx, ZAPHOD).await).unwrap();
    check("L1531", &david);
    check("L1532", &zaphod);
    let customers = Customer::query().filter(Cond::any_of(
        [&david, &zaphod].into_iter().map(Composed::matches),
    ));
    let mut found = customers.clone().all().on(&tx).await;
    if let Ok(rows) = found.as_mut() {
        rows.sort_by_key(|c| c.id);
    }
    check("L1534", &found);
    // `Customer.where(balance: [amount, amount]).to_sql`: one `IN` list; `any_of` writes an `OR`.
    let amounts = Customer::filter(Customer::balance.in_list([david.amount, zaphod.amount]));
    let dialect = cx.db().dialect();
    check_pair_equal(
        "L1535",
        &amounts.to_sql_inline(dialect).unwrap(),
        &customers.to_sql_inline(dialect).unwrap(),
    );
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_attribute_having_same_name_as_field_and_key_value_being_aggregate(
) {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let gps = GpsLocation::compose(&customer(&tx, DAVID).await);
    check("L1540", &gps);
    let found = Customer::query()
        .filter(gps.unwrap().matches())
        .first()
        .on(&tx)
        .await;
    check("L1542", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_having_one_mapping_and_key_value_being_attribute_value(
) {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let balance = Money::compose(&customer(&tx, DAVID).await).unwrap();
    check("L1547", &balance);
    let found = Customer::query()
        .filter(Customer::balance.eq(balance.amount))
        .first()
        .on(&tx)
        .await;
    check("L1549", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_attribute_having_same_name_as_field_and_key_value_being_attribute_value(
) {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let gps = GpsLocation::compose(&customer(&tx, DAVID).await).unwrap();
    check("L1554", &gps);
    let found = Customer::query()
        .filter(Customer::gps_location.eq(gps.gps_location.clone()))
        .first()
        .on(&tx)
        .await;
    check("L1556", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_aggregate_having_three_mappings() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let address = address_of(&tx, DAVID).await;
    check("L1561", &address);
    let customers = || {
        Customer::query()
            .filter(address.matches())
            .order(Customer::id)
    };
    check(
        "L1563",
        &customers()
            .all()
            .on(&tx)
            .await
            .map(|r| Relation("Customer", r)),
    );
    let street = customers().unscope((Customer::address_city, Customer::address_country));
    check(
        "L1564",
        &street.all().on(&tx).await.map(|r| Relation("Customer", r)),
    );
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_one_condition_being_aggregate_and_another_not() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    let address = Address::compose(&david).unwrap();
    check("L1569", &address);
    let found = Customer::query()
        .filter(address.matches())
        .filter(Customer::name.eq(david.name.clone().unwrap()))
        .first()
        .on(&tx)
        .await;
    check("L1571", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_nil_with_aggregate_having_one_mapping() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let zaphod = customer(&tx, ZAPHOD).await;
    check("L1575", &GpsLocation::compose(&zaphod));
    let found = Customer::query()
        .filter(GpsLocation::blank())
        .filter(Customer::name.eq(zaphod.name.clone().unwrap()))
        .first()
        .on(&tx)
        .await;
    check("L1577", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_nil_with_aggregate_having_multiple_mappings() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let david = customer(&tx, DAVID).await;
    // `update(address: nil)`
    let cleared = david
        .change()
        .compose_none::<Address>()
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1582", &cleared.address_street);
    check("L1583", &cleared.address_city);
    let found = Customer::query()
        .filter(Address::blank())
        .filter(Customer::name.eq(cleared.name.clone().unwrap()))
        .first()
        .on(&tx)
        .await;
    check("L1585", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_find_empty_array_with_aggregate_having_multiple_mappings() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let none = Customer::query()
        .filter(Cond::any_of(
            Vec::<&Address>::new().into_iter().map(Composed::matches),
        ))
        .first()
        .on(&tx)
        .await;
    check("L1589", &none);
}

// ---- implicit_order_column and query_constraints ----

/// `assert_queries_match(/ORDER BY .. LIMIT/i) { .. }`: Rails records `nil` when a statement matches.
fn ordered<T>(row: &loco_orm::Result<T>, sql: &Sql, tail: &str) -> Option<String> {
    if let Err(e) = row {
        return Some(e.to_string());
    }
    let want = tail.to_lowercase();
    let hit = sql
        .statements
        .iter()
        .any(|s| s.replace('"', "").to_lowercase().contains(&want));
    (!hit).then(|| format!("no statement matched {tail}"))
}

#[tokio::test]
async fn finder__test_first_with_at_least_implict_order_column() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(OrderedEdge::query().first().on(&tx)).await;
    check(
        "L1144",
        &ordered(&r, &sql, "ORDER BY edges.source_id ASC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_last_with_at_least_implict_order_column() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(OrderedEdge::query().last().on(&tx)).await;
    check(
        "L1199",
        &ordered(&r, &sql, "ORDER BY edges.source_id DESC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_last_with_at_least_query_constraints() {
    // `query_constraints "source_id"` on `Edge` orders by that column.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(OrderedEdge::query().last().on(&tx)).await;
    check(
        "L1208",
        &ordered(&r, &sql, "ORDER BY edges.source_id DESC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_implicit_order_column_is_configurable_with_multiple_values() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(TopicByTitleAuthor::query().last().on(&tx)).await;
    check(
        "L1283",
        &ordered(
            &r,
            &sql,
            "ORDER BY topics.title DESC, topics.author_name DESC, topics.id DESC LIMIT",
        ),
    );
}

#[tokio::test]
async fn finder__test_ordering_does_not_append_primary_keys_or_query_constraints_if_passed_an_implicit_order_column_array_ending_in_nil(
) {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(TopicByAuthorOnly::query().last().on(&tx)).await;
    check(
        "L1294",
        &ordered(&r, &sql, "ORDER BY topics.author_name DESC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_implicit_order_set_to_primary_key() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(TopicById::query().last().on(&tx)).await;
    check("L1305", &ordered(&r, &sql, "ORDER BY topics.id DESC LIMIT"));
}

#[tokio::test]
async fn finder__test_implicit_order_for_model_without_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(NonPrimaryKeyOrdered::query().last().on(&tx)).await;
    check(
        "L1316",
        &ordered(&r, &sql, "ORDER BY non_primary_keys.created_at DESC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_implicit_order_column_reorders_query_constraints() {
    let cx = Cx::new(&["clothing_items"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(ClothingByColor::query().first().on(&tx)).await;
    check(
        "L1328",
        &ordered(
            &r,
            &sql,
            "ORDER BY clothing_items.color ASC, clothing_items.clothing_type ASC LIMIT",
        ),
    );
    // `assert_kind_of ClothingItem, row`: there is a row, and its type is the model's.
    check("L1328/0:assert", &r.unwrap().is_some());
}

#[tokio::test]
async fn finder__test_implicit_order_column_prepends_query_constraints() {
    let cx = Cx::new(&["clothing_items"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(ClothingByDescription::query().first().on(&tx)).await;
    check(
        "L1341",
        &ordered(
            &r, &sql,
            "ORDER BY clothing_items.description ASC, clothing_items.clothing_type ASC, clothing_items.color ASC LIMIT",
        ),
    );
    // `assert_kind_of ClothingItem, row`: there is a row, and its type is the model's.
    check("L1341/0:assert", &r.unwrap().is_some());
}

#[tokio::test]
async fn finder__test_last_for_a_model_with_composite_query_constraints() {
    let cx = Cx::new(&["clothing_items"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(ClothingItem::query().last().on(&tx)).await;
    check(
        "L2050",
        &ordered(
            &r,
            &sql,
            "ORDER BY clothing_items.clothing_type DESC, clothing_items.color DESC LIMIT",
        ),
    );
    // `assert_kind_of ClothingItem, row`: there is a row, and its type is the model's.
    check("L2050/0:assert", &r.unwrap().is_some());
}

#[tokio::test]
async fn finder__test_first_for_a_model_with_composite_query_constraints() {
    let cx = Cx::new(&["clothing_items"]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(ClothingItem::query().first().on(&tx)).await;
    check(
        "L2059",
        &ordered(
            &r,
            &sql,
            "ORDER BY clothing_items.clothing_type ASC, clothing_items.color ASC LIMIT",
        ),
    );
    // `assert_kind_of ClothingItem, row`: there is a row, and its type is the model's.
    check("L2059/0:assert", &r.unwrap().is_some());
}

#[tokio::test]
async fn finder__test_find_by_with_alias() {
    // The recorded `Account` carries the wide `aaaa..` column (64 characters on SQLite, cut to 63 by
    // PostgreSQL) that no model lists: it is added, NULL, under the dialect's own name, and the record
    // is Rails' `Account` (`AliasedAccount` is the same table with the alias).
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let account = AliasedAccount::find(Id::new(4)).on(&tx).await.unwrap();
    let credit = account.credit_limit.unwrap();
    let found = AliasedAccount::query()
        .find_by(AliasedAccount::available_credit.eq(credit))
        .on(&tx)
        .await;
    let mut recorded = loco_orm_conformance::ser::Ser::ser(&found.unwrap());
    let width = if matches!(cx.dialect(), OracleDialect::Sqlite) {
        64
    } else {
        63
    };
    recorded["__record"] = serde_json::Value::from("Account");
    recorded["attributes"][&"a".repeat(width)] = serde_json::Value::Null;
    check("L787", &recorded);
}
