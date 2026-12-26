//! `Query::reads_alias` and `Query::group_by_relation`. SQL snapshots
//! for SQLite and Postgres; the behaviour runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §161 is `guide_group_by_relation`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::count_of;
use loco_orm::Dialect;

#[model(table_name = "ea_shops")]
#[has_many(items: Item)]
#[belongs_to(parent: Shop, foreign_key = parent_id)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
    pub parent_id: Option<Id<Shop>>,
}

#[model(table_name = "ea_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
    pub price: i64,
}

loco_orm::alias!(pub ShopAgain = Shop as "ea_shops_again");

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ea_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, parent_id INTEGER)",
    "CREATE TABLE ea_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES ea_shops(id), name TEXT NOT NULL, price INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ea_items",
    "DROP TABLE IF EXISTS ea_shops",
    "CREATE TABLE ea_shops (id bigserial PRIMARY KEY, name text NOT NULL, parent_id bigint)",
    "CREATE TABLE ea_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES ea_shops(id), name text NOT NULL, price bigint NOT NULL)",
];

#[test]
fn reads_alias_of_an_unjoined_table_is_an_error() {
    // No `ea_shops_again` join exists, so the alias cannot be read: the query is invalid on
    // both dialects, never a silent string alias.
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let text = Item::query()
            .joins(Item::shop)
            .reads_alias::<ShopAgain>()
            .select(Item::id)
            .to_sql(d);
        let err = text.expect_err("an unjoined alias must not render");
        assert!(err.to_string().contains("ea_shops_again"), "{err}");
    }
}

/// Two shops, three items: `North` has two, `South` one.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new()
        .set(Shop::name, "South")
        .set(Shop::parent_id, Some(north.id))
        .create()
        .on(db)
        .await?;
    for (shop, name, price) in [
        (north.id, "Tea", 3),
        (north.id, "Coffee", 4),
        (south.id, "Mug", 10),
    ] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::name, name)
            .set(Item::price, price)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Item.group(:shop).count`: the shops with how many items each has.
async fn guide_group_by_relation(db: &Db) -> Result<()> {
    let mut counts = Item::query().group_by_relation(Item::shop).on(db).await?;
    counts.sort_by(|a, b| a.1.cmp(&b.1).reverse());
    let counts: Vec<(String, i64)> = counts
        .into_iter()
        .map(|(s, n)| (s.unwrap().name, n))
        .collect();
    assert_eq!(counts, [("North".to_owned(), 2), ("South".to_owned(), 1)]);
    Ok(())
}

/// `Shop.includes(:items, :parent).where("parents.name = 'North'").order(:id).limit(1)`: a limit
/// over the `has_many`, a condition on the self-joined `parent`.
async fn guide_self_join_limit(db: &Db) -> Result<()> {
    let shops = Shop::query()
        .eager_load(Shop::items)
        .eager_load_as::<ShopAgain, _, _>(Shop::parent)
        .filter(ShopAgain::col(Shop::name).eq("North"))
        .order(Shop::id)
        .limit(1)
        .all()
        .on(db)
        .await?;
    assert_eq!(shops.len(), 1);
    assert_eq!(shops[0].name, "South");
    assert_eq!(shops[0].items().len(), 1);
    assert_eq!(shops[0].parent().map(|p| p.name.as_str()), Some("North"));
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_group_by_relation(db).await?;
    guide_self_join_limit(db).await?;
    guide_order_by_aggregate(db).await?;
    circular_join(db).await?;
    // A condition narrows the rows that are counted.
    let only = Item::filter(Item::name.eq("Mug"))
        .group_by_relation(Item::shop)
        .on(db)
        .await?;
    assert_eq!(only.len(), 1);
    assert_eq!(
        (only[0].0.as_ref().map(|s| s.name.as_str()), only[0].1),
        (Some("South"), 1)
    );
    // No rows, no groups, and no statement for the records.
    let none = Item::filter(Item::name.eq("none"))
        .group_by_relation(Item::shop)
        .on(db)
        .await?;
    assert!(none.is_empty());
    Ok(())
}

/// `Item.group(:shop_id).order(count(*) DESC, shop_id).pluck(..)`: a grouped query ordered by
/// an aggregate, on a scoped query (`filter(..)` first).
async fn guide_order_by_aggregate(db: &Db) -> Result<()> {
    let rows: Vec<(i64, i64)> = Item::filter(Item::name.ne("none"))
        .group(Item::shop_id)
        .order((count_of(Item::id).desc(), Item::shop_id.asc()))
        .select((Item::shop_id, count_of(Item::id)))
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|(shop, n)| (*shop.get(), n))
        .collect();
    assert_eq!(rows, vec![(1, 2), (2, 1)]);
    // Ascending by the aggregate, with `HAVING` kept.
    let few = Item::query()
        .group(Item::shop_id)
        .having(count_of(Item::id).gt(0))
        .order(count_of(Item::id).asc())
        .select(count_of(Item::id))
        .all()
        .on(db)
        .await?;
    assert_eq!(few, vec![1, 2]);
    // The model-level shortcuts are the same queries (`Item.group(..)`, `Item.joins(..)`).
    let per_shop = Item::group(Item::shop_id)
        .order(count_of(Item::id).desc())
        .select(count_of(Item::id))
        .all()
        .on(db)
        .await?;
    assert_eq!(per_shop, vec![2, 1]);
    let joined = Item::joins(Item::shop)
        .filter(Shop::name.eq("North"))
        .count()
        .on(db)
        .await?;
    assert_eq!(joined, 2);
    // `Item.group(:shop_id).count`, and `sum` / `average` / `minimum` / `maximum` the same way.
    let by_shop = Item::group(Item::shop_id).count().on(db).await?;
    assert_eq!(by_shop.len(), 2);
    assert_eq!(by_shop.values().copied().max(), Some(2));
    let names = Item::group(Item::shop_id)
        .minimum(Item::name)
        .on(db)
        .await?;
    assert_eq!(
        names.values().flatten().map(String::as_str).max(),
        Some("Mug")
    );
    let tallest = Item::group(Item::shop_id)
        .maximum(Item::name)
        .on(db)
        .await?;
    assert_eq!(
        tallest.values().flatten().map(String::as_str).max(),
        Some("Tea")
    );
    let sums = Item::group(Item::shop_id).sum(Item::price).on(db).await?;
    let mut sums: Vec<_> = sums.into_values().flatten().collect();
    sums.sort_unstable();
    assert_eq!(sums, [7, 10]);
    let means = Item::group(Item::shop_id)
        .average(Item::price)
        .on(db)
        .await?;
    let mut means: Vec<_> = means.into_values().flatten().collect();
    means.sort_by(f64::total_cmp);
    assert_eq!(means, [3.5, 10.0]);
    let lefts = Shop::left_joins(Shop::items).count().on(db).await?;
    assert_eq!(lefts, 3);
    assert_eq!(
        Item::minimum(Item::name).on(db).await?.as_deref(),
        Some("Coffee")
    );
    assert_eq!(
        Item::maximum(Item::name).on(db).await?.as_deref(),
        Some("Tea")
    );
    Ok(())
}

#[test]
fn self_join_eager_load_snapshots() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = Shop::query()
            .eager_load(Shop::items)
            .eager_load_as::<ShopAgain, _, _>(Shop::parent)
            .filter(ShopAgain::col(Shop::name).eq("North"))
            .order(Shop::id)
            .to_sql(d)
            .unwrap();
        assert!(sql.contains(r#"LEFT OUTER JOIN "ea_shops" AS "ea_shops_again" ON "ea_shops_again"."id" = "ea_shops"."parent_id""#), "{sql}");
        assert!(sql.contains(r#"WHERE "ea_shops_again"."name" = "#), "{sql}");
    }
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE ea_items", "DROP TABLE ea_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

/// `Shop.joins(items: :shop)` and `Shop.joins(:parent)`: a join back to the query's own table
/// is read under Rails' alias, so the statement is valid and counts the same rows.
async fn circular_join(db: &Db) -> Result<()> {
    let back = Shop::joins(Shop::items)
        .joins(Item::shop)
        .count()
        .on(db)
        .await?;
    assert_eq!(back, 3);
    let with_parent = Shop::joins(Shop::parent).count().on(db).await?;
    assert_eq!(with_parent, 1);
    let outer = Shop::left_joins(Shop::parent).count().on(db).await?;
    assert_eq!(outer, 2);
    Ok(())
}

#[test]
fn circular_join_snapshots() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let sql = Shop::joins(Shop::items)
            .joins(Item::shop)
            .to_sql(d)
            .unwrap();
        assert!(
            sql.contains(r#"INNER JOIN "ea_shops" AS "shops_ea_items" ON "shops_ea_items"."id" = "ea_items"."shop_id""#),
            "{sql}"
        );
    }
}
