//! What is written is what is read back, or the write is refused: every column type, through
//! every write path, on both databases, with generated values and the known hard ones.

use super::common::{self, F};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, Timelike, Utc};
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::{excluded, raw, Date, Decimal, Graph, Json, Time, Timestamp, Uuid};
use rust_decimal::RoundingStrategy::MidpointAwayFromZero;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Debug;

#[model(table_name = "shelves")]
#[has_many(wides: Wide, foreign_key = shelf_id)]
#[has_many(lists: Lists, foreign_key = shelf_id)]
pub struct Shelf {
    pub id: Id<Self>,
    pub name: String,
}

#[db_enum]
pub enum Mood {
    Calm,
    Loud,
}

/// A document with a float in it: JSON has no NaN.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub points: f64,
    pub note: Option<String>,
}

#[model(table_name = "wides")]
#[belongs_to(shelf: Shelf, foreign_key = shelf_id)]
pub struct Wide {
    pub id: Id<Self>,
    pub shelf_id: Option<Id<Shelf>>,
    pub code: String,
    pub a_bool: Option<bool>,
    pub a_small: Option<i16>,
    pub a_int: Option<i32>,
    pub a_big: Option<i64>,
    pub a_real: Option<f32>,
    pub a_double: Option<f64>,
    pub a_decimal: Option<Decimal>,
    #[column(decimal(10, 2))]
    pub a_price: Option<Decimal>,
    /// The same column as `a_price`; the field does not say what it holds.
    pub a_plain_price: Option<Decimal>,
    pub a_text: Option<String>,
    pub a_name: Option<String>,
    #[column(char = 4)]
    pub a_char: Option<String>,
    pub a_blob: Option<Vec<u8>>,
    pub a_date: Option<Date>,
    pub a_time: Option<Time>,
    pub a_naive: Option<NaiveDateTime>,
    pub a_stamp: Option<Timestamp>,
    pub a_uuid: Option<Uuid>,
    pub a_json: Option<Value>,
    pub a_jsonb: Option<Value>,
    pub a_score: Option<Json<Score>>,
    pub a_mood: Option<Mood>,
}

#[model(table_name = "lists")]
#[belongs_to(shelf: Shelf, foreign_key = shelf_id)]
pub struct Lists {
    pub id: Id<Self>,
    pub shelf_id: Option<Id<Shelf>>,
    pub code: String,
    pub bools: Option<Vec<Option<bool>>>,
    pub smalls: Option<Vec<Option<i16>>>,
    pub ints: Option<Vec<Option<i32>>>,
    pub bigs: Option<Vec<Option<i64>>>,
    pub reals: Option<Vec<Option<f32>>>,
    pub doubles: Option<Vec<Option<f64>>>,
    pub decimals: Option<Vec<Option<Decimal>>>,
    pub texts: Option<Vec<Option<String>>>,
    pub blobs: Option<Vec<Option<Vec<u8>>>>,
    pub dates: Option<Vec<Option<Date>>>,
    pub times: Option<Vec<Option<Time>>>,
    pub naives: Option<Vec<Option<NaiveDateTime>>>,
    pub stamps: Option<Vec<Option<Timestamp>>>,
    pub uuids: Option<Vec<Option<Uuid>>>,
    pub docs: Option<Vec<Option<Value>>>,
}

fn base(s: &mut loco_orm::migrate::Schema) {
    s.create_table("shelves", |t| {
        t.id();
        t.text("name").not_null();
    });
    s.create_table("wides", |t| {
        t.id();
        t.bigint("shelf_id").null();
        t.text("code").not_null().unique();
        t.boolean("a_bool").null();
        t.small_integer("a_small").null();
        t.integer("a_int").null();
        t.bigint("a_big").null();
        t.real("a_real").null();
        t.double("a_double").null();
        t.decimal_unbounded("a_decimal").null();
        t.decimal("a_price", 10, 2).null();
        t.decimal("a_plain_price", 10, 2).null();
        t.text("a_text").null();
        t.string("a_name").limit(5).null();
        t.char("a_char", 4).null();
        t.binary("a_blob").null();
        t.date("a_date").null();
        t.time("a_time").null();
        t.timestamp_naive("a_naive").null();
        t.timestamp("a_stamp").null();
        t.uuid("a_uuid").null();
        t.json("a_json").null();
        t.jsonb("a_jsonb").null();
        t.jsonb("a_score").null();
        t.text("a_mood").null();
    });
}

/// The rest of this statement's columns: `Lists` is PostgreSQL only.
const LISTS: &str = "CREATE TABLE lists (id bigserial PRIMARY KEY, shelf_id bigint, \
     code text NOT NULL UNIQUE, bools bool[], smalls int2[], ints int4[], bigs int8[], \
     reals float4[], doubles float8[], decimals numeric[], texts text[], blobs bytea[], \
     dates date[], times time[], naives timestamp[], stamps timestamptz[], uuids uuid[], \
     docs jsonb[])";

/// A small generator (splitmix64): the same values on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn int(&mut self) -> i64 {
        let shift = self.below(64);
        i64::from_ne_bytes(self.next().to_ne_bytes()) >> shift
    }
    fn text(&mut self, most: u64) -> String {
        const LETTERS: [char; 12] = [
            'a', 'Z', ' ', '0', '%', '_', '\'', '\\', 'é', '漢', '🦀', '\n',
        ];
        (0..self.below(most + 1))
            .map(|_| LETTERS[usize::try_from(self.below(12)).unwrap()])
            .collect()
    }
    fn decimal(&mut self) -> Decimal {
        let digits = i128::from(self.int()) * i128::from(self.below(1 << 24) + 1);
        Decimal::from_i128_with_scale(digits, u32::try_from(self.below(12)).unwrap())
    }
    fn day(&mut self) -> Date {
        let days = i64::try_from(self.below(1_000_000)).unwrap();
        NaiveDate::from_ymd_opt(1, 1, 1).unwrap() + Duration::days(days)
    }
    fn time(&mut self) -> Time {
        let micros = u32::try_from(self.below(1_000_000)).unwrap();
        NaiveTime::from_num_seconds_from_midnight_opt(
            u32::try_from(self.below(86_400)).unwrap(),
            micros * 1000,
        )
        .unwrap()
    }
    fn json(&mut self, depth: u32) -> Value {
        match self.below(if depth == 0 { 5 } else { 7 }) {
            0 => Value::Null,
            1 => json!(self.int()),
            2 => json!(f64::from_bits(self.next())),
            3 => json!(self.text(6)),
            4 => json!(self.next()),
            5 => (0..self.below(4)).map(|_| self.json(depth - 1)).collect(),
            _ => Value::Object(
                (0..self.below(4))
                    .map(|i| (format!("k{i}"), self.json(depth - 1)))
                    .collect(),
            ),
        }
    }
}

fn nested(levels: usize) -> Value {
    (0..levels).fold(json!(1), |v, _| json!([v]))
}

/// `NaN` equals itself here, and `-0.0` is not `0.0`.
fn same<T: PartialEq + Debug>(a: &T, b: &T) -> bool {
    a == b || format!("{a:?}") == format!("{b:?}")
}

/// What a run saw: the refusals, and what is wrong.
#[derive(Default)]
struct Log {
    refused: Vec<String>,
    wrong: Vec<String>,
}

impl Log {
    fn check(&mut self, ok: bool, wrong: impl FnOnce() -> String) {
        if !ok {
            self.wrong.push(wrong().chars().take(400).collect());
        }
    }
    /// Print the refusals (`--nocapture`) and fail on anything wrong.
    fn finish(self) {
        for line in self.refused.iter().filter(|line| line.contains(" create:")) {
            eprintln!("refused: {line}");
        }
        assert!(
            self.wrong.is_empty(),
            "{} wrong:\n{}",
            self.wrong.len(),
            self.wrong.join("\n")
        );
    }
}

/// A refusal says which column it is about.
fn names_column(error: &Error, column: &str) -> bool {
    match error {
        Error::UnstorableValue { column: c, .. }
        | Error::ValueOutOfRange { column: c, .. }
        | Error::ValueTooLong { column: c, .. } => c.as_deref().is_some_and(|c| c == column),
        Error::NotNullViolation { .. } => error.to_string().contains(column),
        _ => false,
    }
}

macro_rules! ranged {
    (ord, $log:ident, $db:expr, $model:ident, $field:ident, $stored:expr, $id:expr) => {{
        let hit = $model::query()
            .filter($model::$field.ge($stored.clone()))
            .filter($model::$field.le($stored.clone()))
            .filter($model::id.eq($id))
            .count()
            .on($db)
            .await
            .unwrap();
        $log.check(hit == 1, || {
            format!("{}: ge/le does not find {:?}", stringify!($field), $stored)
        });
    }};
    (eq, $log:ident, $db:expr, $model:ident, $field:ident, $stored:expr, $id:expr) => {{}};
}

/// Write each value through each path; every write reads back equal or is refused whole.
macro_rules! check {
    ($log:ident, $db:expr, $model:ident, $table:ident, $field:ident, $kind:ident, $values:expr, $want:expr) => {{
        let db: &Db = $db;
        let column = stringify!($field);
        let shelf = Shelf::new()
            .set(Shelf::name, column)
            .create()
            .on(db)
            .await
            .unwrap();
        for (n, value) in $values.into_iter().enumerate() {
            raw::execute(concat!("DELETE FROM ", stringify!($table)))
                .run()
                .on(db)
                .await
                .unwrap();
            let seed = |code: &str| $model::new().set($model::code, code.to_owned());
            let new = |code: &str| seed(code).set($model::$field, value.clone());
            let old = seed("old").create().on(db).await.unwrap();
            let mut outcomes: Vec<(&str, Result<Option<_>>)> = Vec::new();
            outcomes.push((
                "create",
                new("create").create().on(db).await.map(|r| Some(r.$field)),
            ));
            outcomes.push((
                "create in a transaction",
                db.transaction(async |tx| {
                    // The refused write does not end the transaction.
                    let first = tx
                        .transaction(async |sp| {
                            new("tx").create().on(sp).await.map(|r| Some(r.$field))
                        })
                        .await;
                    seed("after").create().on(tx).await?;
                    Ok::<_, Error>(first)
                })
                .await
                .unwrap(),
            ));
            outcomes.push((
                "insert_all",
                $model::insert_all([seed("bulk0").set($model::$field, None), new("bulk1")])
                    .run()
                    .on(db)
                    .await
                    .map(|_| None),
            ));
            outcomes.push((
                "insert_all returning",
                $model::insert_all([new("ret")])
                    .returning()
                    .on(db)
                    .await
                    .map(|mut r| r.pop().map(|r| r.$field)),
            ));
            outcomes.push((
                "upsert, new",
                $model::upsert(new("up"))
                    .on_conflict($model::code)
                    .update_all_columns()
                    .returning()
                    .on(db)
                    .await
                    .map(|r| r.map(|r| r.$field)),
            ));
            seed("up2").create().on(db).await.unwrap();
            outcomes.push((
                "upsert, stored",
                $model::upsert(new("up2"))
                    .on_conflict($model::code)
                    .update_all_columns()
                    .returning()
                    .on(db)
                    .await
                    .map(|r| r.map(|r| r.$field)),
            ));
            seed("up3").create().on(db).await.unwrap();
            outcomes.push((
                "upsert, set",
                $model::upsert(seed("up3"))
                    .on_conflict($model::code)
                    .set($model::$field, value.clone())
                    .run()
                    .on(db)
                    .await
                    .map(|_| None),
            ));
            let upd = seed("upd").create().on(db).await.unwrap();
            outcomes.push((
                "update",
                upd.change()
                    .set($model::$field, value.clone())
                    .update()
                    .on(db)
                    .await
                    .map(|r| Some(r.$field)),
            ));
            seed("all").create().on(db).await.unwrap();
            outcomes.push((
                "update_all",
                $model::filter($model::code.eq("all"))
                    .change()
                    .set($model::$field, value.clone())
                    .update_all()
                    .on(db)
                    .await
                    .map(|_| None),
            ));
            outcomes.push((
                "nested",
                Graph::of(&shelf)
                    .has_many(Shelf::$table, new("nest"))
                    .save()
                    .on(db)
                    .await
                    .map(|_| None),
            ));

            // Every row can be read, and a refused write left none behind.
            let rows = match $model::query().all().on(db).await {
                Ok(rows) => rows,
                Err(e) => {
                    $log.check(false, || {
                        format!("{column}: the table does not read back after {value:?}: {e}")
                    });
                    continue;
                }
            };
            let row = |code: &str| rows.iter().find(|r| r.code == code);
            assert!(row("old").is_some_and(|r| r.$field.is_none() && r.id == old.id));
            assert!(row("after").is_some());
            for ((path, outcome), code) in outcomes.into_iter().zip([
                "create", "tx", "bulk1", "ret", "up", "up2", "up3", "upd", "all", "nest",
            ]) {
                let what = format!("{column} #{n} {path}");
                let changes = ["up2", "up3", "upd", "all"].contains(&code);
                match outcome {
                    Err(e) => {
                        $log.check(names_column(&e, column), || format!("{what}: {e:?}"));
                        let untouched = match row(code) {
                            None => !changes,
                            Some(row) => changes && row.$field.is_none(),
                        };
                        $log.check(
                            untouched && (code != "bulk1" || row("bulk0").is_none()),
                            || format!("{what}: refused but stored {value:?}: {e}"),
                        );
                        $log.refused.push(format!("{what}: {e}"));
                    }
                    Ok(record) => {
                        let Some(stored) = row(code) else {
                            $log.check(false, || format!("{what}: no row"));
                            continue;
                        };
                        let (id, stored) = (stored.id, &stored.$field);
                        $log.check(record.as_ref().is_none_or(|r| same(r, stored)), || {
                            format!("{what}: record {record:?}, row {stored:?}")
                        });
                        let want = Some($want(value.clone()));
                        $log.check(same(&want, stored), || {
                            format!("{what}: wrote {want:?}, read {stored:?}")
                        });
                        // A field that casts for its column casts what a finder is given too; one
                        // that does not finds the value the record holds.
                        let by = if ["a_name", "a_plain_price"].contains(&column) {
                            want.clone().unwrap()
                        } else {
                            value.clone()
                        };
                        let hit = $model::query()
                            .filter($model::$field.eq(by.clone()))
                            .filter($model::id.eq(id))
                            .count()
                            .on(db)
                            .await;
                        $log.check(matches!(hit, Ok(1)), || {
                            format!("{what}: eq {by:?} finds {hit:?}, row {stored:?}")
                        });
                        ranged!($kind, $log, db, $model, $field, by, id);
                    }
                }
            }
        }
    }};
}

/// Values no generator is likely to hit.
#[allow(clippy::too_many_lines, reason = "one list per column type")]
async fn check_wide(db: &Db, log: &mut Log) {
    let mut rng = Rng(7);
    let many = 12;
    macro_rules! wide {
        ($field:ident, $kind:ident, [$($edge:expr),* $(,)?], |$r:ident| $made:expr) => {
            wide!($field, $kind, [$($edge),*], |$r| $made, |v| v)
        };
        ($field:ident, $kind:ident, [$($edge:expr),* $(,)?], |$r:ident| $made:expr, $want:expr) => {{
            let mut values = vec![$($edge),*];
            for _ in 0..many {
                let $r = &mut rng;
                values.push($made);
            }
            check!(log, db, Wide, wides, $field, $kind, values, $want);
        }};
    }
    let postgres = db.dialect() == loco_orm::Dialect::Postgres;
    let cents = |v: Decimal| v.round_dp_with_strategy(2, MidpointAwayFromZero);
    let dec = |s: &str| s.parse::<Decimal>().unwrap();
    let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
    let leap = NaiveTime::from_hms_micro_opt(23, 59, 59, 1_000_000).unwrap();
    // Both databases keep microseconds.
    let micros = |t: NaiveTime| t.with_nanosecond(t.nanosecond() / 1000 * 1000).unwrap();
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();

    wide!(a_bool, ord, [true, false], |r| r.below(2) == 0);
    wide!(a_small, ord, [i16::MIN, i16::MAX, 0], |r| {
        i16::from_ne_bytes([r.next().to_ne_bytes()[0], r.next().to_ne_bytes()[1]])
    });
    wide!(a_int, ord, [i32::MIN, i32::MAX, 0], |r| i32::try_from(
        r.int() >> 32
    )
    .unwrap());
    wide!(a_big, ord, [i64::MIN, i64::MAX, (1 << 53) + 1], |r| r.int());
    wide!(
        a_real,
        ord,
        [
            0.0,
            -0.0,
            f32::MAX,
            f32::MIN_POSITIVE,
            f32::from_bits(1),
            0.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY
        ],
        |r| f32::from_bits(u32::try_from(r.next() >> 32).unwrap())
    );
    wide!(
        a_double,
        ord,
        [
            0.0,
            -0.0,
            f64::MAX,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            0.1,
            1e16,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY
        ],
        |r| f64::from_bits(r.next())
    );
    wide!(
        a_decimal,
        ord,
        [
            dec("0"),
            dec("0.1"),
            dec("123456789012345678.0123456789"),
            dec("1234567.1234567891"),
            dec("123456789012345.67"),
            dec("99999999999999.99"),
            dec("9223372036854775807"),
            dec("9223372036854775808"),
            dec("0.0000000000000000000000000001"),
            Decimal::MAX,
            Decimal::MIN,
        ],
        |r| r.decimal()
    );
    wide!(
        a_price,
        ord,
        [
            dec("2.675"),
            dec("2.665"),
            dec("-0.005"),
            dec("99999999.99"),
            dec("99999999.995"),
            dec("123456789012"),
            Decimal::MAX
        ],
        |r| r.decimal(),
        cents
    );
    wide!(
        a_plain_price,
        ord,
        [
            dec("2.675"),
            dec("-0.005"),
            dec("1.10"),
            dec("99999999.99"),
            dec("99999999.995"),
            dec("123456789012")
        ],
        |r| r.decimal(),
        |v: Decimal| if postgres { cents(v) } else { v }
    );
    wide!(
        a_text,
        ord,
        [
            String::new(),
            " a ".into(),
            "a\0b".into(),
            "\0".into(),
            "'".into(),
            "x".repeat(100_000)
        ],
        |r| r.text(20)
    );
    wide!(
        a_name,
        ord,
        [
            String::new(),
            "abcde".into(),
            "漢字かなé".into(),
            "abcdef".into(),
            "abcde  ".into(),
            "a    ".into()
        ],
        |r| r.text(7),
        |v: String| {
            // `varchar(5)` takes a longer text when only spaces are past the limit, without them.
            if postgres {
                v.chars().take(5).collect()
            } else {
                v
            }
        }
    );
    wide!(
        a_char,
        ord,
        [
            "ab".to_owned(),
            "abcd".into(),
            "abcde".into(),
            "ab  ".into(),
            String::new()
        ],
        |r| r.text(5),
        |v: String| v.trim_end_matches(' ').to_owned()
    );
    wide!(a_blob, ord, [Vec::new(), vec![0], vec![0, 255, 0]], |r| r
        .next()
        .to_ne_bytes()
        .to_vec());
    wide!(
        a_date,
        ord,
        [
            day(1, 1, 1),
            day(9999, 12, 31),
            day(0, 12, 31),
            day(-4712, 1, 1),
            day(10_000, 1, 1),
            day(262_000, 1, 1),
            day(-262_000, 1, 1)
        ],
        |r| r.day()
    );
    wide!(
        a_time,
        ord,
        [
            NaiveTime::MIN,
            NaiveTime::from_hms_micro_opt(23, 59, 59, 999_999).unwrap(),
            leap,
            NaiveTime::from_hms_nano_opt(1, 2, 3, 123_456_789).unwrap()
        ],
        |r| r.time(),
        micros
    );
    wide!(
        a_naive,
        ord,
        [
            day(1969, 12, 31).and_time(leap),
            day(1, 1, 1).and_time(NaiveTime::MIN),
            day(10_000, 1, 1).and_time(NaiveTime::MIN),
            day(-1, 1, 1).and_time(NaiveTime::MIN),
            day(2020, 1, 1)
                .and_hms_nano_opt(1, 2, 3, 123_456_789)
                .unwrap()
        ],
        |r| r.day().and_time(r.time()),
        |v: NaiveDateTime| v.date().and_time(micros(v.time()))
    );
    wide!(
        a_stamp,
        ord,
        [
            at("2016-12-31T23:59:60Z"),
            at("2016-12-31T23:59:60.5Z"),
            at("0001-01-01T00:00:00Z"),
            at("2024-02-29T12:00:00.123456789Z"),
            at("9999-12-31T23:59:59.999999Z"),
            day(10_000, 1, 1).and_time(NaiveTime::MIN).and_utc()
        ],
        |r| r.day().and_time(r.time()).and_utc(),
        |v: Timestamp| v.date_naive().and_time(micros(v.time())).and_utc()
    );
    wide!(a_uuid, ord, [Uuid::nil(), Uuid::max()], |r| {
        Uuid::from_u64_pair(r.next(), r.next())
    });
    let documents = || {
        vec![
            nested(126),
            nested(127),
            nested(128),
            nested(300),
            json!({"a": "x\0y"}),
            json!({"a\0": 1}),
            Value::Null,
            json!(1e16),
            json!(1.0),
            json!(-0.0),
            json!(1e300),
            json!(u64::MAX),
            json!([]),
            json!({"b": 1, "a": {"c": null}}),
        ]
    };
    let mut values = documents();
    values.extend((0..30).map(|_| rng.json(3)));
    // A JSON column of SQLite holds a document that is only a number as a number: `1.0` reads `1`.
    let whole = |v: Value| match v.as_f64() {
        Some(f) if !postgres && v.is_f64() && f.fract() == 0.0 && f.abs() < 9e18 => json!(f as i64),
        // `jsonb` writes `1.0e+16` out as an integer, as it does for Rails.
        Some(f) if postgres && v.is_f64() && (1e16..9e18).contains(&f.abs()) => json!(f as i64),
        _ => v,
    };
    check!(log, db, Wide, wides, a_json, eq, values.clone(), whole);
    check!(log, db, Wide, wides, a_jsonb, eq, values, whole);
    let score = |points, note: Option<&str>| {
        Json(Score {
            points,
            note: note.map(Into::into),
        })
    };
    wide!(
        a_score,
        eq,
        [
            score(f64::NAN, None),
            score(f64::INFINITY, Some("x")),
            score(1e16, None),
            score(0.1, Some("\0")),
            score(-0.0, None)
        ],
        |r| score(r.below(1 << 60) as f64 / 1024.0, Some(&r.text(5)))
    );
    wide!(
        a_mood,
        ord,
        [Mood::Calm, Mood::Loud],
        |r| if r.below(2) == 0 {
            Mood::Calm
        } else {
            Mood::Loud
        }
    );
}

/// Every element type of a PostgreSQL array, NULL elements included.
async fn check_lists(db: &Db, log: &mut Log) {
    let mut rng = Rng(11);
    macro_rules! list {
        ($field:ident, [$($edge:expr),* $(,)?], |$r:ident| $made:expr) => {{
            let mut values = vec![vec![], vec![None], vec![$(Some($edge)),*]];
            $(values.push(vec![Some($edge), None]);)*
            for _ in 0..4 {
                let $r = &mut rng;
                values.push(vec![Some($made), None, Some($made)]);
            }
            check!(log, db, Lists, lists, $field, eq, values, |v| v);
        }};
    }
    let time = NaiveTime::from_hms_micro_opt(23, 59, 59, 999_999).unwrap();
    let leap = NaiveTime::from_hms_micro_opt(23, 59, 59, 1_000_000).unwrap();
    list!(bools, [true, false], |r| r.below(2) == 0);
    list!(smalls, [i16::MIN, i16::MAX], |r| i16::try_from(
        r.below(30_000)
    )
    .unwrap());
    list!(ints, [i32::MIN, i32::MAX], |r| i32::try_from(r.int() >> 32)
        .unwrap());
    list!(bigs, [i64::MIN, i64::MAX], |r| r.int());
    list!(reals, [f32::NAN, f32::INFINITY, 0.1], |r| r.below(1 << 20)
        as f32
        / 8.0);
    list!(
        doubles,
        [f64::NAN, f64::INFINITY, 0.1],
        |r| r.below(1 << 50) as f64 / 8.0
    );
    list!(
        decimals,
        [Decimal::MAX, Decimal::MIN, Decimal::new(1, 28)],
        |r| r.decimal()
    );
    list!(
        texts,
        [
            String::new(),
            "NULL".to_owned(),
            "a\"b\\{},".into(),
            "a\0".into()
        ],
        |r| r.text(9)
    );
    list!(blobs, [Vec::new(), vec![0, 255, 92, 34]], |r| r
        .next()
        .to_ne_bytes()
        .to_vec());
    list!(
        dates,
        [
            Date::from_ymd_opt(1, 1, 1).unwrap(),
            Date::from_ymd_opt(9999, 12, 31).unwrap()
        ],
        |r| r.day()
    );
    list!(times, [time, leap], |r| r.time());
    list!(
        naives,
        [r_day().and_time(time), r_day().and_time(leap)],
        |r| r.day().and_time(r.time())
    );
    list!(
        stamps,
        [
            r_day().and_time(time).and_utc(),
            r_day().and_time(leap).and_utc()
        ],
        |r| r.day().and_time(r.time()).and_utc()
    );
    list!(uuids, [Uuid::nil()], |r| Uuid::from_u64_pair(
        r.next(),
        r.next()
    ));
    list!(
        docs,
        [
            json!({"a": ["x\"y", 1.0]}),
            nested(127),
            nested(128),
            json!("a\0")
        ],
        |r| r.json(2)
    );
}

fn r_day() -> Date {
    NaiveDate::from_ymd_opt(2016, 12, 31).unwrap()
}

/// Every column type in one future is more than a debug build fits on a test thread's stack.
fn on_a_large_stack<F: Future<Output = ()>>(test: impl FnOnce() -> F + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(32 << 20)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(test());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn sqlite_values_read_back_equal_or_are_refused() {
    on_a_large_stack(|| async {
        let db = common::sqlite().await;
        run(&db).await;
    });
}

#[test]
fn postgres_values_read_back_equal_or_are_refused() {
    on_a_large_stack(|| async {
        let Some(db) = common::pg("value_round_trip").await else {
            return;
        };
        run(&db).await;
        raw::execute(LISTS).run().on(&db).await.unwrap();
        let mut log = Log::default();
        check_lists(&db, &mut log).await;
        log.finish();
    });
}

async fn run(db: &Db) {
    Migrator::new(db, Migrations::new().add(1, "base", F(base)))
        .up()
        .await
        .unwrap();
    if db.dialect() == loco_orm::Dialect::Postgres {
        // The older of the two JSON types, which has no `=` of its own.
        raw::execute("ALTER TABLE wides ALTER a_json TYPE json USING a_json::json")
            .run()
            .on(db)
            .await
            .unwrap();
    }
    let mut log = Log::default();
    check_wide(db, &mut log).await;
    log.finish();
}

#[model(table_name = "strict")]
pub struct Strict {
    pub id: Id<Self>,
    pub ratio: f64,
    pub price: Decimal,
    pub at: Time,
    pub doc: Json<Score>,
    pub mood: Mood,
}

/// The same table through optional fields.
#[model(table_name = "strict")]
pub struct Loose {
    pub id: Id<Self>,
    pub mood: Option<Mood>,
}

fn strict(s: &mut loco_orm::migrate::Schema) {
    s.create_table("strict", |t| {
        t.id();
        t.double("ratio").not_null();
        t.decimal_unbounded("price").not_null();
        t.time("at").not_null();
        t.jsonb("doc").not_null();
        t.text("mood").not_null();
    });
}

/// NOT NULL columns, and rows some other program wrote.
async fn required(db: &Db) {
    Migrator::new(db, Migrations::new().add(1, "strict", F(strict)))
        .up()
        .await
        .unwrap();
    let sqlite = db.dialect() == loco_orm::Dialect::Sqlite;
    let row = || {
        Strict::new()
            .set(Strict::ratio, 0.5)
            .set(Strict::price, Decimal::new(275, 2))
            .set(Strict::at, NaiveTime::MIN)
            .set(
                Strict::doc,
                Json(Score {
                    points: 1.0,
                    note: None,
                }),
            )
            .set(Strict::mood, Mood::Calm)
    };
    let good = row().create().on(db).await.unwrap();
    let leap = NaiveTime::from_hms_micro_opt(23, 59, 59, 1_000_000).unwrap();
    let nan = Json(Score {
        points: f64::NAN,
        note: None,
    });
    let refused = [
        ("ratio", sqlite, row().set(Strict::ratio, f64::NAN)),
        ("price", sqlite, row().set(Strict::price, Decimal::MAX)),
        ("at", !sqlite, row().set(Strict::at, leap)),
        ("doc", true, row().set(Strict::doc, nan)),
    ];
    for (column, refuses, new) in refused {
        match new.create().on(db).await {
            Err(e) => assert!(refuses && names_column(&e, column), "{column}: {e:?}"),
            Ok(row) => {
                assert!(!refuses, "{column} was stored");
                assert!(same(
                    &Strict::find(row.id).on(db).await.unwrap().price,
                    &row.price
                ));
                row.delete().on(db).await.unwrap();
            }
        }
        let rows = Strict::query().all().on(db).await.unwrap();
        assert_eq!(rows.len(), 1, "{column} left a row");
    }

    // A label the enum does not have: an error for a required field, NULL for an optional one.
    raw::execute("UPDATE strict SET mood = 'furious'")
        .run()
        .on(db)
        .await
        .unwrap();
    let error = Strict::find(good.id).on(db).await.unwrap_err();
    assert!(error.to_string().contains("mood"), "{error}");
    assert_eq!(
        Loose::query().first().on(db).await.unwrap().unwrap().mood,
        None
    );
}

#[tokio::test]
async fn sqlite_required_columns_refuse_what_they_cannot_read_back() {
    let db = common::sqlite().await;
    required(&db).await;
    // A decimal written before such values were refused still loads.
    raw::execute("UPDATE strict SET mood = 'calm', price = 1234567.1234567891")
        .run()
        .on(&db)
        .await
        .unwrap();
    let old = Strict::query().first().on(&db).await.unwrap().unwrap();
    assert_eq!(old.price.round_dp(6), "1234567.123457".parse().unwrap());
}

#[tokio::test]
async fn postgres_required_columns_refuse_what_they_cannot_read_back() {
    let Some(db) = common::pg("value_round_trip_strict").await else {
        return;
    };
    required(&db).await;
}

#[model(table_name = "stock")]
pub struct Stock {
    pub id: Id<Self>,
    pub code: i64,
    pub on_hand: i32,
    pub shelf: Option<i16>,
}

fn stock(s: &mut loco_orm::migrate::Schema) {
    s.create_table("stock", |t| {
        t.id();
        t.bigint("code").not_null().unique();
        t.integer("on_hand").not_null();
        t.small_integer("shelf").null();
    });
}

fn out_of_range(what: &str, result: Result<(), Error>, column: &str, db: &Db) {
    // PostgreSQL does not say which column an expression was for.
    let named = |c: &Option<String>| {
        c.as_deref() == Some(column) || (c.is_none() && db.dialect() == loco_orm::Dialect::Postgres)
    };
    assert!(
        matches!(&result, Err(Error::ValueOutOfRange { column, .. }) if named(column)),
        "{what}: {result:?}"
    );
}

/// An expression whose result does not fit the integer column is refused by every write, on both
/// databases: SQLite alone would store it, and the row would not load again.
async fn narrow(db: &Db) {
    Migrator::new(db, Migrations::new().add(1, "stock", F(stock)))
        .up()
        .await
        .unwrap();
    let item = Stock::new()
        .set(Stock::code, 1)
        .set(Stock::on_hand, i32::MAX)
        .set(Stock::shelf, Some(i16::MIN))
        .create()
        .on(db)
        .await
        .unwrap();
    let all = || Stock::filter(Stock::code.eq(1)).change();
    let up = all().set(Stock::on_hand, Stock::on_hand + 1);
    let up = up.update_all().on(db).await.map(drop);
    out_of_range("update_all", up, "on_hand", db);
    let down = all().set(Stock::shelf, Stock::shelf - 1);
    let down = down.update_all().on(db).await.map(drop);
    out_of_range("update_all, i16", down, "shelf", db);
    let one = item.change().set(Stock::on_hand, Stock::on_hand + 1);
    let one = one.update().on(db).await.map(drop);
    out_of_range("update", one, "on_hand", db);
    let bang = item.increment_now(Stock::on_hand, 1 << 20).on(db).await;
    out_of_range("increment_now", bang.map(drop), "on_hand", db);
    let bang = item.decrement_now(Stock::shelf, 1).on(db).await;
    out_of_range("decrement_now, i16", bang.map(drop), "shelf", db);
    let counters = Stock::counters([item.id]).add(Stock::shelf, -1).update();
    out_of_range("counters", counters.on(db).await.map(drop), "shelf", db);
    let upsert = Stock::upsert(Stock::new().set(Stock::code, 1).set(Stock::on_hand, 1))
        .on_conflict(Stock::code)
        .set(Stock::on_hand, Stock::on_hand + excluded(Stock::on_hand))
        .run()
        .on(db)
        .await
        .map(drop);
    out_of_range("upsert", upsert, "on_hand", db);
    assert_eq!(Stock::query().all().on(db).await.unwrap(), [item]);
    // One that fits is stored, and NULL stays NULL.
    all()
        .set(Stock::on_hand, Stock::on_hand - 1)
        .set(Stock::shelf, None)
        .update_all()
        .on(db)
        .await
        .unwrap();
    all()
        .set(Stock::shelf, Stock::shelf + 1)
        .update_all()
        .on(db)
        .await
        .unwrap();
    let now = Stock::query().first().on(db).await.unwrap().unwrap();
    assert_eq!((now.on_hand, now.shelf), (i32::MAX - 1, None));
}

/// A bulk insert of several statements refuses a bad value in the last one before it sends the
/// first, so a transaction that goes on after the error holds none of the rows.
async fn bulk_in_a_transaction(db: &Db) {
    Migrator::new(db, Migrations::new().add(1, "strict", F(strict)))
        .up()
        .await
        .unwrap();
    let mut rows: Vec<_> = (0..30_000)
        .map(|_| {
            Strict::new()
                .set(Strict::ratio, 1.0)
                .set(Strict::price, Decimal::ONE)
                .set(Strict::at, NaiveTime::MIN)
                .set(
                    Strict::doc,
                    Json(Score {
                        points: 1.0,
                        note: None,
                    }),
                )
                .set(Strict::mood, Mood::Calm)
        })
        .collect();
    rows.push(
        Strict::new()
            .set(Strict::ratio, 1.0)
            .set(Strict::price, Decimal::ONE)
            .set(Strict::at, NaiveTime::MIN)
            .set(
                Strict::doc,
                Json(Score {
                    points: f64::NAN,
                    note: None,
                }),
            )
            .set(Strict::mood, Mood::Calm),
    );
    let tx = db.begin().await.unwrap();
    let error = Strict::insert_all(rows).run().on(&tx).await.unwrap_err();
    assert!(
        matches!(&error, Error::UnstorableValue { column: Some(c), .. } if c == "doc"),
        "{error:?}"
    );
    assert_eq!(Strict::query().count().on(&tx).await.unwrap(), 0);
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn sqlite_expressions_past_the_column_are_refused() {
    narrow(&common::sqlite().await).await;
}

#[tokio::test]
async fn postgres_expressions_past_the_column_are_refused() {
    if let Some(db) = common::pg("value_round_trip_narrow").await {
        narrow(&db).await;
    }
}

#[tokio::test]
async fn sqlite_bulk_insert_checks_every_row_first() {
    bulk_in_a_transaction(&common::sqlite().await).await;
}

#[tokio::test]
async fn postgres_bulk_insert_checks_every_row_first() {
    if let Some(db) = common::pg("value_round_trip_bulk").await {
        bulk_in_a_transaction(&db).await;
    }
}

#[model(table_name = "nul_pairs")]
pub struct NulPair {
    pub id: Id<Self>,
    pub title: String,
    pub body: String,
    pub doc: Json<serde_json::Value>,
}

/// With the NUL character in several columns, the first the server refuses is named.
#[tokio::test]
async fn postgres_names_a_column_when_several_hold_nul() {
    let Some(db) = common::pg("suite_l_nul_pairs").await else {
        return;
    };
    raw::execute(
        "CREATE TABLE nul_pairs (id bigserial PRIMARY KEY, title text NOT NULL, \
         body text NOT NULL, doc jsonb NOT NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let (nul, plain) = ("a\0b", "ab");
    for (title, body, doc, wanted) in [
        (nul, nul, plain, "title"),
        (plain, nul, nul, "body"),
        (plain, plain, nul, "doc"),
        (nul, nul, nul, "title"),
    ] {
        let error = NulPair::new()
            .set(NulPair::title, title)
            .set(NulPair::body, body)
            .set(NulPair::doc, Json(json!({ "text": doc })))
            .insert()
            .on(&db)
            .await
            .unwrap_err();
        assert!(
            matches!(&error, Error::UnstorableValue { column: Some(c), .. } if c == wanted),
            "{wanted}: {error:?}"
        );
    }
}
