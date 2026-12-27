//! Window functions, rounding, grouping sets, arrays and the parts of a condition that only one database has.
use loco_orm::expr::{
    first_value, lag_by, lag_or, last_value, lead_by, lead_or, ntile, round_mode, JsonPath,
    RowCompare,
};
use loco_orm::migrate::Collation;
use loco_orm::pg::{MultirangeOps, PgMultirange, PgRange};
use loco_orm::sql::{cast, collate, count_of, cube, sum, RoundMode, Window};
use loco_orm::{Error, Json};
use serde_json::json;
use std::ops::Bound;

use super::*;

fn refused<T: std::fmt::Debug>(got: Result<T>) {
    let error = got.unwrap_err();
    assert!(matches!(error, Error::Unsupported { .. }), "{error}");
}

/// Tea, Coffee and Mug, by id.
#[tokio::test]
async fn window_functions_look_at_other_rows() {
    for db in shops("own_qf_window").await {
        let all = || Item::query().order(Item::id.asc());
        let by_id = || Window::new().order(Item::id.asc());
        let some = |name: &str| Some(name.to_owned());

        let two_back = all().select(lag_by(Item::name, 2).over(by_id()));
        assert_eq!(
            two_back.all().on(&db).await.unwrap(),
            [None, None, some("Tea")]
        );
        let two_on = all().select(lead_by(Item::name, 2).over(by_id()));
        assert_eq!(
            two_on.all().on(&db).await.unwrap(),
            [some("Mug"), None, None]
        );
        let or = || "-".to_owned();
        let back = all().select(lag_or(Item::name, 1, or()).over(by_id()));
        assert_eq!(back.all().on(&db).await.unwrap(), ["-", "Tea", "Coffee"]);
        let on = all().select(lead_or(Item::name, 1, or()).over(by_id()));
        assert_eq!(on.all().on(&db).await.unwrap(), ["Coffee", "Mug", "-"]);
        let first = all().select(first_value(Item::name).over(by_id()));
        assert_eq!(first.all().on(&db).await.unwrap(), ["Tea", "Tea", "Tea"]);
        // The frame ends at the current row, so the last value is the row's own.
        let last = all().select(last_value(Item::name).over(by_id()));
        assert_eq!(last.all().on(&db).await.unwrap(), ["Tea", "Coffee", "Mug"]);
        let halves = all().select(ntile(2).over(by_id()));
        assert_eq!(halves.all().on(&db).await.unwrap(), [1, 1, 2]);
    }
}

/// Rails' `BigDecimal` rounding modes, on both sides of zero.
#[tokio::test]
async fn each_rounding_mode_on_both_sides_of_zero() {
    for db in shops("own_qf_round").await {
        let kind = if db.dialect() == Dialect::Postgres {
            "numeric"
        } else {
            "real"
        };
        run(
            &db,
            &format!("CREATE TABLE marks (id bigint, amount {kind} NOT NULL)"),
        )
        .await;
        run(
            &db,
            "INSERT INTO marks VALUES (1, 2.5), (2, -2.5), (3, 3.5), (4, 2.25), (5, -2.25)",
        )
        .await;
        for (mode, want) in [
            (RoundMode::Floor, [2, -3, 3, 2, -3]),
            (RoundMode::Ceiling, [3, -2, 4, 3, -2]),
            (RoundMode::TowardZero, [2, -2, 3, 2, -2]),
            (RoundMode::HalfDown, [2, -2, 3, 2, -2]),
            (RoundMode::HalfEven, [2, -2, 4, 2, -2]),
        ] {
            let got = Mark::query()
                .order(Mark::id.asc())
                .select(round_mode(Mark::amount, 0, mode));
            assert_eq!(
                got.all().on(&db).await.unwrap(),
                want.map(Decimal::from),
                "{mode:?}"
            );
        }
    }
}

#[model(table_name = "marks")]
pub struct Mark {
    pub id: Id<Mark>,
    pub amount: Decimal,
}

#[model(table_name = "small_numbers")]
pub struct Small {
    pub id: Id<Small>,
    pub two: i16,
    pub four: i32,
}

/// More numbers than a statement can carry as parameters, for the narrower integer columns.
#[tokio::test]
async fn a_list_of_small_numbers_may_be_longer_than_the_parameter_limit() {
    for db in shops("own_qf_small").await {
        run(
            &db,
            "CREATE TABLE small_numbers (id bigint, two smallint NOT NULL, four integer NOT NULL)",
        )
        .await;
        run(
            &db,
            "INSERT INTO small_numbers VALUES (1, 7, 70000), (2, -9, -9)",
        )
        .await;
        let two = Small::filter(Small::two.in_list((0..70_000).map(|n| (n % 20_000) as i16)));
        assert_eq!(two.pluck(Small::id).on(&db).await.unwrap().len(), 1);
        let four = Small::filter(Small::four.in_list(1..=70_000));
        assert_eq!(four.pluck(Small::id).on(&db).await.unwrap().len(), 1);
    }
}

/// SQLite keeps any integer in any column: an expression whose result does not fit the field is refused there, as
/// PostgreSQL refuses it.
#[tokio::test]
async fn an_expression_past_the_columns_range_is_not_stored() {
    for db in shops("own_qf_narrow").await {
        run(
            &db,
            "CREATE TABLE small_numbers (id bigint, two smallint NOT NULL, four integer NOT NULL)",
        )
        .await;
        run(&db, "INSERT INTO small_numbers VALUES (1, 300, 70000)").await;
        let first = || Small::filter(Small::four.gt(0)).change();
        first()
            .set(Small::two, Small::two * 200)
            .update_all()
            .on(&db)
            .await
            .unwrap_err();
        first()
            .set(Small::four, Small::four * 70_000)
            .update_all()
            .on(&db)
            .await
            .unwrap_err();
        first()
            .set(Small::two, Small::two * 100)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        first()
            .set(Small::four, Small::four * 3)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        let row = Small::query()
            .pluck((Small::two, Small::four))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(row, [(30_000, 210_000)]);
    }
}

#[tokio::test]
async fn subtotals_with_cube() {
    for db in shops("own_qf_cube").await {
        let read = Item::query()
            .group(cube((Item::shop_id,)))
            .select(count_of(Item::id));
        let counts = read.all().on(&db).await;
        if db.dialect() == Dialect::Postgres {
            let mut counts = counts.unwrap();
            counts.sort_unstable();
            assert_eq!(counts, [1, 2, 3]);
        } else {
            refused(counts);
        }
    }
}

#[tokio::test]
async fn names_compared_without_case() {
    for db in shops("own_qf_collate").await {
        let found =
            Item::filter(collate(Item::name, Collation::NoCase).eq("TEA")).pluck(Item::name);
        let found = found.on(&db).await;
        if db.dialect() == Dialect::Postgres {
            refused(found);
        } else {
            assert_eq!(found.unwrap(), ["Tea"]);
        }
        let matched = Item::filter(Item::name.regexp("^[TM]"))
            .order(Item::id.asc())
            .pluck(Item::name);
        let matched = matched.on(&db).await;
        if db.dialect() == Dialect::Postgres {
            assert_eq!(matched.unwrap(), ["Tea", "Mug"]);
        } else {
            refused(matched);
        }
    }
}

#[model(table_name = "letters")]
pub struct Letter {
    pub id: Id<Letter>,
    pub meta: Json<serde_json::Value>,
}

#[tokio::test]
async fn a_boolean_in_a_document() {
    for db in shops("own_qf_json").await {
        let doc = if db.dialect() == Dialect::Postgres {
            "jsonb"
        } else {
            "text"
        };
        run(
            &db,
            &format!("CREATE TABLE letters (id bigint, meta {doc} NOT NULL)"),
        )
        .await;
        for (id, open) in [
            (1, json!(true)),
            (2, json!(false)),
            (3, json!("true")),
            (4, json!(1)),
        ] {
            run(
                &db,
                &format!(
                    "INSERT INTO letters VALUES ({id}, '{}')",
                    json!({ "open": open })
                ),
            )
            .await;
        }
        let read = Letter::query()
            .order(Letter::id.asc())
            .select(Letter::meta.bool_at(&["open"]));
        assert_eq!(
            read.all().on(&db).await.unwrap(),
            [Some(true), Some(false), None, None]
        );
        // A quote does not end the key.
        let quoted = json!({ "o\"pen": true, "o": { "pen": false } });
        run(&db, &format!("INSERT INTO letters VALUES (5, '{quoted}')")).await;
        let odd = Letter::query()
            .order(Letter::id.asc())
            .select(Letter::meta.bool_at(&["o\"pen"]));
        assert_eq!(
            odd.all().on(&db).await.unwrap(),
            [None, None, None, None, Some(true)]
        );
    }
}

#[model(table_name = "seasons")]
pub struct Season {
    pub id: Id<Season>,
    pub weeks: Option<PgMultirange<i32>>,
    pub tags: Vec<String>,
    pub flags: Vec<bool>,
}

#[tokio::test]
async fn several_ranges_in_one_column() {
    let span = |lo, hi| PgRange::new(Bound::Included(lo), Bound::Excluded(hi));
    for db in shops("own_qf_multi").await {
        if db.dialect() != Dialect::Postgres {
            refused(Season::query().select(Season::weeks).all().on(&db).await);
            refused(
                Season::query()
                    .select(Season::weeks.range_count())
                    .all()
                    .on(&db)
                    .await,
            );
            refused(
                Season::filter(Season::weeks.overlaps_range(span(1, 2)))
                    .pluck(Season::id)
                    .on(&db)
                    .await,
            );
            refused(
                Season::query()
                    .select(cast::<Vec<String>, _>(Season::tags))
                    .all()
                    .on(&db)
                    .await,
            );
            continue;
        }
        run(
            &db,
            "CREATE TABLE seasons (id bigint, weeks int4multirange, tags text[] NOT NULL, flags bool[] NOT NULL)",
        )
        .await;
        run(
            &db,
            "INSERT INTO seasons VALUES (1, '{[1,3),[5,9)}', '{a,b}', '{t,t}'), (2, NULL, '{}', '{t,f}')",
        )
        .await;
        let all = || Season::query().order(Season::id.asc());
        assert_eq!(
            all().select(Season::weeks).all().on(&db).await.unwrap(),
            [Some(PgMultirange::new(vec![span(1, 3), span(5, 9)])), None]
        );
        assert_eq!(
            all()
                .select(Season::weeks.range_count())
                .all()
                .on(&db)
                .await
                .unwrap(),
            [Some(2), None]
        );
        let hit = Season::filter(Season::weeks.overlaps_range(span(2, 5)));
        assert_eq!(hit.pluck(Season::id).on(&db).await.unwrap().len(), 1);
        let read = all()
            .select(cast::<Vec<String>, _>(Season::tags))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(read, [vec!["a".to_owned(), "b".to_owned()], vec![]]);
        // The answer of an `= ANY (..)` is a value of its own beside another operator.
        let any = Season::filter(Season::tags.any("a")).pluck(Season::id);
        assert_eq!(any.on(&db).await.unwrap().len(), 1);
        let every = Season::filter(!Season::flags.all(true)).pluck(Season::id);
        assert_eq!(every.on(&db).await.unwrap().len(), 1);
    }
}

#[model(table_name = "samples")]
pub struct Sample {
    pub id: Id<Sample>,
    pub small: Vec<f32>,
    pub large: Vec<f64>,
}

#[tokio::test]
async fn numbers_that_are_not_finite_in_an_array() {
    for db in shops("own_qf_floats").await {
        if db.dialect() != Dialect::Postgres {
            continue;
        }
        run(&db, "CREATE TABLE samples (id bigserial PRIMARY KEY, small real[] NOT NULL, large float8[] NOT NULL)")
            .await;
        let made = Sample::new()
            .set(
                Sample::small,
                vec![0.1, f32::INFINITY, f32::NEG_INFINITY, f32::NAN],
            )
            .set(
                Sample::large,
                vec![0.1, f64::INFINITY, f64::NEG_INFINITY, f64::NAN],
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        let read = Sample::find(made.id).on(&db).await.unwrap();
        assert_eq!(read.small[..3], [0.1, f32::INFINITY, f32::NEG_INFINITY]);
        assert_eq!(read.large[..3], [0.1, f64::INFINITY, f64::NEG_INFINITY]);
        assert!(read.small[3].is_nan() && read.large[3].is_nan());
        let text = raw::query::<(String,)>("SELECT small::text FROM samples");
        assert_eq!(
            text.one().on(&db).await.unwrap().0,
            "{0.1,Infinity,-Infinity,NaN}"
        );
    }
}

/// `where([:shop_id, :name] => ..)` on both sides of a comparison.
#[tokio::test]
async fn pairs_of_columns_are_compared_together() {
    for db in shops("own_qf_pairs").await {
        let id = |n: i64| Id::<Shop>::new(n);
        let pair = |shop: i64, name: &str| (id(shop), name.to_owned());
        let found = Item::filter((Item::shop_id, Item::name).in_list([
            pair(1, "Mug"),
            pair(2, "Mug"),
            pair(1, "Tea"),
        ]))
        .order(Item::id.asc())
        .pluck(Item::name);
        assert_eq!(found.on(&db).await.unwrap(), ["Tea", "Mug"]);
    }
}

/// A sum keeps the names the reader knows, and its total is not cut to the width of the column.
#[tokio::test]
async fn a_condition_inside_a_total() {
    for db in shops("own_qf_filter").await {
        let read =
            Shop::query().select((sum(Shop::rank), sum(Shop::rank).filter(Shop::rank.gt(0))));
        assert_eq!(read.one().on(&db).await.unwrap(), (Some(-1), Some(1)));
    }
}

/// Rails' `Duration.build`: a number of seconds has its years, months and days.
#[test]
fn a_number_of_seconds_is_an_interval_of_parts() {
    use loco_orm::pg::PgInterval;
    let text = |seconds: f64| PgInterval::from_seconds(seconds).map(PgInterval::iso8601);
    for (seconds, iso) in [
        (2_208_986_640.0, "P70Y"),
        (36_000.0, "PT10H"),
        (2_629_746.0 + 86_400.0 + 1.25, "P1M1DT1.25S"),
        (-90_000.0, "P-1DT-1H"),
        (0.0, "PT0S"),
    ] {
        assert_eq!(text(seconds).as_deref(), Some(iso), "{seconds}");
    }
    for none in [f64::NAN, f64::INFINITY, 1e18] {
        assert_eq!(text(none), None, "{none}");
    }
}
