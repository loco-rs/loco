//! A relation whose scope joins, read when its own table is already in the statement: the join of
//! the scope reaches from the alias the relation is read under. Every answer is Rails 8.1's.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "asj_shops")]
#[has_many(items: Item)]
#[has_many(hot_items: Item, scope = |q| q.left_joins(Item::kind).filter(Kind::name.eq("hot")))]
pub struct Shop {
    pub id: Id<Shop>,
}

#[model(table_name = "asj_kinds")]
pub struct Kind {
    pub id: Id<Kind>,
    pub name: String,
}

#[model(table_name = "asj_items")]
#[belongs_to(shop: Shop, optional)]
#[belongs_to(kind: Kind)]
#[belongs_to(parent: Item, optional)]
#[has_many(parts: Part)]
#[has_many(hot_kids: Item, foreign_key = parent_id, scope = |q| q.left_joins(Item::kind).filter(Kind::name.eq("hot")))]
#[has_many(hot_kid_parts: Part, through = hot_kids, source = parts)]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

#[model(table_name = "asj_parts")]
#[belongs_to(item: Item)]
pub struct Part {
    pub id: Id<Part>,
    pub name: String,
}

fn names(rows: &[Item]) -> Vec<&str> {
    let mut names: Vec<&str> = rows.iter().map(|i| i.name.as_str()).collect();
    names.sort_unstable();
    names
}

fn sorted(mut names: Vec<String>) -> Vec<String> {
    names.sort_unstable();
    names
}

#[tokio::test]
async fn the_scope_joins_follow_the_alias() {
    let mut all = vec![sqlite().await];
    all.extend(pg("aliased_scope_joins").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE asj_shops (id {pk})"),
            format!("CREATE TABLE asj_kinds (id {pk}, name text NOT NULL)"),
            format!("CREATE TABLE asj_items (id {pk}, name text NOT NULL, shop_id bigint, kind_id bigint NOT NULL, parent_id bigint)"),
            format!("CREATE TABLE asj_parts (id {pk}, name text NOT NULL, item_id bigint NOT NULL)"),
            "INSERT INTO asj_shops (id) VALUES (1), (2)".to_owned(),
            "INSERT INTO asj_kinds (id, name) VALUES (1, 'hot'), (2, 'cold')".to_owned(),
            "INSERT INTO asj_items (id, name, shop_id, kind_id, parent_id) VALUES (1, 'h', 1, 1, NULL), \
             (2, 'c', 1, 2, NULL), (3, 'x', 2, 2, NULL), (4, 'kh', 2, 1, 1), (5, 'kc', 2, 2, 1), \
             (6, 'kc2', NULL, 2, 2)".to_owned(),
            "INSERT INTO asj_parts (id, name, item_id) SELECT id, 'p' || name, id FROM asj_items".to_owned(),
        ] {
            raw::execute(&sql).run().on(db).await.unwrap();
        }

        // Another relation of the statement read the table first.
        let joined = [
            "c", "c", "h", "h", "kc", "kc", "kc", "kh", "kh", "kh", "x", "x", "x",
        ];
        let rows = Item::query()
            .joins(Item::shop)
            .joins(Shop::hot_items)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), joined);
        let rows = Item::query()
            .joins(Item::kind)
            .joins(Item::shop)
            .joins(Shop::hot_items)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), joined);
        let rows = Item::query()
            .left_joins(Item::shop)
            .left_joins(Shop::hot_items)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 14);
        let mut rows = Item::query()
            .eager_load(Item::shop.eager_load(Shop::hot_items))
            .all()
            .on(db)
            .await
            .unwrap();
        rows.sort_by_key(|i| i.id);
        let read: Vec<Vec<String>> = rows
            .iter()
            .map(|i| {
                i.shop().map_or_else(Vec::new, |s| {
                    sorted(s.hot_items().iter().map(|h| h.name.clone()).collect())
                })
            })
            .collect();
        let (one, two) = (vec!["c", "h"], vec!["kc", "kh", "x"]);
        assert_eq!(
            read,
            [one.clone(), one, two.clone(), two.clone(), two, vec![]]
        );

        // The relation is back to its own table.
        let rows = Item::query()
            .joins(Item::hot_kids)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["c", "h", "h"]);
        let rows = Item::query()
            .left_joins(Item::hot_kids)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["c", "h", "h", "kc", "kc2", "kh", "x"]);
        let rows = Item::filter(Item::hot_kids.exists())
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["c", "h", "h"]);
        let rows = Item::filter(Item::hot_kids.missing())
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["kc", "kc2", "kh", "x"]);
        let mut rows = Item::query()
            .eager_load(Item::hot_kids)
            .all()
            .on(db)
            .await
            .unwrap();
        rows.sort_by_key(|i| i.id);
        let read: Vec<Vec<String>> = rows
            .iter()
            .map(|i| sorted(i.hot_kids().iter().map(|k| k.name.clone()).collect()))
            .collect();
        assert_eq!(read[..3], [vec!["kc", "kh"], vec!["kc2"], vec![]]);
        // As a subquery the condition is in its `WHERE`: only the hot ones, like a preload.
        let rows = Item::filter(Item::hot_kids.any(Item::name.ne("")))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["h"]);
        let rows = Item::filter(!Item::hot_kids.exists())
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["c", "kc", "kc2", "kh", "x"]);
        let rows = Item::query()
            .includes(Item::hot_kids)
            .order(Item::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let read: Vec<Vec<&str>> = rows
            .iter()
            .map(|i| i.hot_kids().iter().map(|k| k.name.as_str()).collect())
            .collect();
        assert_eq!(read[..3], [vec!["kh"], vec![], vec![]]);

        // In the middle of a `through`.
        let rows = Item::query()
            .joins(Item::hot_kid_parts)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["c", "h", "h"]);
        let rows = Item::filter(Item::hot_kid_parts.any(Part::name.ne("")))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(names(&rows), ["h"]);
        let mut rows = Item::query()
            .eager_load(Item::hot_kid_parts)
            .all()
            .on(db)
            .await
            .unwrap();
        rows.sort_by_key(|i| i.id);
        let read: Vec<Vec<String>> = rows
            .iter()
            .map(|i| sorted(i.hot_kid_parts().iter().map(|k| k.name.clone()).collect()))
            .collect();
        assert_eq!(read[..3], [vec!["pkc", "pkh"], vec!["pkc2"], vec![]]);
        let rows = Item::query()
            .includes(Item::hot_kid_parts)
            .order(Item::id)
            .all()
            .on(db)
            .await
            .unwrap();
        let read: Vec<Vec<&str>> = rows
            .iter()
            .map(|i| i.hot_kid_parts().iter().map(|k| k.name.as_str()).collect())
            .collect();
        assert_eq!(read[..3], [vec!["pkh"], vec![], vec![]]);
    }
}
