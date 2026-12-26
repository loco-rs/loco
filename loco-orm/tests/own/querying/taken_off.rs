//! What `unscope_*` takes off a query, and which queries need not be sent.
use loco_orm::sql::raw_expr;
use loco_orm::{Clause, Cond};

use super::support::statements;
use super::*;

/// North has two items and South one, so a join has three rows.
#[tokio::test]
async fn unscope_loads_takes_off_the_joins_of_eager_load() {
    for db in shops("own_qt_loads").await {
        let at = db.dialect();
        let eager = Shop::query().eager_load(Shop::items);
        let rows = eager.clone().unscope_loads().all().on(&db).await.unwrap();
        assert_eq!(rows.len(), 2, "{at:?}");
        let count = eager.unscope_loads().count().on(&db).await.unwrap();
        assert_eq!(count, 2, "{at:?}");
        // A join the query asks for by itself stays, whichever came first.
        let first = Shop::query().joins(Shop::items).eager_load(Shop::items);
        let rows = first.unscope_loads().all().on(&db).await.unwrap();
        assert_eq!(rows.len(), 3, "{at:?}");
        let last = Shop::query().eager_load(Shop::items).joins(Shop::items);
        let rows = last.unscope_loads().all().on(&db).await.unwrap();
        assert_eq!(rows.len(), 3, "{at:?}");
    }
}

#[tokio::test]
async fn unscope_joins_takes_off_text_and_leaves_the_loads() {
    const TEXT: &str = "JOIN items ON items.shop_id = shops.id";
    for db in shops("own_qt_joins").await {
        let at = db.dialect();
        let text = Shop::query().joins_sql(TEXT).unscope_joins();
        assert_eq!(text.all().on(&db).await.unwrap().len(), 2, "{at:?}");
        run(&db, "INSERT INTO shops (name, rank) VALUES ('Empty', 0)").await;
        // The load keeps its join, an outer one again.
        let both = Shop::query().joins(Shop::items).eager_load(Shop::items);
        // Rows of the load are records, whoever asked for its join first (Rails `COUNT(DISTINCT id)`).
        assert_eq!(both.clone().count().on(&db).await.unwrap(), 2, "{at:?}");
        // Its rows are still counted once a shop.
        let count = both.clone().unscope_joins().count().on(&db).await.unwrap();
        assert_eq!(count, 3, "{at:?}");
        let rows = both.unscope_joins().order(Shop::id);
        let rows = rows.all().on(&db).await.unwrap();
        let items: Vec<_> = rows.iter().map(|shop| shop.items().len()).collect();
        assert_eq!(items, [2, 1, 0], "{at:?}");
    }
}

#[tokio::test]
async fn unscope_distinct_takes_off_distinct_on() {
    for db in shops("own_qt_distinct").await {
        let items = Item::query().distinct_on(Item::shop_id);
        let items = items.unscope(Clause::Distinct).all().on(&db).await.unwrap();
        assert_eq!(items.len(), 3);
    }
}

#[model(table_name = "tallies", primary_key = none)]
pub struct Tally {
    pub n: Option<i64>,
}

/// An aggregate has a row over no rows at all.
#[tokio::test]
async fn an_aggregate_over_nothing_is_sent() {
    for db in shops("own_qt_nothing").await {
        let none = || Shop::filter(Shop::id.in_list(Vec::<Id<Shop>>::new()));
        let at = db.dialect();
        let raw = || raw_expr::<i64>("COUNT(*)");
        let first = none().select(raw()).first().on(&db).await.unwrap();
        assert_eq!(first.flatten(), Some(0), "{at:?}");
        let never = Shop::filter(Cond::<Shop>::never()).select(raw());
        assert_eq!(
            never.first().on(&db).await.unwrap().flatten(),
            Some(0),
            "{at:?}"
        );
        let typed = none()
            .select(loco_orm::expr::count_of(Shop::id) + 1)
            .first()
            .on(&db)
            .await;
        assert_eq!(typed.unwrap(), Some(1), "{at:?}");
        run(&db, "CREATE TABLE tallies (id bigint, n bigint)").await;
        let tally = Tally::insert_select(Tally::n, none().select(raw()));
        tally.run().on(&db).await.unwrap();
        let tallies = Tally::query().pluck(Tally::n).on(&db).await.unwrap();
        assert_eq!(tallies, [Some(0)], "{at:?}");

        // Nothing to count over, or no aggregate: nothing is sent.
        let sent = statements(&db);
        let off = Shop::query().none().select(raw()).first();
        assert_eq!(off.on(&db).await.unwrap(), None);
        let grouped = none().group(Shop::name).select(raw()).all().on(&db).await;
        assert!(grouped.unwrap().is_empty());
        let plain = none().select(raw_expr::<i64>("rank")).all().on(&db).await;
        assert!(plain.unwrap().is_empty());
        let length = raw_expr::<i64>("LENGTH(name)");
        let mixed = none().select((Shop::rank, length)).all().on(&db).await;
        assert!(mixed.unwrap().is_empty());
        assert_eq!(sent.count("SELECT"), 0, "{:?}", sent.all());
    }
}

fn ranked(shops: loco_orm::Query<Ranked>) -> loco_orm::Query<Ranked> {
    shops.filter(Ranked::rank.gt(0))
}

#[model(table_name = "shops", default_scope = ranked)]
pub struct Ranked {
    pub id: Id<Ranked>,
    pub rank: i64,
}

#[test]
fn a_default_scope_is_not_an_empty_one() {
    assert!(!Ranked::query().is_empty_scope());
    assert!(Ranked::unscoped().is_empty_scope());
    assert!(Shop::query().is_empty_scope());
    assert!(!Shop::query().includes(Shop::items).is_empty_scope());
    assert!(!Shop::query().limit(1).is_empty_scope());
}
