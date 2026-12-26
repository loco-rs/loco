//! What a select reads back.
use loco_orm::expr::round_mode;
use loco_orm::expr::JsonPath;
use loco_orm::pg::{to_tsvector, PgRange, RangeOps, Tsvector, Weight};
use loco_orm::sql::{cast, extract, DatePart, RoundMode};
use loco_orm::Json;
use serde_json::{json, Value as Doc};
use std::ops::Bound;

use super::*;

#[model(table_name = "events")]
pub struct Event {
    pub id: Id<Event>,
    pub at: NaiveDateTime,
    pub args: Json<Doc>,
}

/// More names than a statement can carry as parameters.
#[tokio::test]
async fn a_list_of_texts_may_be_longer_than_the_parameter_limit() {
    for db in shops("own_qy_long_list").await {
        let limit = if db.dialect() == Dialect::Postgres {
            65_535
        } else {
            32_766
        };
        let mut names: Vec<String> = (0..=limit).map(|n| format!("it's {n}")).collect();
        names.push("South".into());
        let found = Shop::filter(Shop::name.in_list(names)).select(Shop::name);
        assert_eq!(found.all().on(&db).await.unwrap(), ["South"]);
    }
}

#[tokio::test]
async fn parts_of_a_time_and_numbers_in_a_document() {
    for db in shops("own_qy_parts").await {
        let (key, time, doc) = if db.dialect() == Dialect::Postgres {
            ("bigserial PRIMARY KEY", "timestamp", "jsonb")
        } else {
            ("INTEGER PRIMARY KEY", "text", "text")
        };
        run(
            &db,
            &format!("CREATE TABLE events (id {key}, at {time} NOT NULL, args {doc} NOT NULL)"),
        )
        .await;
        for id in [json!(42), json!("42"), json!(true)] {
            run(
                &db,
                &format!(
                    "INSERT INTO events (at, args) VALUES ('2024-03-05 14:30:15', '{}')",
                    json!({"tenant": {"id": id}})
                ),
            )
            .await;
        }
        for (part, want) in [
            (DatePart::Year, 2024),
            (DatePart::Month, 3),
            (DatePart::Day, 5),
            (DatePart::Hour, 14),
            (DatePart::Minute, 30),
            (DatePart::Second, 15),
            (DatePart::DayOfWeek, 2),
            (DatePart::DayOfYear, 65),
        ] {
            let read = Event::query().select(cast::<i64, _>(extract(part, Event::at)));
            assert_eq!(
                read.first().on(&db).await.unwrap(),
                Some(Some(want)),
                "{part:?}"
            );
        }
        // Only the number is one: not the text "42", and not `true`.
        let numbers = Event::query()
            .select(Event::args.number_at(&["tenant", "id"]))
            .order(Event::id.asc());
        assert_eq!(
            numbers.all().on(&db).await.unwrap(),
            [Some(42.0), None, None]
        );
    }
}

#[test]
fn another_table_read_under_the_name_of_the_model() {
    let archived = Shop::query().from_table("old_shops").select(Shop::name);
    assert_eq!(
        archived.to_sql(Dialect::Sqlite).unwrap(),
        r#"SELECT "shops"."name" FROM "old_shops" AS "shops""#
    );
    // Arel's PostgreSQL visitor leaves the `AS` out.
    assert_eq!(
        archived.to_sql(Dialect::Postgres).unwrap(),
        r#"SELECT "shops"."name" FROM "old_shops" "shops""#
    );
}

/// `Shop.select("rank").eager_load(:items)`: the projection keeps its place and its name before the columns Rails
/// writes as `tN_rM`.
#[tokio::test]
async fn a_projection_beside_eager_loaded_records() {
    for db in shops("own_qy_lead").await {
        let sent = support::statements(&db);
        let rows = Shop::query()
            .eager_load(Shop::items)
            .order((Shop::id.asc(), Item::id.asc()))
            .all_with(Shop::rank)
            .on(&db)
            .await
            .unwrap();
        let sql = sent.all().pop().unwrap();
        assert!(
            sql.starts_with(
                r#"SELECT "shops"."rank", "shops"."id" AS "t0_r0", "shops"."name" AS "t0_r1", "shops"."rank" AS "t0_r2", "items"."id" AS "t1_r0", "#
            ),
            "{sql}"
        );
        let read: Vec<_> = rows
            .iter()
            .map(|(shop, rank)| (shop.name.as_str(), shop.items().len(), *rank))
            .collect();
        assert_eq!(read, [("North", 2, 1), ("South", 1, -2)]);
    }
}

#[model(table_name = "stays")]
pub struct Stay {
    pub id: Id<Stay>,
    pub nights: PgRange<i64>,
}

#[tokio::test]
async fn the_range_operators_are_the_ones_named() {
    let Some(db) = common::pg("own_qy_ranges").await else {
        return;
    };
    run(
        &db,
        "CREATE TABLE stays (id bigserial PRIMARY KEY, nights int8range NOT NULL)",
    )
    .await;
    run(
        &db,
        "INSERT INTO stays (nights) VALUES ('[1,5)'), ('[4,6)'), ('[7,9)')",
    )
    .await;
    let nights = |low, high| PgRange::new(Bound::Included(low), Bound::Excluded(high));
    for (what, cond, want) in [
        (
            "overlaps",
            RangeOps::overlaps(Stay::nights, nights(4, 6)),
            vec![1, 2],
        ),
        (
            "contains",
            RangeOps::contains(Stay::nights, nights(2, 3)),
            vec![1],
        ),
        (
            "inside",
            RangeOps::contained_by(Stay::nights, nights(4, 9)),
            vec![2, 3],
        ),
    ] {
        let ids = Stay::filter(cond).order(Stay::id.asc()).ids().on(&db).await;
        let want: Vec<Id<Stay>> = want.into_iter().map(Id::new).collect();
        assert_eq!(ids.unwrap(), want, "{what}");
    }
}

/// `DISTINCT ON` keeps the first row of each group in the order asked for.
#[tokio::test]
async fn the_first_row_of_each_group() {
    for db in shops("own_qy_first").await {
        if db.dialect() == Dialect::Sqlite {
            let refused = Item::query().distinct_on(Item::shop_id).all().on(&db).await;
            assert!(matches!(refused, Err(Error::Unsupported { .. })));
            continue;
        }
        for (descending, wanted) in [(true, ["Tea", "Mug"]), (false, ["Coffee", "Mug"])] {
            let order = if descending {
                Item::name.desc()
            } else {
                Item::name.asc()
            };
            let first = Item::query().distinct_on(Item::shop_id).order(order);
            let rows = first.all().on(&db).await.unwrap();
            let names: Vec<_> = rows.iter().map(|r| r.name.as_str()).collect();
            assert_eq!(names, wanted);
        }
    }
}

/// `setweight` marks the words of a document; SQLite has no full-text type.
#[tokio::test]
async fn a_weight_on_the_words_of_a_document() {
    for db in shops("own_qy_weight").await {
        let words = to_tsvector("simple", Shop::name).set_weight(Weight::B);
        let read = Shop::query().order(Shop::id.asc()).select((words,));
        let read = read.all().on(&db).await;
        if db.dialect() == Dialect::Postgres {
            let read: Vec<_> = read.unwrap().into_iter().map(|r| r.0).collect();
            let wanted = ["'north':1B", "'south':1B"].map(Tsvector::new);
            assert_eq!(read, wanted);
        } else {
            let refused = read.unwrap_err();
            assert!(matches!(refused, Error::Unsupported { .. }), "{refused}");
        }
    }
}

#[model(table_name = "prices")]
pub struct Price {
    pub id: Id<Price>,
    pub amount: Decimal,
}

/// 19.99 * 100 is a little less than 1999 as a double, and a `numeric` keeps every digit.
#[tokio::test]
async fn a_rounding_mode_is_exact() {
    for db in shops("own_qy_rounding").await {
        let postgres = db.dialect() == Dialect::Postgres;
        let kind = if postgres { "numeric" } else { "real" };
        run(
            &db,
            &format!("CREATE TABLE prices (id bigint, amount {kind} NOT NULL)"),
        )
        .await;
        run(&db, "INSERT INTO prices VALUES (1, 19.99)").await;
        let cut = Price::query().select(round_mode(Price::amount, 2, RoundMode::Floor));
        let cut = cut.one().on(&db).await.unwrap();
        assert_eq!(cut, "19.99".parse::<Decimal>().unwrap());
        if postgres {
            run(&db, "UPDATE prices SET amount = 1.00000000001").await;
            let up = Price::query().select(round_mode(Price::amount, 0, RoundMode::Ceiling));
            assert_eq!(up.one().on(&db).await.unwrap(), Decimal::from(2));
        }
    }
}

#[model(table_name = "bulk_ones")]
pub struct One {
    pub id: Id<One>,
    pub a: Option<String>,
    pub b: Option<String>,
}

#[model(table_name = "bulk_twos")]
pub struct Two {
    pub id: Id<Two>,
    pub a: Option<String>,
    pub b: Option<String>,
}

/// Two bulk inserts of one size: each goes to its own table and columns.
#[tokio::test]
async fn bulk_inserts_do_not_borrow_each_others_statement() {
    for db in shops("own_qy_bulk").await {
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for table in ["bulk_ones", "bulk_twos"] {
            run(
                &db,
                &format!("CREATE TABLE {table} (id {key}, a text, b text)"),
            )
            .await;
        }
        let ones = (0..20).map(|_| One::new().set(One::a, "x"));
        One::insert_all(ones).run().on(&db).await.unwrap();
        let twos = (0..20).map(|_| Two::new().set(Two::a, "x"));
        Two::insert_all(twos).run().on(&db).await.unwrap();
        let more = (0..20).map(|_| One::new().set(One::b, "y"));
        One::insert_all(more).run().on(&db).await.unwrap();
        assert_eq!(One::query().count().on(&db).await.unwrap(), 40);
        assert_eq!(Two::query().count().on(&db).await.unwrap(), 20);
        let b = One::filter(One::b.eq("y"));
        assert_eq!(b.count().on(&db).await.unwrap(), 20);
    }
}

/// PostgreSQL takes `coalesce(name, $1)` and `coalesce(name, $2)` for two expressions (42P10, 42803): what a
/// `DISTINCT` or grouped select repeats is written with the same placeholder.
#[tokio::test]
async fn an_expression_with_a_value_can_be_repeated() {
    use loco_orm::sql::coalesce;
    for db in shops("own_qy_repeated").await {
        let db = &db;
        let name = || coalesce(Item::name, "none");
        let distinct = Item::query().select(name()).distinct().order(name().desc());
        assert_eq!(
            distinct.all().on(db).await.unwrap(),
            ["Tea", "Mug", "Coffee"]
        );
        let limited = Item::query()
            .filter(Item::name.ne("none"))
            .select(name())
            .distinct()
            .order(name())
            .limit(1)
            .offset(1);
        assert_eq!(limited.all().on(db).await.unwrap(), ["Mug"]);
        let grouped = Item::query()
            .group(name())
            .having(name().ne("Mug"))
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped["Tea"], 1);
        let rows = Item::query()
            .group(name())
            .select((name(), loco_orm::sql::count()))
            .order(name())
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 3);
        if db.dialect() == Dialect::Postgres {
            let firsts = Item::query()
                .distinct_on(name())
                .order(name())
                .all()
                .on(db)
                .await
                .unwrap();
            assert_eq!(firsts.len(), 3);
        }
    }
}

/// Rails `Table.new(:shops, as: "shops")`: an alias with the name of the table is none.
#[tokio::test]
async fn an_alias_with_the_tables_own_name_is_none() {
    loco_orm::alias!(Same = Shop as "shops");
    loco_orm::alias!(Other = Shop as "others");
    for db in shops("own_qy_same_alias").await {
        let dialect = db.dialect();
        let plain = Shop::query().to_sql(dialect).unwrap();
        let same = Shop::query().from_alias::<Same>();
        assert_eq!(same.to_sql(dialect).unwrap(), plain);
        let other = Shop::query().from_alias::<Other>();
        assert!(other.to_sql(dialect).unwrap().contains("\"others\""));
    }
}
