//! Loaded rows asked again, conditions turned round, sums by association, and rows read in part.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use loco_orm::sql::{count, max, raw_expr, upper};
use loco_orm::Cached;

use super::support::statements;
use super::*;

/// The `WHERE` text of a query over shops, for SQLite.
fn clause(q: &Query<Shop>) -> String {
    let sql = q.to_sql_inline(Dialect::Sqlite).unwrap();
    let (_, text) = sql.split_once(" WHERE ").unwrap();
    text.replace("\"shops\".", "")
}

#[test]
fn not_takes_the_opposite_operator() {
    let not = |cond: Cond<Shop>| clause(&Shop::filter(!cond));
    assert_eq!(not(Shop::name.eq("x")), r#""name" <> 'x'"#);
    assert_eq!(not(Shop::name.ne("x")), r#""name" = 'x'"#);
    assert_eq!(not(Shop::rank.gt(1)), r#""rank" <= 1"#);
    assert_eq!(not(Shop::rank.ge(1)), r#""rank" < 1"#);
    assert_eq!(not(Shop::rank.lt(1)), r#""rank" >= 1"#);
    assert_eq!(not(Shop::rank.le(1)), r#""rank" > 1"#);
    assert_eq!(not(Shop::rank.in_list([1, 2])), r#""rank" NOT IN (1, 2)"#);
    assert_eq!(not(Shop::rank.not_in_list([1, 2])), r#""rank" IN (1, 2)"#);
    assert_eq!(not(Shop::rank.is_null()), r#""rank" IS NOT NULL"#);
    // Several conditions, and a subquery, keep `NOT`.
    let both = not(Shop::name.eq("x") & Shop::rank.eq(1));
    assert_eq!(both, r#"NOT ("name" = 'x' AND "rank" = 1)"#);
    let inverted = Shop::filter(Shop::name.eq("x")).invert_where();
    assert_eq!(clause(&inverted), r#""name" <> 'x'"#);
}

#[tokio::test]
async fn loaded_rows_answer_columns_keys_and_the_only_row() {
    for db in shops("own_qa_loaded").await {
        let shops = Shop::query().includes(Shop::items).order(Shop::id);
        let loaded = shops.load().on(&db).await.unwrap();
        let log = statements(&db);
        let pairs = loaded.pluck((Shop::name, Shop::rank)).unwrap();
        assert_eq!(pairs, [("North".to_owned(), 1), ("South".to_owned(), -2)]);
        let first = loaded.pick((Shop::rank, Shop::name)).unwrap();
        assert_eq!(first, Some((1, "North".to_owned())));
        assert_eq!(loaded.ids(), [Id::new(1), Id::new(2)]);
        assert!(matches!(loaded.sole(), Err(Error::MultipleRows { .. })));
        let south = Shop::filter(Shop::rank.lt(0)).load().on(&db).await.unwrap();
        assert_eq!(south.sole().unwrap().name, "South");
        let none = Shop::filter(Shop::rank.eq(9)).load().on(&db).await.unwrap();
        assert!(matches!(none.sole(), Err(Error::NotFound { .. })));
        assert_eq!(log.all().len(), 2, "only the two loads");
    }
}

#[tokio::test]
async fn an_aggregate_per_associated_record() {
    for db in shops("own_qa_sums").await {
        run(&db, "INSERT INTO items (shop_id, name) VALUES (9, 'Lost')").await;
        let last = Item::query().calculate_by_relation(Item::shop, (max(Item::name), count()));
        let mut found: Vec<_> = last
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|(shop, (name, n))| (shop.map(|s| s.name), name, n))
            .collect();
        found.sort();
        let row =
            |shop: Option<&str>, name: &str, n| (shop.map(str::to_owned), Some(name.to_owned()), n);
        assert_eq!(
            found,
            [
                row(None, "Lost", 1),
                row(Some("North"), "Tea", 2),
                row(Some("South"), "Mug", 1),
            ]
        );
    }
}

#[tokio::test]
async fn the_size_of_groups_ignores_the_select_list() {
    for db in shops("own_qa_size").await {
        let sizes = Item::query()
            .narrow_select(raw_expr::<i64>("DISTINCT items.shop_id"))
            .group(Item::shop_id)
            .size()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(sizes, HashMap::from([(Id::new(1), 2), (Id::new(2), 1)]));
    }
}

#[tokio::test]
async fn a_relation_is_compared_with_a_query() {
    for db in shops("own_qa_in").await {
        let north = Shop::filter(Shop::name.eq("North"));
        let items = Item::filter(Item::shop.in_query(north).unwrap()).order(Item::id);
        let names = items.pluck(Item::name).on(&db).await.unwrap();
        assert_eq!(names, ["Tea", "Coffee"]);
        // The limit is the subquery's own.
        let last = Shop::query().order(Shop::id.desc()).limit(1);
        let items = Item::filter(Item::shop.in_query(last).unwrap());
        assert_eq!(items.pluck(Item::name).on(&db).await.unwrap(), ["Mug"]);
    }
}

#[tokio::test]
async fn a_row_in_part_mixes_columns_and_expressions() {
    for db in shops("own_qa_part").await {
        let part = (Shop::id, upper(Shop::name).read_as(Shop::name), Shop::rank);
        let first = Shop::query().select_partial(part).first().on(&db).await;
        let first = first.unwrap().unwrap();
        assert_eq!(first.read(Shop::name).as_deref(), Some("NORTH"));
        assert_eq!(first.read(Shop::rank), Some(1));
    }
}

#[tokio::test]
async fn a_cache_hit_names_its_transaction() {
    for db in shops("own_qa_hit").await {
        let tx = db.begin().await.unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let cache = Cached::new(&tx);
        let to = Arc::clone(&seen);
        cache.on_hit(move |hit| {
            to.lock()
                .unwrap()
                .push(hit.transaction_uuid().map(str::to_owned));
        });
        for _ in 0..2 {
            Shop::query().count().on(&cache).await.unwrap();
        }
        assert!(tx.transaction_uuid().is_some());
        assert_eq!(*seen.lock().unwrap(), [tx.transaction_uuid()]);
    }
}

/// No key, but columns a row is addressed by.
#[model(table_name = "items", primary_key = none, query_constraints = (shop_id, name))]
pub struct Shelved {
    pub shop_id: i64,
    pub name: String,
}

/// A key, and other columns a row is addressed by.
#[model(table_name = "items", query_constraints = (name, id))]
pub struct Named {
    pub id: Id<Named>,
    pub name: String,
}

#[tokio::test]
async fn first_and_last_order_by_query_constraints() {
    for db in shops("own_qa_order").await {
        let first = Shelved::query().first().on(&db).await.unwrap().unwrap();
        assert_eq!((first.shop_id, first.name.as_str()), (1, "Coffee"));
        let last = Shelved::query().last().on(&db).await.unwrap().unwrap();
        assert_eq!(last.name, "Mug");
        let first = Named::query().first().on(&db).await.unwrap().unwrap();
        assert_eq!(first.name, "Coffee");
        let last = Named::query().last().on(&db).await.unwrap().unwrap();
        assert_eq!(last.name, "Tea");
    }
}
