//! A select list a scope brings, and an include a condition turns into a join.
use loco_orm::raw::condition;
use loco_orm::sql::{raw_expr, upper};
use loco_orm::{Clause, Error};

use super::*;

#[tokio::test]
async fn a_partial_record_holds_the_columns_of_the_scope_too() {
    for db in shops("own_qn_partial").await {
        let names = || Shop::query().narrow_select((Shop::id, Shop::name));
        let read = names().select_partial(Shop::rank).order(Shop::id);
        let row = read.first().on(&db).await.unwrap().unwrap();
        assert_eq!(row.attribute_names(), ["id", "name", "rank"]);
        assert_eq!(row.get(Shop::name).unwrap(), "North");
        assert_eq!(row.get(Shop::rank).unwrap(), 1);
        // A column named twice is read once, where the query names it.
        let read = names().select_partial((Shop::rank, Shop::name));
        let row = read.first().on(&db).await.unwrap().unwrap();
        assert_eq!(row.attribute_names(), ["id", "rank", "name"]);
        // An expression read as the scope's column is the later value, and wins.
        let shouted = upper(Shop::name).read_as(Shop::name);
        let read = names().select_partial(shouted).order(Shop::id);
        let row = read.first().on(&db).await.unwrap().unwrap();
        assert_eq!(row.attribute_names(), ["id", "name"]);
        assert_eq!(row.get(Shop::name).unwrap(), "NORTH");
        // Without the scope's list the records are whole again.
        let error = names().all().on(&db).await.unwrap_err();
        assert!(matches!(error, Error::Configuration(_)), "{error}");
        let whole = names().unscope(Clause::Select).all().on(&db).await;
        assert_eq!(whole.unwrap().len(), 2);
    }
}

#[tokio::test]
async fn a_partial_record_has_its_key_when_no_list_names_it() {
    for db in shops("own_qn_key").await {
        let row = Shop::query().select_partial(Shop::name).first();
        let row = row.on(&db).await.unwrap().unwrap();
        assert_eq!(row.attribute_names(), ["name", "id"]);
        assert!(row.get(Shop::id).is_err());
        // An include read through a join reads the key, and first.
        let joined = Shop::query().joins(Shop::items).includes(Shop::items);
        let row = joined.select_partial(Shop::name).order(Shop::id).first();
        let row = row.on(&db).await.unwrap().unwrap();
        assert_eq!(row.attribute_names(), ["id", "name"]);
        assert_eq!(row.get(Shop::id).unwrap(), Id::new(1));
    }
}

#[tokio::test]
async fn an_include_with_a_condition_is_joined_in_a_nested_statement_too() {
    for db in shops("own_qn_include").await {
        let sells_tea = || {
            Shop::query()
                .includes(Shop::items)
                .references(Shop::items)
                .filter(condition("items.name = ?").bind("Tea".to_owned()))
        };
        let names = sells_tea().select(Shop::name).all().on(&db).await.unwrap();
        assert_eq!(names, ["North"]);
        let nested = Shop::filter(Shop::id.in_query(sells_tea().select(Shop::id)));
        assert_eq!(nested.count().on(&db).await.unwrap(), 1);
        let source = Shop::query().from_query(sells_tea());
        assert_eq!(source.all().on(&db).await.unwrap()[0].name, "North");
        let items = Item::filter(Item::shop.in_query(sells_tea()).unwrap());
        assert_eq!(items.count().on(&db).await.unwrap(), 2);
    }
}

#[tokio::test]
async fn the_size_of_a_select_of_distinct_values_counts_them_once() {
    for db in shops("own_qn_distinct").await {
        for text in ["DISTINCT shop_id", " distinct(shop_id)"] {
            let shops = Item::query().select(raw_expr::<i64>(text));
            assert_eq!(shops.clone().size().on(&db).await.unwrap(), 2);
            assert_eq!(shops.all().on(&db).await.unwrap().len(), 2);
        }
        let every = Item::query().select(raw_expr::<i64>("shop_id"));
        assert_eq!(every.size().on(&db).await.unwrap(), 3);
    }
}
