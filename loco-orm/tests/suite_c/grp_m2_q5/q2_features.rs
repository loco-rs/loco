//! Query features of D79: SQL snapshots for SQLite and Postgres, and the same
//! constructs run against SQLite always and Postgres when `ORM_PG_URL` is set. The
//! examples of `docs/guide/querying.md` §31 onwards are the `guide_*` functions
//! here, verbatim. The compile-time halves are `tests/ui/q2_*.rs`.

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
use loco_orm::sql::*;
use loco_orm::Dialect;

#[model(table_name = "q2_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "q2_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub parent_id: Option<Id<Item>>,
    pub name: String,
    pub price: i32,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE q2_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE q2_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES q2_shops(id), parent_id INTEGER, \
     name TEXT NOT NULL, price INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS q2_items",
    "DROP TABLE IF EXISTS q2_shops",
    "CREATE TABLE q2_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE q2_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES q2_shops(id), parent_id bigint, \
     name text NOT NULL, price integer NOT NULL)",
];

const COLS: &str = r#""q2_items"."id", "q2_items"."shop_id", "q2_items"."parent_id", "q2_items"."name", "q2_items"."price""#;

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(Error::Unsupported { feature, .. }) => format!("Unsupported: {feature}"),
        Err(other) => format!("error: {other}"),
    })
}

/// Both renderings of a statement; `{ITEM}` in the expectation is the plain select
/// of `Item` and `{COLS}` its select list.
#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    let item = format!(r#"SELECT {COLS} FROM "q2_items""#);
    let fill = |text: &str| text.replace("{ITEM}", &item).replace("{COLS}", COLS);
    let (sqlite, postgres) = (fill(sqlite), fill(postgres));
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

async fn names(query: Query<Item>, db: &Db) -> Result<Vec<String>> {
    query.order(Item::id).select(Item::name).all().on(db).await
}

/// Tea (40) > Green tea (55) > Sencha (70); Coffee (90); Mug (60) in the other shop.
async fn seed(db: &Db, ddl: &[&str]) -> Result<(Shop, Shop)> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    let tea = Item::new()
        .set(Item::shop_id, north.id)
        .set(Item::name, "Tea")
        .set(Item::price, 40)
        .create()
        .on(db)
        .await?;
    let green = Item::new()
        .set(Item::shop_id, north.id)
        .set(Item::parent_id, tea.id)
        .set(Item::name, "Green tea")
        .set(Item::price, 55)
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::shop_id, north.id)
        .set(Item::parent_id, green.id)
        .set(Item::name, "Sencha")
        .set(Item::price, 70)
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::shop_id, north.id)
        .set(Item::name, "Coffee")
        .set(Item::price, 90)
        .create()
        .on(db)
        .await?;
    Item::new()
        .set(Item::shop_id, south.id)
        .set(Item::name, "Mug")
        .set(Item::price, 60)
        .create()
        .on(db)
        .await?;
    Ok((north, south))
}

// -- 1: BETWEEN and the constants ------------------------------------------------

#[test]
fn between_snapshots() {
    snap(
        "between",
        |d| Item::filter(Item::price.between(50, 70)).to_sql(d),
        r#"{ITEM} WHERE "q2_items"."price" BETWEEN ? AND ?"#,
        r#"{ITEM} WHERE "q2_items"."price" BETWEEN $1 AND $2"#,
    );
    snap(
        "not between",
        |d| Item::filter(!Item::price.between(50, 70)).to_sql(d),
        r#"{ITEM} WHERE NOT ("q2_items"."price" BETWEEN ? AND ?)"#,
        r#"{ITEM} WHERE NOT ("q2_items"."price" BETWEEN $1 AND $2)"#,
    );
    snap(
        "between beside or",
        |d| Item::filter(Item::price.between(50, 70) | Item::name.eq("Tea")).to_sql(d),
        r#"{ITEM} WHERE (("q2_items"."price" BETWEEN ? AND ?) OR "q2_items"."name" = ?)"#,
        r#"{ITEM} WHERE (("q2_items"."price" BETWEEN $1 AND $2) OR "q2_items"."name" = $3)"#,
    );
    snap(
        "having never",
        |d| {
            Item::query()
                .group(Item::shop_id)
                .having(Cond::<Item>::never())
                .select(Item::shop_id)
                .to_sql(d)
        },
        r#"SELECT "q2_items"."shop_id" FROM "q2_items" GROUP BY "q2_items"."shop_id" HAVING FALSE"#,
        r#"SELECT "q2_items"."shop_id" FROM "q2_items" GROUP BY "q2_items"."shop_id" HAVING FALSE"#,
    );
    snap(
        "case over a constant",
        |d| {
            Item::query()
                .select(case().when(Cond::<Item>::always(), Item::price).end())
                .to_sql(d)
        },
        r#"SELECT (CASE WHEN (TRUE) THEN "q2_items"."price" END) FROM "q2_items""#,
        r#"SELECT (CASE WHEN (TRUE) THEN "q2_items"."price" END) FROM "q2_items""#,
    );
}

async fn between_checks(db: &Db) -> Result<()> {
    let mid = names(Item::filter(Item::price.between(55, 70)), db).await?;
    assert_eq!(mid, ["Green tea", "Sencha", "Mug"]);
    let outside = names(Item::filter(!Item::price.between(55, 70)), db).await?;
    assert_eq!(outside, ["Tea", "Coffee"]);
    // The constants are keywords the database evaluates.
    let none = Item::query()
        .group(Item::shop_id)
        .having(Cond::<Item>::never())
        .select(Item::shop_id)
        .all()
        .on(db)
        .await?;
    assert!(none.is_empty());
    let all = Item::query()
        .order(Item::id)
        .select(case().when(Cond::<Item>::always(), Item::price).end())
        .all()
        .on(db)
        .await?;
    assert_eq!(all, [Some(40), Some(55), Some(70), Some(90), Some(60)]);
    Ok(())
}

// -- 2: CASE with an operand ------------------------------------------------------

#[test]
fn case_of_snapshots() {
    snap(
        "case_of / otherwise",
        |d| {
            Item::query()
                .select(
                    case_of(Item::name)
                        .when("Tea", 1)
                        .when("Mug", 2)
                        .otherwise(0),
                )
                .to_sql(d)
        },
        r#"SELECT CASE "q2_items"."name" WHEN ? THEN ? WHEN ? THEN ? ELSE ? END FROM "q2_items""#,
        r#"SELECT CASE "q2_items"."name" WHEN $1 THEN $2 WHEN $3 THEN $4 ELSE $5 END FROM "q2_items""#,
    );
    snap(
        "case_of / end, expression operand, candidate and value, in a filter",
        |d| {
            Item::filter(
                case_of(Item::price + 5)
                    .when(Item::price, Item::name)
                    .when(60, "sixty")
                    .end()
                    .eq("sixty"),
            )
            .to_sql(d)
        },
        r#"{ITEM} WHERE (CASE ("q2_items"."price" + ?) WHEN "q2_items"."price" THEN "q2_items"."name" WHEN ? THEN ? END) = ?"#,
        r#"{ITEM} WHERE (CASE ("q2_items"."price" + $1) WHEN "q2_items"."price" THEN "q2_items"."name" WHEN $2 THEN $3 END) = $4"#,
    );
}

async fn case_of_checks(db: &Db) -> Result<()> {
    let codes = Item::query()
        .order(Item::id)
        .select(
            case_of(Item::name)
                .when("Tea", 1)
                .when("Mug", 2)
                .otherwise(0),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(codes, [1, 0, 0, 0, 2]);

    // No ELSE: NULL when no candidate matches, so the type is an `Option`.
    let labels: Vec<Option<String>> = Item::query()
        .order(Item::id)
        .select(
            case_of(Item::price)
                .when(40, "forty")
                .when(90, "ninety")
                .end(),
        )
        .all()
        .on(db)
        .await?;
    let labels: Vec<Option<&str>> = labels.iter().map(Option::as_deref).collect();
    assert_eq!(labels, [Some("forty"), None, None, Some("ninety"), None]);

    // An expression operand and an expression candidate; the result is compared.
    let sixty = names(
        Item::filter(
            case_of(Item::price + 5)
                .when(Item::price, Item::name)
                .when(60, "sixty")
                .end()
                .eq("sixty"),
        ),
        db,
    )
    .await?;
    assert_eq!(sixty, ["Green tea"]);

    // A NULL operand matches no candidate, a NULL one included.
    let roots = Item::query()
        .order(Item::id)
        .select(
            case_of(Item::parent_id)
                .when(Id::<Item>::new(1), "child of tea")
                .otherwise("other"),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(roots, ["other", "child of tea", "other", "other", "other"]);
    Ok(())
}

async fn guide_case_of(db: &Db) -> Result<()> {
    let codes: Vec<(String, i32)> = Item::query()
        .select((
            Item::name,
            case_of(Item::name)
                .when("Tea", 1)
                .when("Mug", 2)
                .otherwise(0),
        ))
        .all()
        .on(db)
        .await?;
    // Without `otherwise` the value is NULL when no candidate matches.
    let labels: Vec<Option<String>> = Item::query()
        .select(case_of(Item::price).when(40, "forty").end())
        .all()
        .on(db)
        .await?;
    assert_eq!((codes.len(), labels.len()), (5, 5));
    Ok(())
}

// -- 3: arithmetic on an average --------------------------------------------------

#[test]
fn avg_math_snapshots() {
    snap(
        "avg * 2",
        |d| Item::query().select(avg(Item::price) * 2.0).to_sql(d),
        r#"SELECT CAST(AVG("q2_items"."price") AS DOUBLE PRECISION) * ? FROM "q2_items""#,
        r#"SELECT CAST(AVG("q2_items"."price") AS DOUBLE PRECISION) * $1 FROM "q2_items""#,
    );
    snap(
        "avg - 1",
        |d| Item::query().select(avg(Item::price) - 1.0).to_sql(d),
        r#"SELECT CAST(AVG("q2_items"."price") AS DOUBLE PRECISION) - ? FROM "q2_items""#,
        r#"SELECT CAST(AVG("q2_items"."price") AS DOUBLE PRECISION) - $1 FROM "q2_items""#,
    );
}

async fn avg_math_checks(db: &Db) -> Result<()> {
    // (40 + 55 + 70 + 90 + 60) / 5 = 63.
    let doubled = Item::query()
        .select(avg(Item::price) * 2.0)
        .one()
        .on(db)
        .await?;
    let halved = Item::query()
        .select(avg(Item::price) / 2.0)
        .one()
        .on(db)
        .await?;
    let less = Item::query()
        .select(avg(Item::price) - 1.0)
        .one()
        .on(db)
        .await?;
    assert_eq!(
        (doubled, halved, less),
        (Some(126.0), Some(31.5), Some(62.0))
    );
    Ok(())
}

// -- 4: a set operation with nothing after it is the compound itself ----------------

#[test]
fn bare_union_snapshots() {
    snap(
        "union with no clause of its own",
        |d| {
            Item::filter(Item::price.lt(50))
                .union(Item::filter(Item::price.gt(80)))
                .to_sql(d)
        },
        r#"{ITEM} WHERE "q2_items"."price" < ? UNION {ITEM} WHERE "q2_items"."price" > ?"#,
        r#"{ITEM} WHERE "q2_items"."price" < $1 UNION ({ITEM} WHERE "q2_items"."price" > $2)"#,
    );
    snap(
        "a clause on the result needs the derived table",
        |d| {
            Item::filter(Item::price.lt(50))
                .union_all(Item::filter(Item::price.gt(80)))
                .order(Item::price.desc())
                .to_sql(d)
        },
        r#"SELECT {COLS} FROM ({ITEM} WHERE "q2_items"."price" < ? UNION ALL {ITEM} WHERE "q2_items"."price" > ?) AS "q2_items" ORDER BY "q2_items"."price" DESC"#,
        r#"SELECT {COLS} FROM ({ITEM} WHERE "q2_items"."price" < $1 UNION ALL ({ITEM} WHERE "q2_items"."price" > $2)) AS "q2_items" ORDER BY "q2_items"."price" DESC"#,
    );
    snap(
        "a union as an arm of an intersect keeps its grouping",
        |d| {
            Item::filter(Item::price.lt(50))
                .union(Item::filter(Item::price.gt(80)))
                .intersect(Item::filter(Item::price.gt(60)))
                .to_sql(d)
        },
        r#"SELECT * FROM ({ITEM} WHERE "q2_items"."price" < ? UNION {ITEM} WHERE "q2_items"."price" > ?) AS "__set0" INTERSECT {ITEM} WHERE "q2_items"."price" > ?"#,
        r#"SELECT * FROM ({ITEM} WHERE "q2_items"."price" < $1 UNION ({ITEM} WHERE "q2_items"."price" > $2)) AS "__set0" INTERSECT ({ITEM} WHERE "q2_items"."price" > $3)"#,
    );
}

async fn bare_union_checks(db: &Db) -> Result<()> {
    let cheap = Item::filter(Item::price.lt(50));
    let dear = Item::filter(Item::price.gt(80));
    let mut ends: Vec<String> = cheap
        .clone()
        .union(dear.clone())
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|item| item.name)
        .collect();
    ends.sort();
    assert_eq!(ends, ["Coffee", "Tea"]);
    // The same compound as a subquery, counted, and under an intersect.
    assert_eq!(cheap.clone().union(dear.clone()).count().on(db).await?, 2);
    let within =
        Item::filter(Item::id.in_query(cheap.clone().union(dear.clone()).select(Item::id)));
    assert_eq!(names(within, db).await?, ["Tea", "Coffee"]);
    let both = cheap
        .union(dear)
        .intersect(Item::filter(Item::price.gt(60)))
        .all()
        .on(db)
        .await?;
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].name, "Coffee");
    Ok(())
}

// -- 5: common tables: no column list when the select names its columns; UNION -----

/// Common table: the cheap items, under the names the select already gives.
#[model(table_name = "q2_cheap")]
pub struct Cheap {
    #[primary_key]
    pub id: Id<Item>,
    pub name: String,
}

/// Common table: an item and what it costs, a name the select does not give.
#[model(table_name = "q2_priced")]
pub struct Priced {
    #[primary_key]
    pub id: Id<Item>,
    pub cost: i32,
}

/// Common table: an item and the item above it.
#[model(table_name = "q2_lineage")]
pub struct Lineage {
    #[primary_key]
    pub id: Id<Item>,
    pub parent_id: Option<Id<Item>>,
}

fn lineage_of(name: &str) -> Query<Lineage> {
    Query::<Lineage>::recursive_cte_distinct(
        Item::filter(Item::name.eq(name)).select((Item::id, Item::parent_id)),
        |line| {
            line.join_on::<Item, _, _>(Lineage::parent_id.eq(Item::id))
                .select((Item::id, Item::parent_id))
        },
    )
}

#[test]
fn common_table_snapshots() {
    snap(
        "the select names the columns: no column list",
        |d| {
            Query::<Cheap>::cte(Item::filter(Item::price.lt(60)).select((Item::id, Item::name)))
                .to_sql(d)
        },
        r#"WITH "q2_cheap" AS (SELECT "q2_items"."id", "q2_items"."name" FROM "q2_items" WHERE "q2_items"."price" < ?) SELECT "q2_cheap"."id", "q2_cheap"."name" FROM "q2_cheap""#,
        r#"WITH "q2_cheap" AS (SELECT "q2_items"."id", "q2_items"."name" FROM "q2_items" WHERE "q2_items"."price" < $1) SELECT "q2_cheap"."id", "q2_cheap"."name" FROM "q2_cheap""#,
    );
    snap(
        "another name: the column list renames",
        |d| Query::<Priced>::cte(Item::query().select((Item::id, Item::price))).to_sql(d),
        r#"WITH "q2_priced" ("id", "cost") AS (SELECT "q2_items"."id", "q2_items"."price" FROM "q2_items") SELECT "q2_priced"."id", "q2_priced"."cost" FROM "q2_priced""#,
        r#"WITH "q2_priced" ("id", "cost") AS (SELECT "q2_items"."id", "q2_items"."price" FROM "q2_items") SELECT "q2_priced"."id", "q2_priced"."cost" FROM "q2_priced""#,
    );
    snap(
        "an alias gives the name: no column list",
        |d| {
            Query::<Priced>::cte(Item::query().select((Item::id, Item::price.as_(Priced::cost))))
                .to_sql(d)
        },
        r#"WITH "q2_priced" AS (SELECT "q2_items"."id", "q2_items"."price" AS "cost" FROM "q2_items") SELECT "q2_priced"."id", "q2_priced"."cost" FROM "q2_priced""#,
        r#"WITH "q2_priced" AS (SELECT "q2_items"."id", "q2_items"."price" AS "cost" FROM "q2_items") SELECT "q2_priced"."id", "q2_priced"."cost" FROM "q2_priced""#,
    );
    snap(
        "recursive, duplicates dropped",
        |d| lineage_of("Sencha").to_sql(d),
        r#"WITH RECURSIVE "q2_lineage" AS (SELECT "q2_items"."id", "q2_items"."parent_id" FROM "q2_items" WHERE "q2_items"."name" = ? UNION SELECT "q2_items"."id", "q2_items"."parent_id" FROM "q2_lineage" INNER JOIN "q2_items" ON "q2_lineage"."parent_id" = "q2_items"."id") SELECT "q2_lineage"."id", "q2_lineage"."parent_id" FROM "q2_lineage""#,
        r#"WITH RECURSIVE "q2_lineage" AS (SELECT "q2_items"."id", "q2_items"."parent_id" FROM "q2_items" WHERE "q2_items"."name" = $1 UNION (SELECT "q2_items"."id", "q2_items"."parent_id" FROM "q2_lineage" INNER JOIN "q2_items" ON "q2_lineage"."parent_id" = "q2_items"."id")) SELECT "q2_lineage"."id", "q2_lineage"."parent_id" FROM "q2_lineage""#,
    );
}

async fn common_table_checks(db: &Db) -> Result<()> {
    let cheap =
        Query::<Cheap>::cte(Item::filter(Item::price.lt(60)).select((Item::id, Item::name)));
    let mut found: Vec<String> = cheap
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|c| c.name)
        .collect();
    found.sort();
    assert_eq!(found, ["Green tea", "Tea"]);
    let priced =
        Query::<Priced>::cte(Item::query().select((Item::id, Item::price.as_(Priced::cost))));
    assert_eq!(priced.filter(Priced::cost.gt(60)).count().on(db).await?, 2);
    // Sencha, its parent and its grandparent.
    let line = lineage_of("Sencha");
    assert_eq!(line.clone().count().on(db).await?, 3);
    let above = Item::query()
        .with_cte(&line)
        .join_on::<Lineage, _, _>(Lineage::id.eq(Item::id));
    let above: Vec<String> = above
        .order(Item::id)
        .select(Item::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(above, ["Tea", "Green tea", "Sencha"]);
    // The common table read by name inside a subquery, defined on the statement.
    let within = Item::query()
        .with_cte(&line)
        .filter(Item::id.in_query(Lineage::query().select(Lineage::id)));
    assert_eq!(names(within, db).await?, ["Tea", "Green tea", "Sencha"]);
    Ok(())
}

// -- 6: table aliases: a table read twice -------------------------------------------

alias!(
    /// The item above an item.
    pub Parent = Item as "parents"
);
alias!(pub Grand = Item as "grands");

#[test]
fn alias_snapshots() {
    snap(
        "self-join through an alias",
        |d| {
            Item::query()
                .join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
                .select((Item::name, Parent::col(Item::name)))
                .to_sql(d)
        },
        r#"SELECT "q2_items"."name", "parents"."name" FROM "q2_items" INNER JOIN "q2_items" AS "parents" ON "q2_items"."parent_id" = "parents"."id""#,
        r#"SELECT "q2_items"."name", "parents"."name" FROM "q2_items" INNER JOIN "q2_items" AS "parents" ON "q2_items"."parent_id" = "parents"."id""#,
    );
    snap(
        "left join, filter and order on the alias",
        |d| {
            Item::query()
                .left_join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
                .filter(Parent::col(Item::price).lt(50))
                .order(Parent::col(Item::name))
                .to_sql(d)
        },
        r#"{ITEM} LEFT OUTER JOIN "q2_items" AS "parents" ON "q2_items"."parent_id" = "parents"."id" WHERE "parents"."price" < ? ORDER BY "parents"."name" ASC"#,
        r#"{ITEM} LEFT OUTER JOIN "q2_items" AS "parents" ON "q2_items"."parent_id" = "parents"."id" WHERE "parents"."price" < $1 ORDER BY "parents"."name" ASC"#,
    );
}

async fn alias_checks(db: &Db) -> Result<()> {
    let pairs: Vec<(String, String)> = Item::query()
        .join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
        .order(Item::id)
        .select((Item::name, Parent::col(Item::name)))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        pairs,
        [
            ("Green tea".to_string(), "Tea".to_string()),
            ("Sencha".to_string(), "Green tea".to_string())
        ]
    );
    // A left-joined alias reads as nullable.
    let with_parent: Vec<(String, Option<String>)> = Item::query()
        .left_join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
        .order(Item::id)
        .select((Item::name, Parent::col(Item::name)))
        .all()
        .on(db)
        .await?;
    assert_eq!(with_parent.len(), 5);
    assert_eq!(with_parent[0], ("Tea".to_string(), None));
    assert_eq!(
        with_parent[2],
        ("Sencha".to_string(), Some("Green tea".to_string()))
    );
    // Whole rows, filtered on the alias: the items whose parent is cheap.
    let under_cheap = Item::query()
        .join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
        .filter(Parent::col(Item::price).lt(50))
        .all()
        .on(db)
        .await?;
    assert_eq!(under_cheap.len(), 1);
    assert_eq!(under_cheap[0].name, "Green tea");
    // Two aliases of one table.
    let grand: Vec<(String, String)> = Item::query()
        .join_as::<Parent, _, _>(Item::parent_id.eq(Parent::col(Item::id)))
        .join_as::<Grand, _, _>(Parent::col(Item::parent_id).eq(Grand::col(Item::id)))
        .select((Item::name, Grand::col(Item::name)))
        .all()
        .on(db)
        .await?;
    assert_eq!(grand, [("Sencha".to_string(), "Tea".to_string())]);
    guide_alias(db).await
}

/// docs/guide/querying.md §31.
async fn guide_alias(db: &Db) -> Result<()> {
    alias!(pub Above = Item as "above");

    // Every item with the name of the item above it, if there is one.
    let rows: Vec<(String, Option<String>)> = Item::query()
        .left_join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
        .order(Item::name)
        .select((Item::name, Above::col(Item::name)))
        .all()
        .on(db)
        .await?;
    // Items that cost more than the item above them.
    let dearer = Item::query()
        .join_as::<Above, _, _>(Item::parent_id.eq(Above::col(Item::id)))
        .filter(Item::price.gt(Above::col(Item::price)))
        .count()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 5);
    assert_eq!(dearer, 2);
    Ok(())
}

// -- 7: a select with no FROM, and a select as one value ----------------------------

/// The names of a row of answers.
#[model(table_name = "q2_found")]
pub struct Found {
    #[primary_key]
    pub id: Id<Item>,
    pub any: bool,
}

#[test]
fn tableless_and_scalar_snapshots() {
    snap(
        "EXISTS as a value, no FROM",
        |d| select(exists(Item::filter(Item::price.gt(80)))).to_sql(d),
        r#"SELECT EXISTS(SELECT 1 FROM "q2_items" WHERE "q2_items"."price" > ?)"#,
        r#"SELECT EXISTS(SELECT 1 FROM "q2_items" WHERE "q2_items"."price" > $1)"#,
    );
    snap(
        "two values, one named",
        |d| select((exists(Item::query()).as_(Found::any), val(1_i32))).to_sql(d),
        r#"SELECT EXISTS(SELECT 1 FROM "q2_items") AS "any", ?"#,
        r#"SELECT EXISTS(SELECT 1 FROM "q2_items") AS "any", $1"#,
    );
    snap(
        "compared with a scalar subquery",
        |d| {
            let mug = Item::filter(Item::name.eq("Mug")).select(Item::price);
            Item::filter(Item::price.gt(mug.scalar())).to_sql(d)
        },
        r#"{ITEM} WHERE "q2_items"."price" > (SELECT "q2_items"."price" FROM "q2_items" WHERE "q2_items"."name" = ?)"#,
        r#"{ITEM} WHERE "q2_items"."price" > (SELECT "q2_items"."price" FROM "q2_items" WHERE "q2_items"."name" = $1)"#,
    );
    snap(
        "an aggregate subquery, selected",
        |d| {
            let dearest = Item::query().select(max(Item::price));
            Item::query()
                .select((Item::name, dearest.scalar()))
                .to_sql(d)
        },
        r#"SELECT "q2_items"."name", (SELECT MAX("q2_items"."price") FROM "q2_items") FROM "q2_items""#,
        r#"SELECT "q2_items"."name", (SELECT MAX("q2_items"."price") FROM "q2_items") FROM "q2_items""#,
    );
}

async fn tableless_and_scalar_checks(db: &Db) -> Result<()> {
    // A condition is nullable as a value, so it reads as `Option<bool>`.
    let over = |n: i32| select(exists(Item::filter(Item::price.gt(n))));
    assert_eq!(over(80).one().on(db).await?, Some(true));
    assert_eq!(over(100).one().on(db).await?, Some(false));
    let (any, none) = select((
        exists(Item::query()),
        exists(Item::filter(Item::name.eq("Cocoa"))),
    ))
    .one()
    .on(db)
    .await?;
    assert_eq!((any, none), (Some(true), Some(false)));

    let mug = Item::filter(Item::name.eq("Mug")).select(Item::price);
    let dearer = Item::filter(Item::price.gt(mug.scalar())).order(Item::id);
    assert_eq!(names(dearer, db).await?, ["Sencha", "Coffee"]);
    // An aggregate select is one value too; here the dearest item.
    let dearest = Item::query().select(max(Item::price));
    let top = Item::filter(Item::price.eq(dearest.clone().scalar()));
    assert_eq!(names(top, db).await?, ["Coffee"]);
    // No row: the value is NULL, and the comparison matches nothing.
    let nothing = Item::filter(Item::name.eq("Cocoa")).select(Item::price);
    let unknown = Item::filter(Item::price.gt(nothing.clone().scalar()));
    assert!(names(unknown, db).await?.is_empty());
    // Selected, it is nullable.
    let beside: Vec<(String, Option<i32>)> = Item::query()
        .order(Item::id)
        .limit(1)
        .select((Item::name, dearest.scalar()))
        .all()
        .on(db)
        .await?;
    assert_eq!(beside, [("Tea".to_string(), Some(90))]);
    let absent: Option<i32> = select(nothing.scalar()).one().on(db).await?;
    assert_eq!(absent, None);
    guide_scalar(db).await
}

/// docs/guide/querying.md §32.
async fn guide_scalar(db: &Db) -> Result<()> {
    // Is there anything over 80? One statement, no table of its own.
    let any: Option<bool> = select(exists(Item::filter(Item::price.gt(80))))
        .one()
        .on(db)
        .await?;
    // Items that cost more than the Mug does.
    let mug = Item::filter(Item::name.eq("Mug")).select(Item::price);
    let dearer = Item::filter(Item::price.gt(mug.scalar()))
        .count()
        .on(db)
        .await?;
    assert_eq!(any, Some(true));
    assert_eq!(dearer, 2);
    Ok(())
}

// -- both dialects ---------------------------------------------------------------

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let (_north, _south) = seed(db, ddl).await?;
    between_checks(db).await?;
    case_of_checks(db).await?;
    guide_case_of(db).await?;
    avg_math_checks(db).await?;
    bare_union_checks(db).await?;
    common_table_checks(db).await?;
    alias_checks(db).await?;
    tableless_and_scalar_checks(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("q2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE q2_items", "DROP TABLE q2_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
