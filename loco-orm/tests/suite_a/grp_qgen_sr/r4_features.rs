//! `where_test` and `update_all` needs of unit R4 (D175): `Query::to_sql_inline`, `update_all`
//! over groups and over joins (`UPDATE .. FROM`), `joined`, `coalesce_of`, row values,
//! `invert_where`. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always
//! and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §79 is `guide_inline_and_grouped`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::Dialect;

#[model(table_name = "r4_items")]
#[has_many(tags: Tag, foreign_key = item_id)]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub score: i32,
}

#[model(table_name = "r4_tags")]
#[belongs_to(item: Item)]
pub struct Tag {
    pub id: Id<Tag>,
    pub item_id: Id<Item>,
    pub label: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE r4_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, score INTEGER NOT NULL)",
    "CREATE TABLE r4_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, item_id INTEGER NOT NULL, label TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS r4_tags",
    "DROP TABLE IF EXISTS r4_items",
    "CREATE TABLE r4_items (id bigserial PRIMARY KEY, name text NOT NULL, score integer NOT NULL)",
    "CREATE TABLE r4_tags (id bigserial PRIMARY KEY, item_id bigint NOT NULL, label text NOT NULL)",
];

/// Rails `to_sql`: literals in place of the placeholders.
fn snapshots() {
    let both = |query: &Query<Item>, sqlite: &str, postgres: &str| {
        assert_eq!(query.to_sql_inline(Dialect::Sqlite).unwrap(), sqlite);
        assert_eq!(query.to_sql_inline(Dialect::Postgres).unwrap(), postgres);
    };
    let plain = r#"SELECT "r4_items".* FROM "r4_items" WHERE "r4_items"."name" = 'O''Brien' AND "r4_items"."score" IN (1, 2)"#;
    both(
        &Item::filter(Item::name.eq("O'Brien") & Item::score.in_list([1, 2])),
        plain,
        plain,
    );
    // `invert_where`: every condition negated as one.
    let inverted = r#"SELECT "r4_items".* FROM "r4_items" WHERE NOT ("r4_items"."name" = 'Tea' AND "r4_items"."score" = 3)"#;
    both(
        &Item::filter(Item::name.eq("Tea") & Item::score.eq(3)).invert_where(),
        inverted,
        inverted,
    );
    // Row values.
    let rows = r#"SELECT "r4_items".* FROM "r4_items" WHERE ("r4_items"."name", "r4_items"."score") IN (('Tea', 1), ('Mug', 2))"#;
    both(
        &Item::filter(
            (Item::name, Item::score).in_list([("Tea".to_owned(), 1), ("Mug".to_owned(), 2)]),
        ),
        rows,
        rows,
    );
    // One tuple is Rails' `a = ? AND b = ?`, binds in column order; `NOT IN` negates it as one.
    let one = r#"SELECT "r4_items".* FROM "r4_items" WHERE "r4_items"."name" = 'Tea' AND "r4_items"."score" = 1"#;
    both(
        &Item::filter((Item::name, Item::score).in_list([("Tea".to_owned(), 1)])),
        one,
        one,
    );
    let not_one = r#"SELECT "r4_items".* FROM "r4_items" WHERE NOT ("r4_items"."name" = 'Tea' AND "r4_items"."score" = 1)"#;
    both(
        &Item::filter((Item::name, Item::score).not_in_list([("Tea".to_owned(), 1)])),
        not_one,
        not_one,
    );
}

/// The statements the block sent, in order.
async fn sent<T>(
    log: &Arc<Mutex<Vec<String>>>,
    block: impl std::future::Future<Output = Result<T>>,
) -> Result<(T, Vec<String>)> {
    log.lock().unwrap().clear();
    let value = block.await?;
    Ok((value, log.lock().unwrap().clone()))
}

/// Rails `Item.where(..).update_all(..)` over groups and over joins.
async fn guide_inline_and_grouped(
    db: &Db,
    log: &Arc<Mutex<Vec<String>>>,
    dialect: Dialect,
) -> Result<()> {
    // `to_sql` with literals: for logs and tests.
    let sql = Item::filter(Item::name.eq("Tea")).to_sql_inline(dialect)?;
    assert_eq!(
        sql,
        r#"SELECT "r4_items".* FROM "r4_items" WHERE "r4_items"."name" = 'Tea'"#
    );

    // `group(:id).having("MAX(score) >= 3").update_all(name: "kept")`: the groups that survive.
    let ids: Vec<Id<Item>> = Item::query().select(Item::id).all().on(db).await?;
    let (n, statements) = Box::pin(sent(log, async {
        Item::filter(Item::id.in_list(ids.clone()))
            .group(Item::id)
            .having(max(Item::score).ge(3))
            .change()
            .set(Item::name, "kept")
            .update_all()
            .on(db)
            .await
    }))
    .await?;
    assert_eq!(n, 2);
    let placeholder = if dialect == Dialect::Sqlite { "?" } else { "$" };
    assert!(
        statements[0].starts_with(r#"UPDATE "r4_items" SET "name" = "#),
        "{statements:?}"
    );
    assert!(
        statements[0]
            .contains(r#"WHERE "r4_items"."id" IN (SELECT "r4_items"."id" FROM "r4_items" WHERE "#),
        "{statements:?}"
    );
    assert!(
        statements[0].contains(r#"GROUP BY "r4_items"."id" HAVING MAX("r4_items"."score") >= "#),
        "{statements:?}"
    );
    assert!(statements[0].contains(placeholder));
    assert_eq!(Item::filter(Item::name.eq("kept")).count().on(db).await?, 2);

    // `Tag.joins(:item).update_all("label = items.name")`: a SET value reads the joined table.
    let (n, statements) = Box::pin(sent(log, async {
        Tag::query()
            .joins(Tag::item)
            .all_rows()
            .change()
            .set(Tag::label, joined::<Tag, _>(Item::name))
            .update_all()
            .on(db)
            .await
    }))
    .await?;
    assert_eq!(n, 3);
    let alias = if dialect == Dialect::Sqlite {
        r#"UPDATE "r4_tags" AS "__active_record_update_alias" SET "label" = "r4_items"."name" FROM "r4_tags" INNER JOIN "r4_items" ON "r4_items"."id" = "r4_tags"."item_id" WHERE "r4_tags"."id" = "__active_record_update_alias"."id""#
    } else {
        r#"UPDATE "r4_tags" "__active_record_update_alias" SET "label" = "r4_items"."name" FROM "r4_tags" INNER JOIN "r4_items" ON "r4_items"."id" = "r4_tags"."item_id" WHERE "r4_tags"."id" = "__active_record_update_alias"."id""#
    };
    assert_eq!(statements, [alias]);
    let labels: Vec<String> = Tag::query()
        .select(Tag::label)
        .order(Tag::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(labels, ["Tea", "kept", "kept"]);

    // `COALESCE(a, b)` of two expressions.
    let both = coalesce_of(Tag::label, Item::name);
    let _ = joined::<Tag, _>(both);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str], dialect: Dialect) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));
    let mut items = Vec::new();
    for (name, score) in [("Tea", 1), ("Coffee", 5), ("Mug", 9)] {
        items.push(
            Item::new()
                .set(Item::name, name)
                .set(Item::score, score)
                .create()
                .on(db)
                .await?,
        );
    }
    for (item, label) in [(0, "a"), (1, "b"), (2, "c")] {
        Tag::new()
            .set(Tag::item_id, items[item].id)
            .set(Tag::label, label)
            .create()
            .on(db)
            .await?;
    }
    snapshots();
    Box::pin(guide_inline_and_grouped(db, &log, dialect)).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL, Dialect::Sqlite)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("r4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL, Dialect::Postgres)).await?;
    raw::execute("DROP TABLE r4_tags").run().on(&db).await?;
    raw::execute("DROP TABLE r4_items").run().on(&db).await?;
    Ok(())
}
