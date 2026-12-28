//! The select list of a query of records: taken off again, asked for, and with the joins its relations need.
use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;
use loco_orm::Clause;

use super::support::{run, targets};

#[model(table_name = "nw_shops")]
#[has_many(items: Item, foreign_key = shop_id)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
    pub region: Option<i64>,
}

#[model(table_name = "nw_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub price: i64,
}

#[model(table_name = "nw_codes")]
pub struct Code {
    #[primary_key]
    pub code: String,
}

/// Three shops: the second has two items, the third none.
async fn stores(name: &str) -> Vec<Db> {
    let mut stores = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE nw_shops (id bigint PRIMARY KEY, name text NOT NULL, region bigint)",
            "CREATE TABLE nw_items (id bigint PRIMARY KEY, shop_id bigint NOT NULL, price bigint NOT NULL)",
            "CREATE TABLE nw_codes (code text PRIMARY KEY)",
            "INSERT INTO nw_shops VALUES (1, 'a', 7), (2, 'b', 7), (3, 'c', NULL)",
            "INSERT INTO nw_items VALUES (1, 1, 30), (2, 2, 10), (3, 2, 20)",
            "INSERT INTO nw_codes VALUES ('x'), ('y')",
        ] {
            run(&db, sql).await;
        }
        stores.push(db);
    }
    stores
}

#[tokio::test]
async fn a_select_list_is_taken_off_again() {
    for db in stores("own_lc_off").await {
        let narrowed = || Shop::query().narrow_select((Shop::id, Shop::name));
        assert_eq!(narrowed().select_values(), ["id", "name"]);
        assert!(narrowed().all().on(&db).await.is_err());

        let whole = narrowed().narrow_select(Shop::region);
        let whole = whole.unscope(Clause::Select);
        assert!(whole.select_values().is_empty());
        assert_eq!(whole.all().on(&db).await.unwrap().len(), 3);

        // Nothing to take off, `only` without it, and a merge that brings the `unscope`.
        let dialect = db.dialect();
        let plain = Shop::query().to_sql(dialect).unwrap();
        for query in [
            Shop::query().unscope(Clause::Select),
            narrowed().only([Clause::Where]),
            narrowed().merge(Shop::query().unscope(Clause::Select)),
        ] {
            assert_eq!(query.to_sql(dialect).unwrap(), plain);
        }
        let kept = narrowed().only([Clause::Select]);
        assert_eq!(kept.select_values(), ["id", "name"]);
    }
}

#[tokio::test]
async fn a_record_in_a_list_is_its_key() {
    for db in stores("own_lc_record").await {
        let shops = Shop::query().order(Shop::id).all().on(&db).await.unwrap();
        let found = Shop::filter(Shop::id.in_list([&shops[0], &shops[2]]));
        assert_eq!(found.ids().on(&db).await.unwrap().len(), 2);
        let items = Item::filter(Item::shop_id.in_list(&shops[1..]));
        assert_eq!(items.count().on(&db).await.unwrap(), 2);
        let code = Code::query().order(Code::code).first().on(&db).await;
        let code = code.unwrap().unwrap();
        let found = Code::filter(Code::code.in_list([&code]))
            .all()
            .on(&db)
            .await;
        assert_eq!(found.unwrap(), [code]);
    }
}

/// `Shop.includes(:items).order("nw_items.price").select(:name)`: the order needs the items, so they are joined. As in
/// Rails, `select` answers each shop once and `pluck` a row for each item.
#[tokio::test]
async fn a_select_joins_the_relations_its_order_reads() {
    for db in stores("own_lc_joined").await {
        let shops = || {
            Shop::query()
                .includes(Shop::items)
                .order(raw_expr::<i64>("nw_items.price"))
                .filter(raw::condition("nw_items.price > 0"))
        };
        let want = ["b", "a"];
        assert_eq!(
            shops().select(Shop::name).all().on(&db).await.unwrap(),
            want
        );
        assert_eq!(
            shops().reselect(Shop::name).all().on(&db).await.unwrap(),
            want
        );
        let plucked = shops().pluck(Shop::name).on(&db).await.unwrap();
        assert_eq!(plucked, ["b", "b", "a"]);
        let derived = Item::query().from_query(
            Item::query()
                .includes(Item::shop)
                .references(Item::shop)
                .filter(raw::condition("nw_shops.name = 'b'")),
        );
        assert_eq!(derived.count().on(&db).await.unwrap(), 2);
        // Nothing refers to the items: no join.
        let plain = Shop::query().includes(Shop::items).select(Shop::name);
        assert_eq!(plain.all().on(&db).await.unwrap().len(), 3);
    }
}

#[tokio::test]
async fn the_size_of_a_select_distinct_in_text_is_its_rows() {
    for db in stores("own_lc_distinct").await {
        for text in ["DISTINCT region", " distinct(region)"] {
            let regions = || Shop::query().select(raw_expr::<i64>(text));
            assert_eq!(regions().all().on(&db).await.unwrap().len(), 2);
            assert_eq!(regions().size().on(&db).await.unwrap(), 2, "{text}");
        }
        // A name that only starts so.
        let named = Shop::query().select(raw_expr::<i64>("region AS distinctly"));
        assert_eq!(named.size().on(&db).await.unwrap(), 3);
    }
}
