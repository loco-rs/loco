//! Query features of D75: SQL snapshots for SQLite and Postgres, and the same
//! constructs run against SQLite always and Postgres when `ORM_PG_URL` is set. The
//! examples of `docs/guide/querying.md` §25–§27 are the `guide_*` functions here,
//! verbatim. The compile-time halves are `tests/ui/q_*.rs`.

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

#[model(table = "q_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "q_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
    pub note: Option<String>,
    pub price: i32,
    pub flags: i32,
    #[column(default)]
    pub stock: i32,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE q_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE q_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES q_shops(id), name TEXT NOT NULL, note TEXT, \
     price INTEGER NOT NULL, flags INTEGER NOT NULL, stock INTEGER NOT NULL DEFAULT 0)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS q_items",
    "DROP TABLE IF EXISTS q_shops",
    "CREATE TABLE q_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE q_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES q_shops(id), name text NOT NULL, note text, \
     price integer NOT NULL, flags integer NOT NULL, stock integer NOT NULL DEFAULT 0)",
];

const ITEM: &str = r#"SELECT "q_items"."id", "q_items"."shop_id", "q_items"."name", "q_items"."note", "q_items"."price", "q_items"."flags", "q_items"."stock" FROM "q_items""#;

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

/// Both renderings of a statement; `{ITEM}` in the expectation is the select list
/// of `Item`.
#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    let (sqlite, postgres) = (
        sqlite.replace("{ITEM}", ITEM),
        postgres.replace("{ITEM}", ITEM),
    );
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

async fn names(query: Query<Item>, db: &Db) -> Result<Vec<String>> {
    query.order_by(Item::id).select(Item::name).all(db).await
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<(Shop, Shop)> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let north = Shop::new().name("North").create(db).await?;
    let south = Shop::new().name("South").create(db).await?;
    for (shop, name, note, price, flags) in [
        (&north, "Tea 100%", Some("green"), 40, 0b0101),
        (&north, "tea_pot", None, 250, 0b0011),
        (&north, "Coffee", Some("dark"), 90, 0b1000),
        (&south, "TEA cup", Some("green"), 70, 0b0110),
        (&south, "Mug", None, 60, 0b0001),
    ] {
        let item = Item::new()
            .shop_id(shop.id)
            .name(name)
            .price(price)
            .flags(flags);
        match note {
            Some(note) => item.note(note).create(db).await?,
            None => item.create(db).await?,
        };
    }
    Ok((north, south))
}

// -- 1: ILIKE and ESCAPE --------------------------------------------------------

#[test]
fn like_snapshots() {
    snap(
        "ilike",
        |d| Item::filter(Item::name.ilike("tea%")).to_sql(d),
        r#"{ITEM} WHERE LOWER("q_items"."name") LIKE LOWER(?)"#,
        r#"{ITEM} WHERE "q_items"."name" ILIKE $1"#,
    );
    snap(
        "not_ilike",
        |d| Item::filter(Item::name.not_ilike("tea%")).to_sql(d),
        r#"{ITEM} WHERE LOWER("q_items"."name") NOT LIKE LOWER(?)"#,
        r#"{ITEM} WHERE "q_items"."name" NOT ILIKE $1"#,
    );
    snap(
        "like escape",
        |d| Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!'))).to_sql(d),
        r#"{ITEM} WHERE "q_items"."name" LIKE ? ESCAPE ?"#,
        r#"{ITEM} WHERE "q_items"."name" LIKE $1 ESCAPE $2"#,
    );
    snap(
        "not_like / ilike escape",
        |d| {
            Item::filter(Item::name.not_like(LikePattern::new("tea!_%").escape('!')))
                .filter(Item::name.ilike(LikePattern::new("TEA!_%").escape('!')))
                .filter(lower(Item::name).not_ilike(LikePattern::new("x").escape('!')))
                .to_sql(d)
        },
        r#"{ITEM} WHERE "q_items"."name" NOT LIKE ? ESCAPE ? AND LOWER("q_items"."name") LIKE LOWER(?) ESCAPE ? AND LOWER(LOWER("q_items"."name")) NOT LIKE LOWER(?) ESCAPE ?"#,
        r#"{ITEM} WHERE "q_items"."name" NOT LIKE $1 ESCAPE $2 AND ("q_items"."name" ILIKE $3 ESCAPE $4) AND (LOWER("q_items"."name") NOT ILIKE $5 ESCAPE $6)"#,
    );
}

async fn like_checks(db: &Db) -> Result<()> {
    // `like` is case-sensitive on both dialects; `ilike` is not.
    assert_eq!(
        names(Item::filter(Item::name.like("tea%")), db).await?,
        ["tea_pot"]
    );
    assert_eq!(
        names(Item::filter(Item::name.ilike("tea%")), db).await?,
        ["Tea 100%", "tea_pot", "TEA cup"]
    );
    assert_eq!(
        names(Item::filter(Item::name.not_ilike("tea%")), db).await?,
        ["Coffee", "Mug"]
    );
    // An escaped wildcard is matched literally.
    assert_eq!(
        names(
            Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!'))),
            db
        )
        .await?,
        ["Tea 100%"]
    );
    assert_eq!(
        names(
            Item::filter(Item::name.ilike(LikePattern::new("TEA!_%").escape('!'))),
            db
        )
        .await?,
        ["tea_pot"]
    );
    assert_eq!(
        names(
            Item::filter(Item::name.not_ilike(LikePattern::new("TEA!_%").escape('!'))),
            db
        )
        .await?,
        ["Tea 100%", "Coffee", "TEA cup", "Mug"]
    );
    Ok(())
}

/// docs/guide/querying.md §3.5.
async fn guide_like(db: &Db) -> Result<()> {
    // Any case: "Tea 100%", "tea_pot", "TEA cup".
    let teas = Item::filter(Item::name.ilike("tea%")).all(db).await?;
    let others = Item::filter(Item::name.not_ilike("tea%")).all(db).await?;
    // `!%` is a percent sign, the first `%` is a wildcard: names ending in "100%".
    let full = Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!')))
        .all(db)
        .await?;
    assert_eq!((teas.len(), others.len(), full.len()), (3, 2, 1));
    Ok(())
}

// -- 2: IS [NOT] DISTINCT FROM -----------------------------------------------------

#[test]
fn distinct_snapshots() {
    snap(
        "is_distinct_from / is_not_distinct_from",
        |d| {
            Item::filter(Item::note.is_distinct_from("green"))
                .filter(Item::note.is_not_distinct_from(None::<&str>))
                .filter(Item::price.is_distinct_from(Item::stock))
                .to_sql(d)
        },
        r#"{ITEM} WHERE "q_items"."note" IS NOT ? AND "q_items"."note" IS ? AND "q_items"."price" IS NOT "q_items"."stock""#,
        r#"{ITEM} WHERE ("q_items"."note" IS DISTINCT FROM $1) AND ("q_items"."note" IS NOT DISTINCT FROM $2) AND ("q_items"."price" IS DISTINCT FROM "q_items"."stock")"#,
    );
}

async fn distinct_checks(db: &Db) -> Result<()> {
    // `ne` drops the rows whose note is NULL; `is_distinct_from` keeps them.
    assert_eq!(
        names(Item::filter(Item::note.ne("green")), db).await?,
        ["Coffee"]
    );
    assert_eq!(
        names(Item::filter(Item::note.is_distinct_from("green")), db).await?,
        ["tea_pot", "Coffee", "Mug"]
    );
    assert_eq!(
        names(Item::filter(Item::note.is_not_distinct_from("green")), db).await?,
        ["Tea 100%", "TEA cup"]
    );
    // An `Option` value: `None` is NULL, and NULL is not distinct from NULL.
    let wanted: Option<&str> = None;
    assert_eq!(
        names(Item::filter(Item::note.is_not_distinct_from(wanted)), db).await?,
        ["tea_pot", "Mug"]
    );
    assert_eq!(
        names(Item::filter(Item::note.is_distinct_from(wanted)), db).await?,
        ["Tea 100%", "Coffee", "TEA cup"]
    );
    assert_eq!(
        names(
            Item::filter(Item::note.is_not_distinct_from(Some("dark"))),
            db
        )
        .await?,
        ["Coffee"]
    );
    // Against another expression.
    assert_eq!(
        Item::filter(Item::price.is_distinct_from(Item::stock))
            .count(db)
            .await?,
        5
    );
    Ok(())
}

/// docs/guide/querying.md §3.2.
async fn guide_distinct(db: &Db, note: Option<&str>) -> Result<()> {
    // `note` may be `None`: the rows whose note is NULL, or the rows with that note.
    let same = Item::filter(Item::note.is_not_distinct_from(note)).all(db).await?;
    // Everything else, the rows with a NULL note included (`ne` would drop them).
    let different = Item::filter(Item::note.is_distinct_from(note)).all(db).await?;
    assert_eq!(same.len() + different.len(), 5);
    Ok(())
}

// -- 3: projection aliases -----------------------------------------------------------

/// The shape of a per-shop summary: its columns name the select-list entries.
#[model(table = "q_shop_totals")]
pub struct ShopTotal {
    #[key]
    pub shop_id: Id<Shop>,
    pub items: i64,
    pub worth: i64,
}

#[test]
fn alias_snapshots() {
    snap(
        "as_ / aliased",
        |d| {
            Item::query()
                .group_by(Item::shop_id)
                .select((
                    Item::shop_id,
                    count().as_(ShopTotal::items),
                    sum(Item::price).as_(ShopTotal::worth),
                ))
                .order_by((aliased(ShopTotal::worth).desc(), Item::shop_id))
                .to_sql(d)
        },
        r#"SELECT "q_items"."shop_id", COUNT(*) AS "items", CAST(SUM("q_items"."price") AS BIGINT) AS "worth" FROM "q_items" GROUP BY "q_items"."shop_id" ORDER BY "worth" DESC, "q_items"."shop_id" ASC"#,
        r#"SELECT "q_items"."shop_id", COUNT(*) AS "items", CAST(SUM("q_items"."price") AS BIGINT) AS "worth" FROM "q_items" GROUP BY "q_items"."shop_id" ORDER BY "worth" DESC, "q_items"."shop_id" ASC"#,
    );
    // Outside a select list an aliased expression is the expression.
    snap(
        "alias in a filter",
        |d| Item::filter(Item::price.as_(Item::stock).gt(1)).to_sql(d),
        r#"{ITEM} WHERE "q_items"."price" > ?"#,
        r#"{ITEM} WHERE "q_items"."price" > $1"#,
    );
}

async fn alias_checks(db: &Db, north: &Shop, south: &Shop) -> Result<()> {
    let totals: Vec<(Id<Shop>, i64, Option<i64>)> = Item::query()
        .group_by(Item::shop_id)
        .select((
            Item::shop_id,
            count().as_(ShopTotal::items),
            sum(Item::price).as_(ShopTotal::worth),
        ))
        .order_by(aliased(ShopTotal::worth).desc())
        .all(db)
        .await?;
    assert_eq!(
        totals,
        [(north.id, 3, Some(380)), (south.id, 2, Some(130))]
    );
    let fewest = Item::query()
        .group_by(Item::shop_id)
        .select((Item::shop_id, count().as_(ShopTotal::items)))
        .order_by(aliased(ShopTotal::items))
        .first(db)
        .await?;
    assert_eq!(fewest, Some((south.id, 2)));
    Ok(())
}

/// docs/guide/querying.md §5.
async fn guide_alias(db: &Db) -> Result<()> {
    // `ShopTotal` is a shape model: nothing is stored in it, its columns are names.
    let by_worth: Vec<(Id<Shop>, i64, Option<i64>)> = Item::query()
        .group_by(Item::shop_id)
        .select((
            Item::shop_id,
            count().as_(ShopTotal::items),
            sum(Item::price).as_(ShopTotal::worth),
        ))
        .order_by(aliased(ShopTotal::worth).desc())
        .all(db)
        .await?;
    assert_eq!(by_worth.len(), 2);
    Ok(())
}

// -- 4: CASE and concat --------------------------------------------------------------

#[test]
fn case_snapshots() {
    snap(
        "case / otherwise",
        |d| {
            Item::query()
                .select(
                    case()
                        .when(Item::price.lt(50), "cheap")
                        .when(Item::price.lt(100), "fair")
                        .otherwise("dear"),
                )
                .to_sql(d)
        },
        r#"SELECT (CASE WHEN ("q_items"."price" < ?) THEN ? WHEN ("q_items"."price" < ?) THEN ? ELSE ? END) FROM "q_items""#,
        r#"SELECT (CASE WHEN ("q_items"."price" < $1) THEN $2 WHEN ("q_items"."price" < $3) THEN $4 ELSE $5 END) FROM "q_items""#,
    );
    snap(
        "case / end, expression arms, in a filter",
        |d| {
            Item::filter(
                case()
                    .when(Item::note.is_null(), Item::price)
                    .end()
                    .gt(Item::stock),
            )
            .to_sql(d)
        },
        r#"{ITEM} WHERE (CASE WHEN ("q_items"."note" IS NULL) THEN "q_items"."price" END) > "q_items"."stock""#,
        r#"{ITEM} WHERE (CASE WHEN ("q_items"."note" IS NULL) THEN "q_items"."price" END) > "q_items"."stock""#,
    );
    snap(
        "concat",
        |d| {
            Item::query()
                .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
                .to_sql(d)
        },
        r#"SELECT (("q_items"."name" || ?) || COALESCE("q_items"."note", ?)) || ? FROM "q_items""#,
        r#"SELECT (("q_items"."name" || $1) || COALESCE("q_items"."note", $2)) || $3 FROM "q_items""#,
    );
}

async fn case_checks(db: &Db) -> Result<()> {
    let bands: Vec<(String, String)> = Item::query()
        .order_by(Item::id)
        .select((
            Item::name,
            case()
                .when(Item::price.lt(50), "cheap")
                .when(Item::price.lt(100), "fair")
                .otherwise("dear"),
        ))
        .all(db)
        .await?;
    let bands: Vec<&str> = bands.iter().map(|(_, band)| band.as_str()).collect();
    assert_eq!(bands, ["cheap", "dear", "fair", "fair", "fair"]);

    // No ELSE: NULL when no arm matches, so the type is an `Option`.
    let noted: Vec<Option<i32>> = Item::query()
        .order_by(Item::id)
        .select(case().when(Item::note.is_not_null(), Item::price).end())
        .all(db)
        .await?;
    assert_eq!(noted, [Some(40), None, Some(90), Some(70), None]);

    // A nullable arm makes the whole CASE nullable.
    let notes: Vec<Option<String>> = Item::query()
        .order_by(Item::id)
        .select(
            case()
                .when(Item::price.gt(80), "dear")
                .otherwise(Item::note),
        )
        .all(db)
        .await?;
    assert_eq!(
        notes,
        [
            Some("green".to_string()),
            Some("dear".to_string()),
            Some("dear".to_string()),
            Some("green".to_string()),
            None
        ]
    );

    // A CASE is an expression: it sorts, filters and feeds an aggregate.
    let sorted = names(
        Item::query().order_by(
            case()
                .when(Item::note.is_null(), 0)
                .otherwise(1)
                .desc(),
        ),
        db,
    )
    .await?;
    assert_eq!(sorted, ["Tea 100%", "Coffee", "TEA cup", "tea_pot", "Mug"]);
    let cheap_total: Option<i64> = Item::query()
        .select(sum(case().when(Item::price.lt(80), Item::price).otherwise(0)))
        .one(db)
        .await?;
    assert_eq!(cheap_total, Some(170));

    let labels: Vec<String> = Item::query()
        .order_by(Item::id)
        .limit(2)
        .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
        .all(db)
        .await?;
    assert_eq!(labels, ["Tea 100% (green)", "tea_pot (-)"]);
    // NULL in, NULL out.
    let raw_notes: Vec<Option<String>> = Item::query()
        .order_by(Item::id)
        .limit(2)
        .select(concat((Item::name, Item::note)))
        .all(db)
        .await?;
    assert_eq!(raw_notes, [Some("Tea 100%green".to_string()), None]);
    assert_eq!(
        names(
            Item::filter(concat((Item::name, "!")).eq("Mug!")),
            db
        )
        .await?,
        ["Mug"]
    );
    Ok(())
}

/// docs/guide/querying.md §25.
async fn guide_case(db: &Db) -> Result<()> {
    let bands: Vec<(String, String)> = Item::query()
        .select((
            Item::name,
            case()
                .when(Item::price.lt(50), "cheap")
                .when(Item::price.lt(100), "fair")
                .otherwise("dear"),
        ))
        .all(db)
        .await?;
    // Without `otherwise` the value is NULL when no arm matches.
    let noted_prices: Vec<Option<i32>> = Item::query()
        .select(case().when(Item::note.is_not_null(), Item::price).end())
        .all(db)
        .await?;
    // `concat` joins text expressions and literals with `||`.
    let labels: Vec<String> = Item::query()
        .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
        .all(db)
        .await?;
    assert_eq!((bands.len(), noted_prices.len(), labels.len()), (5, 5, 5));
    Ok(())
}

// -- both dialects ---------------------------------------------------------------

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let (north, south) = seed(db, ddl).await?;
    like_checks(db).await?;
    guide_like(db).await?;
    distinct_checks(db).await?;
    guide_distinct(db, None).await?;
    guide_distinct(db, Some("green")).await?;
    alias_checks(db, &north, &south).await?;
    guide_alias(db).await?;
    case_checks(db).await?;
    guide_case(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("q_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE q_items", "DROP TABLE q_shops"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
