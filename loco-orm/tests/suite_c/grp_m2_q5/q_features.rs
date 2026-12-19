//! Query features of D75: SQL snapshots for SQLite and Postgres, and the same
//! constructs run against SQLite always and Postgres when `ORM_PG_URL` is set. The
//! examples of `docs/guide/querying.md` §25–§30 are the `guide_*` functions here,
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
use loco_orm::sql::*;
use loco_orm::{Dialect, LikePattern};

#[model(table_name = "q_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "q_items")]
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
    query.order(Item::id).select(Item::name).all().on(db).await
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<(Shop, Shop)> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    for (shop, name, note, price, flags) in [
        (&north, "Tea 100%", Some("green"), 40, 0b0101),
        (&north, "tea_pot", None, 250, 0b0011),
        (&north, "Coffee", Some("dark"), 90, 0b1000),
        (&south, "TEA cup", Some("green"), 70, 0b0110),
        (&south, "Mug", None, 60, 0b0001),
    ] {
        let item = Item::new()
            .set(Item::shop_id, shop.id)
            .set(Item::name, name)
            .set(Item::price, price)
            .set(Item::flags, flags);
        match note {
            Some(note) => item.set(Item::note, note).create().on(db).await?,
            None => item.create().on(db).await?,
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
    // `like` is the database's own LIKE (Rails): case-sensitive on Postgres,
    // ASCII case-insensitive on SQLite; `ilike` is case-insensitive on both.
    let sqlite = db.dialect() == Dialect::Sqlite;
    let want: &[&str] = if sqlite {
        &["Tea 100%", "tea_pot", "TEA cup"]
    } else {
        &["tea_pot"]
    };
    assert_eq!(
        names(Item::filter(Item::name.like("tea%")), db).await?,
        want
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
    let teas = Item::filter(Item::name.ilike("tea%")).all().on(db).await?;
    let others = Item::filter(Item::name.not_ilike("tea%"))
        .all()
        .on(db)
        .await?;
    // `!%` is a percent sign, the first `%` is a wildcard: names ending in "100%".
    let full = Item::filter(Item::name.like(LikePattern::new("%100!%").escape('!')))
        .all()
        .on(db)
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
            .count()
            .on(db)
            .await?,
        5
    );
    Ok(())
}

/// docs/guide/querying.md §3.2.
async fn guide_distinct(db: &Db, note: Option<&str>) -> Result<()> {
    // `note` may be `None`: the rows whose note is NULL, or the rows with that note.
    let same = Item::filter(Item::note.is_not_distinct_from(note))
        .all()
        .on(db)
        .await?;
    // Everything else, the rows with a NULL note included (`ne` would drop them).
    let different = Item::filter(Item::note.is_distinct_from(note))
        .all()
        .on(db)
        .await?;
    assert_eq!(same.len() + different.len(), 5);
    Ok(())
}

// -- 3: projection aliases -----------------------------------------------------------

/// The shape of a per-shop summary: its columns name the select-list entries.
#[model(table_name = "q_shop_totals")]
pub struct ShopTotal {
    #[primary_key]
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
                .group(Item::shop_id)
                .select((
                    Item::shop_id,
                    count().as_(ShopTotal::items),
                    sum(Item::price).as_(ShopTotal::worth),
                ))
                .order((aliased(ShopTotal::worth).desc(), Item::shop_id))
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
        .group(Item::shop_id)
        .select((
            Item::shop_id,
            count().as_(ShopTotal::items),
            sum(Item::price).as_(ShopTotal::worth),
        ))
        .order(aliased(ShopTotal::worth).desc())
        .all()
        .on(db)
        .await?;
    assert_eq!(totals, [(north.id, 3, Some(380)), (south.id, 2, Some(130))]);
    let fewest = Item::query()
        .group(Item::shop_id)
        .select((Item::shop_id, count().as_(ShopTotal::items)))
        .order(aliased(ShopTotal::items))
        .first()
        .on(db)
        .await?;
    assert_eq!(fewest, Some((south.id, 2)));
    Ok(())
}

/// docs/guide/querying.md §5.
async fn guide_alias(db: &Db) -> Result<()> {
    // `ShopTotal` is a shape model: nothing is stored in it, its columns are names.
    let by_worth: Vec<(Id<Shop>, i64, Option<i64>)> = Item::query()
        .group(Item::shop_id)
        .select((
            Item::shop_id,
            count().as_(ShopTotal::items),
            sum(Item::price).as_(ShopTotal::worth),
        ))
        .order(aliased(ShopTotal::worth).desc())
        .all()
        .on(db)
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
        .order(Item::id)
        .select((
            Item::name,
            case()
                .when(Item::price.lt(50), "cheap")
                .when(Item::price.lt(100), "fair")
                .otherwise("dear"),
        ))
        .all()
        .on(db)
        .await?;
    let bands: Vec<&str> = bands.iter().map(|(_, band)| band.as_str()).collect();
    assert_eq!(bands, ["cheap", "dear", "fair", "fair", "fair"]);

    // No ELSE: NULL when no arm matches, so the type is an `Option`.
    let noted: Vec<Option<i32>> = Item::query()
        .order(Item::id)
        .select(case().when(Item::note.is_not_null(), Item::price).end())
        .all()
        .on(db)
        .await?;
    assert_eq!(noted, [Some(40), None, Some(90), Some(70), None]);

    // A nullable arm makes the whole CASE nullable.
    let note_texts: Vec<Option<String>> = Item::query()
        .order(Item::id)
        .select(
            case()
                .when(Item::price.gt(80), "dear")
                .otherwise(Item::note),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(
        note_texts,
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
        Item::query().order(case().when(Item::note.is_null(), 0).otherwise(1).desc()),
        db,
    )
    .await?;
    assert_eq!(sorted, ["Tea 100%", "Coffee", "TEA cup", "tea_pot", "Mug"]);
    let cheap_total: Option<i64> = Item::query()
        .select(sum(case()
            .when(Item::price.lt(80), Item::price)
            .otherwise(0)))
        .one()
        .on(db)
        .await?;
    assert_eq!(cheap_total, Some(170));

    let labels: Vec<String> = Item::query()
        .order(Item::id)
        .limit(2)
        .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
        .all()
        .on(db)
        .await?;
    assert_eq!(labels, ["Tea 100% (green)", "tea_pot (-)"]);
    // NULL in, NULL out.
    let raw_notes: Vec<Option<String>> = Item::query()
        .order(Item::id)
        .limit(2)
        .select(concat((Item::name, Item::note)))
        .all()
        .on(db)
        .await?;
    assert_eq!(raw_notes, [Some("Tea 100%green".to_string()), None]);
    assert_eq!(
        names(Item::filter(concat((Item::name, "!")).eq("Mug!")), db).await?,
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
        .all()
        .on(db)
        .await?;
    // Without `otherwise` the value is NULL when no arm matches.
    let noted_prices: Vec<Option<i32>> = Item::query()
        .select(case().when(Item::note.is_not_null(), Item::price).end())
        .all()
        .on(db)
        .await?;
    // `concat` joins text expressions and literals with `||`.
    let labels: Vec<String> = Item::query()
        .select(concat((Item::name, " (", coalesce(Item::note, "-"), ")")))
        .all()
        .on(db)
        .await?;
    assert_eq!((bands.len(), noted_prices.len(), labels.len()), (5, 5, 5));
    Ok(())
}

// -- 5: window functions and FILTER --------------------------------------------------

#[test]
fn window_snapshots() {
    snap(
        "rank over partition",
        |d| {
            Item::query()
                .select((
                    Item::name,
                    rank().over(
                        Window::new()
                            .partition_by(Item::shop_id)
                            .order(Item::price.desc()),
                    ),
                ))
                .to_sql(d)
        },
        r#"SELECT "q_items"."name", RANK() OVER (PARTITION BY "q_items"."shop_id" ORDER BY "q_items"."price" DESC) FROM "q_items""#,
        r#"SELECT "q_items"."name", RANK() OVER (PARTITION BY "q_items"."shop_id" ORDER BY "q_items"."price" DESC) FROM "q_items""#,
    );
    snap(
        "aggregate over a frame",
        |d| {
            Item::query()
                .select(
                    sum(Item::price).over(
                        Window::new()
                            .order(Item::id)
                            .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
                    ),
                )
                .to_sql(d)
        },
        r#"SELECT CAST((SUM("q_items"."price") OVER (ORDER BY "q_items"."id" ASC ROWS BETWEEN 1 PRECEDING AND CURRENT ROW)) AS BIGINT) FROM "q_items""#,
        r#"SELECT CAST((SUM("q_items"."price") OVER (ORDER BY "q_items"."id" ASC ROWS BETWEEN 1 PRECEDING AND CURRENT ROW)) AS BIGINT) FROM "q_items""#,
    );
    snap(
        "empty window, lag, range and groups frames",
        |d| {
            Item::query()
                .select((
                    count().over(Window::new()),
                    lag(Item::price).over(Window::new().order(Item::id)),
                    max(Item::price).over(
                        Window::new()
                            .order(Item::price.asc().nulls_last())
                            .frame(Frame::range(
                                Bound::UnboundedPreceding,
                                Bound::UnboundedFollowing,
                            )),
                    ),
                    min(Item::price).over(
                        Window::new()
                            .order(Item::price)
                            .frame(Frame::groups(Bound::CurrentRow, Bound::Following(1))),
                    ),
                ))
                .to_sql(d)
        },
        r#"SELECT COUNT(*) OVER (), LAG("q_items"."price") OVER (ORDER BY "q_items"."id" ASC), MAX("q_items"."price") OVER (ORDER BY "q_items"."price" ASC NULLS LAST RANGE BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING), MIN("q_items"."price") OVER (ORDER BY "q_items"."price" ASC GROUPS BETWEEN CURRENT ROW AND 1 FOLLOWING) FROM "q_items""#,
        r#"SELECT COUNT(*) OVER (), LAG("q_items"."price") OVER (ORDER BY "q_items"."id" ASC), MAX("q_items"."price") OVER (ORDER BY "q_items"."price" ASC NULLS LAST RANGE BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING), MIN("q_items"."price") OVER (ORDER BY "q_items"."price" ASC GROUPS BETWEEN CURRENT ROW AND 1 FOLLOWING) FROM "q_items""#,
    );
    snap(
        "filter",
        |d| {
            Item::query()
                .select((
                    count(),
                    count().filter(Item::note.is_null()),
                    sum(Item::price).filter(Item::price.lt(80)),
                ))
                .to_sql(d)
        },
        r#"SELECT COUNT(*), COUNT(*) FILTER (WHERE "q_items"."note" IS NULL), CAST((SUM("q_items"."price") FILTER (WHERE "q_items"."price" < ?)) AS BIGINT) FROM "q_items""#,
        r#"SELECT COUNT(*), COUNT(*) FILTER (WHERE "q_items"."note" IS NULL), CAST((SUM("q_items"."price") FILTER (WHERE "q_items"."price" < $1)) AS BIGINT) FROM "q_items""#,
    );
    snap(
        "filter then over",
        |d| {
            Item::query()
                .select(
                    count()
                        .filter(Item::note.is_not_null())
                        .over(Window::new().partition_by(Item::shop_id)),
                )
                .to_sql(d)
        },
        r#"SELECT COUNT(*) FILTER (WHERE "q_items"."note" IS NOT NULL) OVER (PARTITION BY "q_items"."shop_id") FROM "q_items""#,
        r#"SELECT COUNT(*) FILTER (WHERE "q_items"."note" IS NOT NULL) OVER (PARTITION BY "q_items"."shop_id") FROM "q_items""#,
    );
    snap(
        "a frame that cannot run forwards",
        |d| {
            Item::query()
                .select(count().over(
                    Window::new()
                        .frame(Frame::rows(Bound::UnboundedFollowing, Bound::CurrentRow)),
                ))
                .to_sql(d)
        },
        "error: configuration: a window frame cannot start at UNBOUNDED FOLLOWING or end at UNBOUNDED PRECEDING",
        "error: configuration: a window frame cannot start at UNBOUNDED FOLLOWING or end at UNBOUNDED PRECEDING",
    );
}

async fn window_checks(db: &Db) -> Result<()> {
    let by_shop = || Window::new().partition_by(Item::shop_id);
    let ranked: Vec<(String, i64, i64, i64)> = Item::query()
        .order(Item::id)
        .select((
            Item::name,
            rank().over(by_shop().order(Item::price.desc())),
            row_number().over(Window::new().order(Item::price)),
            dense_rank().over(Window::new().order(Item::note.desc().nulls_last())),
        ))
        .all()
        .on(db)
        .await?;
    let ranked: Vec<(&str, i64, i64, i64)> = ranked
        .iter()
        .map(|(n, a, b, c)| (n.as_str(), *a, *b, *c))
        .collect();
    assert_eq!(
        ranked,
        [
            ("Tea 100%", 3, 1, 1),
            ("tea_pot", 1, 5, 3),
            ("Coffee", 2, 4, 2),
            ("TEA cup", 1, 3, 1),
            ("Mug", 2, 2, 3),
        ]
    );

    let neighbours: Vec<(Option<i32>, Option<i32>)> = Item::query()
        .order(Item::id)
        .select((
            lag(Item::price).over(Window::new().order(Item::id)),
            lead(Item::price).over(by_shop().order(Item::id)),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        neighbours,
        [
            (None, Some(250)),
            (Some(40), Some(90)),
            (Some(250), None),
            (Some(90), Some(60)),
            (Some(70), None),
        ]
    );

    let running: Vec<(Option<i64>, Option<i64>, i64, Option<i32>)> = Item::query()
        .order(Item::id)
        .select((
            // The default frame: everything up to the current row.
            sum(Item::price).over(Window::new().order(Item::id)),
            sum(Item::price).over(
                Window::new()
                    .order(Item::id)
                    .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
            ),
            count().over(by_shop()),
            max(Item::price).over(
                by_shop()
                    .order(Item::id)
                    .frame(Frame::rows(Bound::CurrentRow, Bound::UnboundedFollowing)),
            ),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        running,
        [
            (Some(40), Some(40), 3, Some(250)),
            (Some(290), Some(290), 3, Some(250)),
            (Some(380), Some(340), 3, Some(90)),
            (Some(450), Some(160), 2, Some(70)),
            (Some(510), Some(130), 2, Some(60)),
        ]
    );

    // A window function sorts the result too.
    let cheapest_first: Vec<String> = Item::query()
        .order((row_number().over(by_shop().order(Item::price)), Item::id))
        .select(Item::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        cheapest_first,
        ["Tea 100%", "Mug", "Coffee", "TEA cup", "tea_pot"]
    );

    // Through a join: the window reads both tables.
    let shares: Vec<(String, i64)> = Item::query()
        .joins(Item::shop)
        .order(Item::id)
        .limit(1)
        .select((
            Shop::name,
            count().over(Window::new().partition_by(Shop::name)),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(shares, [("North".to_string(), 3)]);

    // FILTER: several conditional aggregates in one statement.
    let (all, unnoted, cheap, dearest_noted): (i64, i64, Option<i64>, Option<i32>) = Item::query()
        .select((
            count(),
            count().filter(Item::note.is_null()),
            sum(Item::price).filter(Item::price.lt(80)),
            max(Item::price).filter(Item::note.is_not_null()),
        ))
        .one()
        .on(db)
        .await?;
    assert_eq!(
        (all, unnoted, cheap, dearest_noted),
        (5, 2, Some(170), Some(90))
    );
    let per_shop: Vec<(Id<Shop>, i64, i64)> = Item::query()
        .group(Item::shop_id)
        .select((
            Item::shop_id,
            count_of(Item::id).filter(Item::price.gt(65)),
            count().filter(Item::note.is_not_null()),
        ))
        .order(Item::shop_id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        per_shop.iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(),
        [(2, 2), (1, 1)]
    );
    // FILTER, then OVER: the share of noted items next to every row.
    let noted: Vec<i64> = Item::query()
        .order(Item::id)
        .select(
            count()
                .filter(Item::note.is_not_null())
                .over(Window::new().partition_by(Item::shop_id)),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(noted, [2, 2, 2, 1, 1]);
    Ok(())
}

/// docs/guide/querying.md §22.
async fn guide_window(db: &Db) -> Result<()> {
    // Conditional aggregates: several counts in one statement.
    let (all, unnoted): (i64, i64) = Item::query()
        .select((count(), count().filter(Item::note.is_null())))
        .one()
        .on(db)
        .await?;

    // Each item with its price rank inside its shop.
    let ranked: Vec<(Id<Shop>, String, i64)> = Item::query()
        .select((
            Item::shop_id,
            Item::name,
            rank().over(
                Window::new()
                    .partition_by(Item::shop_id)
                    .order(Item::price.desc()),
            ),
        ))
        .all()
        .on(db)
        .await?;

    // A running total, and the price of the item before.
    let by_id = Window::new().order(Item::id);
    let running: Vec<(String, Option<i64>, Option<i32>)> = Item::query()
        .select((
            Item::name,
            sum(Item::price).over(by_id.clone()),
            lag(Item::price).over(by_id),
        ))
        .all()
        .on(db)
        .await?;

    // A moving sum over this row and the one before it.
    let moving: Vec<Option<i64>> = Item::query()
        .select(
            sum(Item::price).over(
                Window::new()
                    .order(Item::id)
                    .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
            ),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(
        (all, unnoted, ranked.len(), running.len(), moving.len()),
        (5, 2, 5, 5, 5)
    );
    Ok(())
}

// -- 6: bitwise operators ------------------------------------------------------------

#[test]
fn bits_snapshots() {
    snap(
        "bit_and / bit_or",
        |d| {
            Item::filter(Item::flags.bit_and(4).eq(4))
                .filter(Item::flags.bit_or(Item::stock).gt(0))
                .to_sql(d)
        },
        r#"{ITEM} WHERE ("q_items"."flags" & ?) = ? AND ("q_items"."flags" | "q_items"."stock") > ?"#,
        r#"{ITEM} WHERE ("q_items"."flags" & $1) = $2 AND ("q_items"."flags" | "q_items"."stock") > $3"#,
    );
    snap(
        "bit_xor",
        |d| Item::query().select(Item::flags.bit_xor(3)).to_sql(d),
        r#"SELECT ("q_items"."flags" | ?) - ("q_items"."flags" & ?) FROM "q_items""#,
        r#"SELECT "q_items"."flags" # $1 FROM "q_items""#,
    );
    snap(
        "shifts and bit_not",
        |d| {
            Item::query()
                .select((
                    Item::flags.shift_left(2),
                    Item::flags.shift_right(1),
                    Item::flags.bit_not(),
                    Item::flags.bit_and(6).bit_not(),
                ))
                .to_sql(d)
        },
        r#"SELECT "q_items"."flags" << ?, "q_items"."flags" >> ?, ~"q_items"."flags", ~("q_items"."flags" & ?) FROM "q_items""#,
        r#"SELECT "q_items"."flags" << $1, "q_items"."flags" >> $2, ~"q_items"."flags", ~("q_items"."flags" & $3) FROM "q_items""#,
    );
}

async fn bits_checks(db: &Db) -> Result<()> {
    // flags: 0b0101, 0b0011, 0b1000, 0b0110, 0b0001.
    assert_eq!(
        names(Item::filter(Item::flags.bit_and(0b0100).eq(0b0100)), db).await?,
        ["Tea 100%", "TEA cup"]
    );
    assert_eq!(
        names(Item::filter(Item::flags.bit_and(0b0011).ne(0)), db).await?,
        ["Tea 100%", "tea_pot", "TEA cup", "Mug"]
    );
    let rows: Vec<(i32, i32, i32, i32, i32, i32)> = Item::query()
        .order(Item::id)
        .select((
            Item::flags.bit_and(0b0110),
            Item::flags.bit_or(0b1000),
            Item::flags.bit_xor(0b0011),
            Item::flags.shift_left(2),
            Item::flags.shift_right(1),
            Item::flags.bit_not(),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        rows,
        [
            (0b0100, 0b1101, 0b0110, 0b1_0100, 0b0010, !0b0101),
            (0b0010, 0b1011, 0b0000, 0b0_1100, 0b0001, !0b0011),
            (0b0000, 0b1000, 0b1011, 0b10_0000, 0b0100, !0b1000),
            (0b0110, 0b1110, 0b0101, 0b1_1000, 0b0011, !0b0110),
            (0b0000, 0b1001, 0b0010, 0b0_0100, 0b0000, !0b0001),
        ]
    );
    // Two columns, an arithmetic neighbour, and a negative operand.
    let mixed: Vec<(i32, i32, i32)> = Item::query()
        .order(Item::id)
        .limit(1)
        .select((
            Item::flags.bit_xor(Item::price),
            Item::flags.bit_and(4) + 1,
            Item::flags.bit_xor(-1),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(mixed, [(0b0101 ^ 0b10_1000, 5, !0b0101)]);
    // Setting and clearing a bit in a bulk update.
    let changed = Item::filter(Item::name.eq("Mug"))
        .change()
        .set(Item::flags, Item::flags.bit_or(0b1000).bit_and(0b1110))
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 1);
    let mug: i32 = Item::filter(Item::name.eq("Mug"))
        .select(Item::flags)
        .one()
        .on(db)
        .await?;
    assert_eq!(mug, 0b1000);
    Item::filter(Item::name.eq("Mug"))
        .change()
        .set(Item::flags, 0b0001)
        .update_all()
        .on(db)
        .await?;
    Ok(())
}

/// docs/guide/querying.md §26.
async fn guide_bits(db: &Db) -> Result<()> {
    const FRAGILE: i32 = 0b0100;
    // The items whose FRAGILE bit is set.
    let fragile = Item::filter(Item::flags.bit_and(FRAGILE).eq(FRAGILE))
        .all()
        .on(db)
        .await?;
    // Every bitwise operator is a method on an integer expression.
    let bits: Vec<(i32, i32, i32, i32, i32)> = Item::query()
        .select((
            Item::flags.bit_or(FRAGILE),
            Item::flags.bit_xor(FRAGILE),
            Item::flags.bit_not(),
            Item::flags.shift_left(1),
            Item::flags.shift_right(1),
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!((fragile.len(), bits.len()), (2, 5));
    Ok(())
}

// -- 7: the integer view of a key ----------------------------------------------------

#[test]
fn raw_key_snapshots() {
    snap(
        "raw",
        |d| {
            Item::filter((Item::id.raw() + 1).gt(Item::shop_id.raw() * 2))
                .filter(Item::id.raw().bit_and(1).eq(1))
                .to_sql(d)
        },
        r#"{ITEM} WHERE "q_items"."id" + ? > "q_items"."shop_id" * ? AND ("q_items"."id" & ?) = ?"#,
        r#"{ITEM} WHERE "q_items"."id" + $1 > "q_items"."shop_id" * $2 AND ("q_items"."id" & $3) = $4"#,
    );
    snap(
        "aggregates of a key",
        |d| {
            Item::query()
                .select((sum(Item::id.raw()), avg(Item::shop_id.raw()), max(Item::id)))
                .to_sql(d)
        },
        r#"SELECT CAST(SUM("q_items"."id") AS BIGINT), CAST(AVG("q_items"."shop_id") AS DOUBLE PRECISION), MAX("q_items"."id") FROM "q_items""#,
        r#"SELECT CAST(SUM("q_items"."id") AS BIGINT), CAST(AVG("q_items"."shop_id") AS DOUBLE PRECISION), MAX("q_items"."id") FROM "q_items""#,
    );
}

async fn raw_key_checks(db: &Db) -> Result<()> {
    let ids: Vec<Id<Item>> = Item::query()
        .order(Item::id)
        .select(Item::id)
        .all()
        .on(db)
        .await?;
    let first = *ids[0].get();
    let (total, mean, next): (Option<i64>, Option<f64>, Option<i64>) = Item::query()
        .select((
            sum(Item::id.raw()),
            avg(Item::id.raw()),
            max(Item::id.raw() + 1),
        ))
        .one()
        .on(db)
        .await?;
    assert_eq!(total, Some(5 * first + 10));
    #[allow(clippy::cast_precision_loss)]
    let expected = (first + 2) as f64;
    assert_eq!(mean, Some(expected));
    assert_eq!(next, Some(first + 5));
    // The typed key and its integer view read the same column.
    let odd_offsets: Vec<i64> = Item::filter((Item::id.raw() - first).bit_and(1).eq(1))
        .order(Item::id)
        .select(Item::id.raw() - first)
        .all()
        .on(db)
        .await?;
    assert_eq!(odd_offsets, [1, 3]);
    // A nullable or foreign key keeps its nullability and scope.
    let shops: Vec<i64> = Item::query()
        .select(Item::shop_id.raw())
        .distinct()
        .order(Item::shop_id)
        .all()
        .on(db)
        .await?;
    assert_eq!(shops.len(), 2);
    Ok(())
}

/// docs/guide/querying.md §27.
async fn guide_raw_key(db: &Db) -> Result<()> {
    // `Item::id` is an `Id<Item>`; `Item::id.raw()` is the same column as an `i64`.
    let (highest, total): (Option<i64>, Option<i64>) = Item::query()
        .select((max(Item::id.raw()), sum(Item::id.raw())))
        .one()
        .on(db)
        .await?;
    // The rows with an even key.
    let even = Item::filter(Item::id.raw().bit_and(1).eq(0))
        .all()
        .on(db)
        .await?;
    assert!(highest.is_some() && total.is_some() && !even.is_empty());
    Ok(())
}

// -- 8: inserts that do not read back -------------------------------------------------

/// Marks the rows the insert checks add, so that they can be removed again.
const BULK: i32 = 4096;

async fn bulk_count(db: &Db) -> Result<i64> {
    Item::filter(Item::flags.eq(BULK)).count().on(db).await
}

async fn insert_checks(db: &Db, north: &Shop) -> Result<()> {
    let shop = north.id;
    // One row, no RETURNING; unset columns take the database default.
    let inserted = Item::new()
        .set(Item::shop_id, shop)
        .set(Item::name, "Jar")
        .set(Item::price, 5)
        .set(Item::flags, BULK)
        .insert()
        .on(db)
        .await?;
    assert_eq!(inserted, 1);
    let (stock, note): (i32, Option<String>) = Item::filter(Item::name.eq("Jar"))
        .select((Item::stock, Item::note))
        .one()
        .on(db)
        .await?;
    assert_eq!((stock, note), (0, None));

    // Several rows in one statement.
    let inserted = db
        .transaction(async |tx| {
            let rows = (0..3).map(|n| {
                Item::new()
                    .set(Item::shop_id, shop)
                    .set(Item::name, format!("bulk {n}"))
                    .set(Item::price, n)
                    .set(Item::flags, BULK)
            });
            Item::insert_all(rows).run().on(tx).await
        })
        .await?;
    assert_eq!(inserted, 3);
    assert_eq!(bulk_count(db).await?, 4);

    // No rows, no statement.
    let nothing = db
        .transaction(async |tx| {
            let rows = (0..0).map(|n| {
                Item::new()
                    .set(Item::shop_id, shop)
                    .set(Item::name, "x")
                    .set(Item::price, n)
                    .set(Item::flags, BULK)
            });
            Item::insert_all(rows).run().on(tx).await
        })
        .await?;
    assert_eq!(nothing, 0);

    // Rows that set different columns are refused, as Rails' `insert_all` does (D1838) ...
    let refused = db
        .transaction(async |tx| {
            let row = |name: &str| {
                Item::new()
                    .set(Item::shop_id, shop)
                    .set(Item::name, name)
                    .set(Item::price, 1)
                    .set(Item::flags, BULK)
            };
            Item::insert_all([
                row("mixed a"),
                row("mixed b").set(Item::note, "b").set(Item::stock, 7),
            ])
            .run()
            .on(tx)
            .await
        })
        .await;
    assert!(
        matches!(refused, Err(Error::Configuration(ref m)) if m == "All objects being inserted must have the same keys"),
        "{refused:?}"
    );
    // ... rows that set the same columns each keep their own values.
    let stored = db
        .transaction(async |tx| {
            let row = |name: &str| {
                Item::new()
                    .set(Item::shop_id, shop)
                    .set(Item::name, name)
                    .set(Item::price, 1)
                    .set(Item::flags, BULK)
            };
            Item::insert_all([
                row("mixed a").set(Item::note, "a").set(Item::stock, 5),
                row("mixed b").set(Item::note, "b").set(Item::stock, 7),
                row("mixed c").set(Item::stock, 9).set(Item::note, "c"),
                row("mixed d")
                    .set(Item::stock, 0)
                    .set(Item::note, None::<String>),
            ])
            .returning()
            .on(tx)
            .await
        })
        .await?;
    let seen: Vec<(&str, Option<&str>, i32)> = stored
        .iter()
        .map(|item| (item.name.as_str(), item.note.as_deref(), item.stock))
        .collect();
    assert_eq!(
        seen,
        [
            ("mixed a", Some("a"), 5),
            ("mixed b", Some("b"), 7),
            ("mixed c", Some("c"), 9),
            ("mixed d", None, 0),
        ]
    );
    assert!(stored
        .windows(2)
        .all(|pair| pair[0].id.get() < pair[1].id.get()));

    // A conflicting row fails the statement, and the transaction with it ...
    let taken = stored[0].id;
    let clash = |tx_name: &str| {
        [
            Item::new()
                .set(Item::id, taken)
                .set(Item::shop_id, shop)
                .set(Item::name, tx_name)
                .set(Item::price, 1)
                .set(Item::flags, BULK),
            Item::new()
                .set(Item::id, Id::new(*taken.get() + 1_000_000))
                .set(Item::shop_id, shop)
                .set(Item::name, tx_name)
                .set(Item::price, 2)
                .set(Item::flags, BULK),
        ]
    };
    let failed: Result<u64> = db
        .transaction(async |tx| Item::insert_all(clash("clash")).run().on(tx).await)
        .await;
    assert!(failed.is_err(), "{failed:?}");
    assert_eq!(bulk_count(db).await?, 8);
    // ... unless conflicts are skipped: then only the new row counts.
    let inserted = db
        .transaction(async |tx| {
            Item::insert_all(clash("no clash"))
                .on_conflict_ignore()
                .run()
                .on(tx)
                .await
        })
        .await?;
    assert_eq!(inserted, 1);
    assert_eq!(bulk_count(db).await?, 9);

    // More rows than one statement can bind (SQLite 32,766, Postgres 65,535).
    let many = 17_000;
    let inserted = db
        .transaction(async |tx| {
            let rows = (0..many).map(|n| {
                Item::new()
                    .set(Item::shop_id, shop)
                    .set(Item::name, "many")
                    .set(Item::price, n)
                    .set(Item::flags, BULK)
            });
            Item::insert_all(rows).run().on(tx).await
        })
        .await?;
    assert_eq!(inserted, 17_000);
    let (rows, top): (i64, Option<i32>) = Item::filter(Item::name.eq("many"))
        .select((count(), max(Item::price)))
        .one()
        .on(db)
        .await?;
    assert_eq!((rows, top), (17_000, Some(16_999)));

    let removed = Item::filter(Item::flags.eq(BULK))
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(removed, 17_009);
    Ok(())
}

/// docs/guide/querying.md §28.
async fn guide_insert_many(db: &Db, shop: &Shop) -> Result<()> {
    // One row, without reading it back.
    let one = Item::new()
        .set(Item::shop_id, shop.id)
        .set(Item::name, "Saucer")
        .set(Item::price, 30)
        .set(Item::flags, 0)
        .insert()
        .on(db)
        .await?;
    // Many rows: one statement, inside a transaction.
    let many = db
        .transaction(async |tx| {
            let rows = ["Spoon", "Fork", "Knife"].map(|name| {
                Item::new()
                    .set(Item::shop_id, shop.id)
                    .set(Item::name, name)
                    .set(Item::price, 15)
                    .set(Item::flags, 0)
            });
            Item::insert_all(rows).run().on(tx).await
        })
        .await?;
    assert_eq!((one, many), (1, 3));
    Item::filter(Item::price.le(30)).delete_all().on(db).await?;
    Ok(())
}

// -- 9: bulk writes on a limited, ordered query -----------------------------------------

async fn stocks(db: &Db) -> Result<Vec<(String, i32)>> {
    Item::query()
        .order(Item::id)
        .select((Item::name, Item::stock))
        .all()
        .on(db)
        .await
}

fn stocked(expected: [i32; 5]) -> Vec<(String, i32)> {
    ["Tea 100%", "tea_pot", "Coffee", "TEA cup", "Mug"]
        .into_iter()
        .map(String::from)
        .zip(expected)
        .collect()
}

async fn limited_write_checks(db: &Db, north: &Shop) -> Result<()> {
    // Prices: 40, 250, 90, 70, 60. The two dearest; no filter is needed with a limit.
    let changed = Item::query()
        .order(Item::price.desc())
        .limit(2)
        .change()
        .set(Item::stock, 5)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 2);
    assert_eq!(stocks(db).await?, stocked([0, 5, 5, 0, 0]));
    // Filter, order, limit and offset together: of 40, 60, 70, 90 the middle two.
    let changed = Item::filter(Item::price.lt(100))
        .order(Item::price)
        .limit(2)
        .offset(1)
        .change()
        .set(Item::stock, Item::stock + 9)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 2);
    assert_eq!(stocks(db).await?, stocked([0, 5, 5, 9, 9]));
    // A limit larger than the matching rows writes them all; a filter that matches
    // nothing writes none.
    let changed = Item::filter(Item::stock.gt(0))
        .order(Item::id)
        .limit(100)
        .change()
        .set(Item::stock, 0)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 4);
    let changed = Item::filter(Item::stock.gt(0))
        .limit(3)
        .change()
        .set(Item::stock, 1)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 0);
    assert_eq!(stocks(db).await?, stocked([0; 5]));

    // delete_all: the two cheapest of three, then the newest row of the table.
    db.transaction(async |tx| {
        let rows = [3, 1, 2].map(|price| {
            Item::new()
                .set(Item::shop_id, north.id)
                .set(Item::name, "spare")
                .set(Item::price, price)
                .set(Item::flags, BULK)
        });
        Item::insert_all(rows).run().on(tx).await
    })
    .await?;
    let removed = Item::filter(Item::flags.eq(BULK))
        .order(Item::price)
        .limit(2)
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(removed, 2);
    let left: Vec<i32> = Item::filter(Item::flags.eq(BULK))
        .select(Item::price)
        .all()
        .on(db)
        .await?;
    assert_eq!(left, [3]);
    let removed = Item::query()
        .order(Item::id.desc())
        .limit(1)
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(removed, 1);
    assert_eq!(Item::query().count().on(db).await?, 5);

    // Without a limit an unfiltered bulk write is still refused.
    let refused = Item::query().order(Item::id).delete_all().on(db).await;
    assert!(
        matches!(refused, Err(Error::UnfilteredWrite { .. })),
        "{refused:?}"
    );
    Ok(())
}

/// docs/guide/querying.md §29.
async fn guide_limited_write(db: &Db) -> Result<()> {
    // Restock the three items with the least stock.
    let restocked = Item::query()
        .order((Item::stock, Item::id))
        .limit(3)
        .change()
        .set(Item::stock, Item::stock + 10)
        .update_all()
        .on(db)
        .await?;
    // Delete the oldest sold-out item, if there is one.
    let removed = Item::filter(Item::stock.eq(0) & Item::price.gt(1000))
        .order(Item::id)
        .limit(1)
        .delete_all()
        .on(db)
        .await?;
    assert_eq!((restocked, removed), (3, 0));
    Item::filter(Item::stock.gt(0))
        .change()
        .set(Item::stock, 0)
        .update_all()
        .on(db)
        .await?;
    Ok(())
}

// -- 10: PostgreSQL array columns ---------------------------------------------------------

#[model(table_name = "q_tagged")]
pub struct Tagged {
    pub id: Id<Tagged>,
    pub name: String,
    pub tags: Vec<String>,
    pub scores: Vec<i32>,
    pub marks: Option<Vec<i64>>,
    #[column(default)]
    pub small: Vec<i16>,
    #[column(default)]
    pub ratios: Vec<f64>,
    #[column(default)]
    pub switches: Vec<bool>,
    #[column(default)]
    pub refs: Vec<Uuid>,
}

const TAGGED_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS q_tagged",
    "CREATE TABLE q_tagged (id bigserial PRIMARY KEY, name text NOT NULL, \
     tags text[] NOT NULL, scores integer[] NOT NULL, marks bigint[], \
     small smallint[] NOT NULL DEFAULT '{}', ratios double precision[] NOT NULL DEFAULT '{}', \
     switches boolean[] NOT NULL DEFAULT '{}', refs uuid[] NOT NULL DEFAULT '{}')",
];

const TAGGED: &str = r#"SELECT "q_tagged"."id", "q_tagged"."name", "q_tagged"."tags", "q_tagged"."scores", "q_tagged"."marks", "q_tagged"."small", "q_tagged"."ratios", "q_tagged"."switches", "q_tagged"."refs" FROM "q_tagged""#;

/// Array constructs render on PostgreSQL and are `Unsupported` on SQLite.
fn array_snap(name: &str, query: &Query<Tagged>, postgres: &str) {
    let rendered = query.clone().to_sql(Dialect::Postgres).unwrap();
    assert_eq!(rendered, postgres.replace("{TAGGED}", TAGGED), "{name}");
    let refused = query.clone().to_sql(Dialect::Sqlite);
    assert!(
        matches!(
            refused,
            Err(Error::Unsupported {
                dialect: Dialect::Sqlite,
                ..
            })
        ),
        "{name}: {refused:?}"
    );
}

#[test]
fn array_snapshots() {
    array_snap(
        "contains",
        &Tagged::filter(Tagged::tags.contains(["red", "blue"])),
        r#"{TAGGED} WHERE CAST("q_tagged"."tags" AS text[]) @> CAST($1 AS text[])"#,
    );
    array_snap(
        "overlaps",
        &Tagged::filter(Tagged::scores.overlaps(vec![1, 2]) & Tagged::marks.overlaps([7_i64])),
        r#"{TAGGED} WHERE ("q_tagged"."scores" && CAST($1 AS integer[])) AND ("q_tagged"."marks" && CAST($2 AS bigint[]))"#,
    );
    array_snap(
        "any",
        &Tagged::filter(Tagged::tags.any("red") | Tagged::scores.any(3)),
        r#"{TAGGED} WHERE (($1 = ANY("q_tagged"."tags")) OR ($2 = ANY("q_tagged"."scores")))"#,
    );
    array_snap(
        "eq",
        &Tagged::filter(Tagged::scores.eq([1, 2])),
        r#"{TAGGED} WHERE "q_tagged"."scores" = CAST($1 AS integer[])"#,
    );
    // Two array columns: no bind, yet still an array operator.
    array_snap(
        "columns",
        &Tagged::filter(Tagged::tags.contains(Tagged::tags)),
        r#"{TAGGED} WHERE "q_tagged"."tags" @> "q_tagged"."tags""#,
    );
    // The text form of the bind: quotes and backslashes are escaped.
    let (_, binds) = Tagged::filter(Tagged::tags.contains(["a,b", r#"c"d\e"#, ""]))
        .to_sql_with_binds(Dialect::Postgres)
        .unwrap();
    assert_eq!(binds[0].as_str(), Some(r#"{"a,b","c\"d\\e",""}"#));
}

async fn tagged_names(query: Query<Tagged>, db: &Db) -> Result<Vec<String>> {
    query
        .order(Tagged::id)
        .select(Tagged::name)
        .all()
        .on(db)
        .await
}

async fn array_postgres_checks(db: &Db) -> Result<()> {
    for statement in TAGGED_DDL {
        raw::execute(statement).run().on(db).await?;
    }
    assert_eq!(db.check_schema::<Tagged>().await?, []);

    let awkward = [
        "a,b",
        r#"c"d"#,
        r"e\f",
        "{g}",
        "",
        "NULL",
        "h\u{e9}llo",
        " pad ",
    ];
    let first = Uuid::from_u128(1);
    let plain = Tagged::new()
        .set(Tagged::name, "plain")
        .set(Tagged::tags, ["red", "blue"])
        .set(Tagged::scores, vec![1, 2, 3])
        .create()
        .on(db)
        .await?;
    assert_eq!(plain.tags, ["red", "blue"]);
    assert_eq!(plain.scores, [1, 2, 3]);
    assert_eq!(plain.marks, None);
    assert!(plain.small.is_empty() && plain.ratios.is_empty() && plain.refs.is_empty());
    let full = Tagged::new()
        .set(Tagged::name, "full")
        .set(Tagged::tags, awkward)
        .set(Tagged::scores, Vec::<i32>::new())
        .set(Tagged::marks, vec![i64::MAX, -1])
        .set(Tagged::small, [i16::MIN, 7])
        .set(Tagged::ratios, [1.5, -0.25, f64::INFINITY, 1e300])
        .set(Tagged::switches, [true, false])
        .set(Tagged::refs, [first, Uuid::nil()])
        .create()
        .on(db)
        .await?;
    assert_eq!(full.tags, awkward);
    assert!(full.scores.is_empty());
    assert_eq!(full.marks, Some(vec![i64::MAX, -1]));
    assert_eq!(full.small, [i16::MIN, 7]);
    assert_eq!(full.ratios, [1.5, -0.25, f64::INFINITY, 1e300]);
    assert_eq!(full.switches, [true, false]);
    assert_eq!(full.refs, [first, Uuid::nil()]);
    let again = Tagged::find(full.id).on(db).await?;
    assert_eq!(again.tags, awkward);

    // Operators.
    let all = Tagged::query;
    assert_eq!(
        tagged_names(all().filter(Tagged::tags.contains(["red"])), db).await?,
        ["plain"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::tags.contains(["red", "green"])), db).await?,
        [""; 0]
    );
    assert_eq!(
        tagged_names(
            all().filter(Tagged::tags.overlaps(vec!["green", "NULL", "red"])),
            db
        )
        .await?,
        ["plain", "full"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::tags.any(r#"c"d"#)), db).await?,
        ["full"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::scores.any(2)), db).await?,
        ["plain"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::scores.eq([1, 2, 3])), db).await?,
        ["plain"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::marks.contains([-1_i64])), db).await?,
        ["full"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::marks.is_null()), db).await?,
        ["plain"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::refs.any(first)), db).await?,
        ["full"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::switches.contains([true, false])), db).await?,
        ["full"]
    );
    assert_eq!(
        tagged_names(all().filter(Tagged::tags.contains(Tagged::tags)), db).await?,
        ["plain", "full"]
    );
    // A selected array, and an array as a raw bind.
    let scores: Vec<Vec<i32>> = Tagged::query()
        .order(Tagged::id)
        .select(Tagged::scores)
        .all()
        .on(db)
        .await?;
    assert_eq!(scores, [vec![1, 2, 3], vec![]]);
    let (name,): (String,) = raw::query("SELECT name FROM q_tagged WHERE scores = $1")
        .bind(vec![1, 2, 3])
        .one()
        .on(db)
        .await?;
    assert_eq!(name, "plain");

    // Writes: a record update, a bulk update, NULL, a bulk insert.
    let plain = plain
        .change()
        .set(Tagged::tags, ["green"])
        .set(Tagged::marks, vec![5_i64])
        .update()
        .on(db)
        .await?;
    assert_eq!(
        (plain.tags.as_slice(), plain.marks.as_deref()),
        (&["green".to_owned()][..], Some(&[5_i64][..]))
    );
    let changed = Tagged::filter(Tagged::tags.any("green"))
        .change()
        .set(Tagged::scores, [9])
        .set(Tagged::marks, None::<Vec<i64>>)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 1);
    let plain = Tagged::find(plain.id).on(db).await?;
    assert_eq!((plain.scores, plain.marks), (vec![9], None));
    let inserted = db
        .transaction(async |tx| {
            let rows = [vec!["x"], vec![], vec!["y", "z"]].map(|tags| {
                Tagged::new()
                    .set(Tagged::name, "bulk")
                    .set(Tagged::tags, tags)
                    .set(Tagged::scores, [0])
            });
            Tagged::insert_all(rows).run().on(tx).await
        })
        .await?;
    assert_eq!(inserted, 3);
    assert_eq!(
        Tagged::filter(Tagged::scores.any(0)).count().on(db).await?,
        3
    );

    guide_arrays(db).await?;
    raw::execute("DROP TABLE q_tagged").run().on(db).await?;
    Ok(())
}

/// SQLite has no arrays: every use is `Unsupported`, before or instead of a statement.
async fn array_sqlite_checks(db: &Db) -> Result<()> {
    fn refused<T: std::fmt::Debug>(what: &str, outcome: &Result<T>) {
        assert!(
            matches!(
                outcome,
                Err(Error::Unsupported {
                    feature: "array columns" | "array operators",
                    dialect: Dialect::Sqlite
                })
            ),
            "{what}: {outcome:?}"
        );
    }
    raw::execute(
        "CREATE TABLE q_tagged (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
         tags TEXT NOT NULL, scores TEXT NOT NULL, marks TEXT, small TEXT NOT NULL DEFAULT '{}', \
         ratios TEXT NOT NULL DEFAULT '{}', switches TEXT NOT NULL DEFAULT '{}', \
         refs TEXT NOT NULL DEFAULT '{}')",
    )
    .run()
    .on(db)
    .await?;
    refused("check_schema", &db.check_schema::<Tagged>().await);
    refused(
        "create",
        &Tagged::new()
            .set(Tagged::name, "n")
            .set(Tagged::tags, ["a"])
            .set(Tagged::scores, [1])
            .create()
            .on(db)
            .await,
    );
    refused(
        "filter",
        &Tagged::filter(Tagged::tags.contains(["a"]))
            .all()
            .on(db)
            .await,
    );
    refused(
        "any",
        &Tagged::filter(Tagged::scores.any(1)).all().on(db).await,
    );
    refused(
        "update_all",
        &Tagged::query()
            .all_rows()
            .change()
            .set(Tagged::scores, [1])
            .update_all()
            .on(db)
            .await,
    );
    refused(
        "raw bind",
        &raw::execute("UPDATE q_tagged SET scores = ?")
            .bind(vec![1])
            .run()
            .on(db)
            .await,
    );
    // Reading one back is refused too.
    raw::execute("INSERT INTO q_tagged (name, tags, scores) VALUES ('n', '{}', '{}')")
        .run()
        .on(db)
        .await?;
    refused("read", &Tagged::query().all().on(db).await);
    raw::execute("DROP TABLE q_tagged").run().on(db).await?;
    Ok(())
}

/// docs/guide/querying.md §30.
async fn guide_arrays(db: &Db) -> Result<()> {
    let mug = Tagged::new()
        .set(Tagged::name, "mug")
        .set(Tagged::tags, ["kitchen", "gift"])
        .set(Tagged::scores, [4, 5])
        .create()
        .on(db)
        .await?;
    // Every one of these tags.
    let gifts = Tagged::filter(Tagged::tags.contains(["gift", "kitchen"]))
        .all()
        .on(db)
        .await?;
    // At least one of these tags.
    let either = Tagged::filter(Tagged::tags.overlaps(["garden", "gift"]))
        .count()
        .on(db)
        .await?;
    // One value among the elements.
    let fives = Tagged::filter(Tagged::scores.any(5)).count().on(db).await?;
    // The whole array is one value: it is compared and replaced as such.
    let mug = mug
        .change()
        .set(Tagged::scores, vec![5, 5, 5])
        .update()
        .on(db)
        .await?;
    let same = Tagged::filter(Tagged::scores.eq([5, 5, 5]))
        .count()
        .on(db)
        .await?;
    assert_eq!((gifts.len(), either, fives, same), (1, 1, 1, 1));
    mug.destroy().on(db).await?;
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
    window_checks(db).await?;
    guide_window(db).await?;
    bits_checks(db).await?;
    guide_bits(db).await?;
    raw_key_checks(db).await?;
    guide_raw_key(db).await?;
    insert_checks(db, &north).await?;
    guide_insert_many(db, &north).await?;
    limited_write_checks(db, &north).await?;
    guide_limited_write(db).await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    array_sqlite_checks(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("q_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    array_postgres_checks(&db).await?;
    for statement in ["DROP TABLE q_items", "DROP TABLE q_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
