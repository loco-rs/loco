//! Keyset pagination (unit AR, D1307): SQL snapshots for both dialects, and the behaviour
//! against SQLite and (when `ORM_PG_URL` is set) Postgres: every page walk equals the
//! full ordered list cut into pages, for ascending and descending terms, nullable terms
//! with both NULL placements, three-term keysets and a cursor in the middle of a tie.
//! `docs/guide/querying.md` §6 shows the API (a compiled doctest).

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "ar_ks_items")]
pub struct Item {
    pub id: Id<Item>,
    pub score: i64,
    pub rank: Option<i64>,
    pub name: String,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE ar_ks_items (id INTEGER PRIMARY KEY AUTOINCREMENT, score INTEGER NOT NULL, \
     rank INTEGER, name TEXT NOT NULL)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS ar_ks_items",
    "CREATE TABLE ar_ks_items (id bigserial PRIMARY KEY, score bigint NOT NULL, rank bigint, \
     name text NOT NULL)",
];

fn sql(
    keyset: &Keyset<Item, (i64, Id<Item>)>,
    cursor: Option<(i64, Id<Item>)>,
    d: Dialect,
) -> String {
    Item::filter(Item::name.ne("x"))
        .keyset(keyset)
        .after(cursor)
        .limit(2)
        .into_query()
        .to_sql_inline(d)
        .unwrap()
}

#[test]
fn snapshots() {
    let desc = Keyset::by((Item::score.desc(), Item::id.desc()));
    let cursor = Some((5, Id::<Item>::from(9)));
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        // The same expanded form on both dialects, never a row-value comparison.
        let expected = r#"SELECT "ar_ks_items".* FROM "ar_ks_items" WHERE "ar_ks_items"."name" <> 'x' AND ("ar_ks_items"."score" < 5 OR ("ar_ks_items"."score" = 5 AND "ar_ks_items"."id" < 9)) ORDER BY "ar_ks_items"."score" DESC, "ar_ks_items"."id" DESC LIMIT 2"#;
        assert_eq!(sql(&desc, cursor, d), expected, "{d:?}");
        // The first page has no cursor condition.
        let text = sql(&desc, None, d);
        assert!(!text.contains(" OR "), "{text}");
        assert!(text
            .ends_with(r#"ORDER BY "ar_ks_items"."score" DESC, "ar_ks_items"."id" DESC LIMIT 2"#));
    }

    // A nullable term: NULLs last by default, written into ORDER BY; the cursor `Some`
    // also lets the NULL group follow, and a `None` cursor component leaves only the tie.
    let ranked = Keyset::by((Item::rank.asc(), Item::id.asc()));
    let q = |cursor: (Option<i64>, Id<Item>), d| {
        Item::query()
            .keyset(&ranked)
            .after(cursor)
            .into_query()
            .to_sql_inline(d)
            .unwrap()
    };
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let some = q((Some(3), Id::from(4)), d);
        assert!(
            some.ends_with(r#"WHERE ("ar_ks_items"."rank" > 3 OR "ar_ks_items"."rank" IS NULL OR ("ar_ks_items"."rank" = 3 AND "ar_ks_items"."id" > 4)) ORDER BY "ar_ks_items"."rank" ASC NULLS LAST, "ar_ks_items"."id" ASC"#),
            "{some}"
        );
        let none = q((None, Id::from(4)), d);
        assert!(
            none.ends_with(r#"WHERE "ar_ks_items"."rank" IS NULL AND "ar_ks_items"."id" > 4 ORDER BY "ar_ks_items"."rank" ASC NULLS LAST, "ar_ks_items"."id" ASC"#),
            "{none}"
        );
    }
    let first = Keyset::by((Item::rank.desc().nulls_first(), Item::id.asc()));
    let text = Item::query()
        .keyset(&first)
        .after((None, Id::<Item>::from(4)))
        .into_query()
        .to_sql_inline(Dialect::Postgres)
        .unwrap();
    assert!(
        text.ends_with(r#"WHERE ("ar_ks_items"."rank" IS NOT NULL OR ("ar_ks_items"."rank" IS NULL AND "ar_ks_items"."id" > 4)) ORDER BY "ar_ks_items"."rank" DESC NULLS FIRST, "ar_ks_items"."id" ASC"#),
        "{text}"
    );
}

#[test]
fn the_primary_key_is_required() {
    let no_key = Keyset::by((Item::score.desc(), Item::name.asc()));
    let text = Item::query()
        .keyset(&no_key)
        .into_query()
        .to_sql(Dialect::Postgres);
    let message = format!("{}", text.unwrap_err());
    assert!(message.contains("whole primary key"), "{message}");
    // A caller who knows `name` is unique says so.
    let by_name = Keyset::by_unique((Item::score.desc(), Item::name.asc()));
    assert!(Item::query()
        .keyset(&by_name)
        .into_query()
        .to_sql(Dialect::Postgres)
        .is_ok());
}

async fn rows(db: &Db) -> Result<Vec<Item>> {
    // Ties on score (2, 3 and 1), NULL and non-NULL ranks, ids in insertion order.
    let data: [(i64, Option<i64>); 11] = [
        (3, Some(1)),
        (1, None),
        (3, Some(1)),
        (2, Some(2)),
        (3, None),
        (2, None),
        (1, Some(2)),
        (3, Some(2)),
        (2, Some(1)),
        (1, None),
        (2, Some(2)),
    ];
    for (n, (score, rank)) in data.into_iter().enumerate() {
        let create = Item::new()
            .set(Item::score, score)
            .set(Item::name, format!("n{n}"));
        match rank {
            Some(rank) => create.set(Item::rank, rank).create().on(db).await?,
            None => create.create().on(db).await?,
        };
    }
    Item::query().order(Item::id).all().on(db).await
}

/// `key` sorts like the keyset: a list of components, each with its direction and
/// whether NULL sorts last.
fn sorted(mut all: Vec<Item>, by: impl Fn(&Item, &Item) -> std::cmp::Ordering) -> Vec<Item> {
    all.sort_by(|a, b| by(a, b));
    all
}

fn nulls_last_asc(a: Option<i64>, b: Option<i64>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

fn nulls_first_desc(a: Option<i64>, b: Option<i64>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => b.cmp(&a),
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, Some(_)) => std::cmp::Ordering::Less,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

async fn every_check(db: &Db) -> Result<()> {
    let all = rows(db).await?;
    let ids = |v: &[Item]| v.iter().map(|i| i.id).collect::<Vec<_>>();

    // Two terms, both descending, pages of 3: the walk is the whole list, once.
    let by_score = Keyset::by((Item::score.desc(), Item::id.desc()));
    let expected = sorted(all.clone(), |a, b| {
        b.score.cmp(&a.score).then(b.id.cmp(&a.id))
    });
    let mut walked = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let page = Item::query()
            .keyset(&by_score)
            .after(cursor)
            .limit(3)
            .page(|i| (i.score, i.id))
            .on(db)
            .await?;
        pages += 1;
        walked.extend(page.items.clone());
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(ids(&walked), ids(&expected));
    assert_eq!(pages, 4); // 11 rows in pages of 3; the last page holds 2 and has no next
                          // A limit that divides the rows evenly ends without an empty page.
    let page = Item::query()
        .keyset(&by_score)
        .limit(11)
        .page(|i| (i.score, i.id))
        .on(db)
        .await?;
    assert_eq!((page.items.len(), page.next), (11, None));

    // Mixed directions, ascending then descending.
    let mixed = Keyset::by((Item::score.asc(), Item::id.desc()));
    let expected = sorted(all.clone(), |a, b| {
        a.score.cmp(&b.score).then(b.id.cmp(&a.id))
    });
    let mut walked = Vec::new();
    let mut cursor = None;
    loop {
        let page = Item::filter(Item::name.ne("n4"))
            .keyset(&mixed)
            .after(cursor)
            .limit(2)
            .page(|i| (i.score, i.id))
            .on(db)
            .await?;
        walked.extend(page.items.clone());
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    let expected: Vec<Item> = expected.into_iter().filter(|i| i.name != "n4").collect();
    assert_eq!(
        ids(&walked),
        ids(&expected),
        "the filter stays under a keyset"
    );

    // A nullable term: NULLs last (the default) ascending, and NULLs first descending.
    let ranked = Keyset::by((Item::rank.asc(), Item::id.asc()));
    let expected = sorted(all.clone(), |a, b| {
        nulls_last_asc(a.rank, b.rank).then(a.id.cmp(&b.id))
    });
    for size in [1, 2, 4, 20] {
        let mut walked = Vec::new();
        let mut cursor = None;
        loop {
            let page = Item::query()
                .keyset(&ranked)
                .after(cursor)
                .limit(size)
                .page(|i| (i.rank, i.id))
                .on(db)
                .await?;
            walked.extend(page.items.clone());
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(ids(&walked), ids(&expected), "nulls last, pages of {size}");
    }
    let ranked = Keyset::by((Item::rank.desc().nulls_first(), Item::id.asc()));
    let expected = sorted(all.clone(), |a, b| {
        nulls_first_desc(a.rank, b.rank).then(a.id.cmp(&b.id))
    });
    for size in [1, 3, 5] {
        let mut walked = Vec::new();
        let mut cursor = None;
        loop {
            let page = Item::query()
                .keyset(&ranked)
                .after(cursor)
                .limit(size)
                .page(|i| (i.rank, i.id))
                .on(db)
                .await?;
            walked.extend(page.items.clone());
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(ids(&walked), ids(&expected), "nulls first, pages of {size}");
    }

    // Three terms, the middle one nullable.
    let three = Keyset::by((Item::score.desc(), Item::rank.asc(), Item::id.desc()));
    let expected = sorted(all.clone(), |a, b| {
        b.score
            .cmp(&a.score)
            .then(nulls_last_asc(a.rank, b.rank))
            .then(b.id.cmp(&a.id))
    });
    let mut walked = Vec::new();
    let mut cursor = None;
    loop {
        let page = Item::query()
            .keyset(&three)
            .after(cursor)
            .limit(2)
            .page(|i| (i.score, i.rank, i.id))
            .on(db)
            .await?;
        walked.extend(page.items.clone());
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(ids(&walked), ids(&expected));

    // `all` after a hand-made cursor in the middle of a tie (score 3 and 2 have several rows).
    let middle = Item::query()
        .keyset(&by_score)
        .after((2, all[3].id))
        .all()
        .on(db)
        .await?;
    let expected: Vec<Item> = sorted(all.clone(), |a, b| {
        b.score.cmp(&a.score).then(b.id.cmp(&a.id))
    })
    .into_iter()
    .filter(|i| i.score < 2 || (i.score == 2 && i.id < all[3].id))
    .collect();
    assert_eq!(ids(&middle), ids(&expected));

    // A row inserted behind the cursor between pages changes nothing ahead of it (OFFSET would
    // repeat a row).
    let first = Item::query()
        .keyset(&by_score)
        .limit(3)
        .page(|i| (i.score, i.id))
        .on(db)
        .await?;
    Item::new()
        .set(Item::score, 99)
        .set(Item::name, "late")
        .create()
        .on(db)
        .await?;
    let second = Item::query()
        .keyset(&by_score)
        .after(first.next)
        .limit(3)
        .page(|i| (i.score, i.id))
        .on(db)
        .await?;
    let overlap = second
        .items
        .iter()
        .any(|row| first.items.iter().any(|f| f.id == row.id));
    assert!(!overlap);
    Ok(())
}

#[tokio::test]
async fn keyset_walks_equal_the_ordered_list() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        raw::execute("DROP TABLE ar_ks_items").run().on(&db).await?;
    }
    Ok(())
}
