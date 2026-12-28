//! `Db::check_schema` accepts the types of a column that the model writes and reads, and no other.
use std::collections::BTreeSet;
use std::str::FromStr;

use super::*;
use loco_orm::migrate::DriftKind;
use loco_orm::pg::{
    BitString, Box2D, Cidr, Circle, Citext, Hstore, Inet, Infinitable, IntervalArray, IntervalText,
    LSeg, Line, Ltree, MacAddr, Money, Oid, Path, PgInterval, PgMultirange, PgNumeric, PgRange,
    Point, Polygon, Tsvector, Xml,
};
use loco_orm::{raw, ConnectOptions, NaiveDateTime, Time, Uuid};

/// The values a model tries, written as text: a pair works when one of them is written and read back.
fn parsed<T: FromStr>(texts: &[&str]) -> Vec<T> {
    let read = |text: &&str| text.parse().ok();
    let read: Vec<T> = texts.iter().filter_map(read).collect();
    assert_eq!(read.len(), texts.len(), "{texts:?}");
    read
}

const TEXTS: [&str; 24] = [
    "abcdefgh",
    "low",
    "7",
    "true",
    "2024-01-02",
    "2024-01-02 03:04:05",
    "10:00:00",
    "5a2b8b0e-3a3c-4a57-9d3c-2d6d1c1b7a11",
    "{}",
    "[1,5)",
    "[2024-01-01,2024-02-01)",
    "{[1,3)}",
    "P1D",
    "0101",
    "$1.00",
    "10.0.0.0/8",
    "08:00:2b:01:02:03",
    "(1,2)",
    "{1,2,3}",
    "<(1,2),3>",
    "((0,0),(1,1))",
    "'a' 'b'",
    "\"a\"=>\"1\"",
    "<a/>",
];

/// The column types tried.
const COLUMNS: [&str; 75] = [
    "boolean",
    "smallint",
    "integer",
    "bigint",
    "real",
    "double precision",
    "numeric",
    "numeric(10,2)",
    "money",
    "oid",
    "text",
    "character varying",
    "character varying(40)",
    "character(8)",
    "name",
    "\"char\"",
    "citext",
    "bytea",
    "date",
    "time",
    "time with time zone",
    "timestamp",
    "timestamp with time zone",
    "timestamp(3)",
    "uuid",
    "json",
    "jsonb",
    "jsonpath",
    "xml",
    "interval",
    "interval(0)",
    "inet",
    "cidr",
    "macaddr",
    "macaddr8",
    "point",
    "line",
    "lseg",
    "box",
    "path",
    "polygon",
    "circle",
    "bit(4)",
    "bit varying(5)",
    "tsvector",
    "tsquery",
    "pg_lsn",
    "int4range",
    "int8range",
    "numrange",
    "daterange",
    "tsrange",
    "tstzrange",
    "int4multirange",
    "int8multirange",
    "datemultirange",
    "hstore",
    "ltree",
    "fit_mood",
    "fit_tone",
    "fit_pair",
    "fit_count",
    "fit_name",
    "fit_net",
    "fit_loud",
    "text[]",
    "character varying(9)[]",
    "smallint[]",
    "integer[]",
    "bigint[]",
    "jsonb[]",
    "\"Odd Kind\"",
    "fit_mood[]",
    "interval[]",
    "inet[]",
];

#[db_enum(native = "fit_mood")]
pub enum Mood {
    Low,
    High,
}

#[db_enum(native = "Odd Kind")]
pub enum Odd {
    Low,
}

/// What became of the pairs of one model type.
#[derive(Default)]
struct Report {
    /// Accepted by the check, and refused or changed by the database.
    broken: BTreeSet<String>,
    /// Refused by the check, and working.
    working: BTreeSet<String>,
    checked: usize,
}

impl Report {
    fn finish(self, pairs: usize) {
        assert_eq!(self.checked, pairs);
        let (broken, working) = (self.broken, self.working);
        assert!(
            broken.is_empty() && working.is_empty(),
            "accepted and broken {broken:#?}\nrefused and working {working:#?}"
        );
    }
}

macro_rules! fits {
    ($($model:ident $table:literal $t:ty = $values:expr;)+) => {
        $(
            #[model(table_name = $table)]
            pub struct $model {
                pub id: Id<$model>,
                pub v: $t,
            }
        )+
        async fn every_model(db: &Db, column: &str, report: &mut Report) {
            $(
                {
                    let key = if db.dialect() == Dialect::Postgres {
                        "bigserial PRIMARY KEY"
                    } else {
                        "INTEGER PRIMARY KEY"
                    };
                    let table = $table;
                    run(db, &format!("CREATE TABLE {table} (id {key}, v {column} NOT NULL)")).await;
                    let drifts = db.check_schema::<$model>().await.unwrap();
                    let refused = drifts.iter().any(|d| d.kind == DriftKind::TypeMismatch);
                    let values: Vec<$t> = $values;
                    let mut works = false;
                    let mut why = String::new();
                    for value in values {
                        let made = $model::new().set($model::v, value.clone()).create();
                        let read = match made.on(db).await {
                            Ok(made) => $model::find(made.id).on(db).await,
                            Err(error) => Err(error),
                        };
                        match read {
                            Ok(read) if read.v == value => {
                                works = true;
                                break;
                            }
                            Ok(read) => why = format!("{value:?} reads as {:?}", read.v),
                            Err(error) => why = error.to_string(),
                        }
                    }
                    run(db, &format!("DROP TABLE {table}")).await;
                    report.checked += 1;
                    let logical = $model::COLUMNS[1].logical;
                    if works && refused {
                        report.working.insert(format!("{logical:?} in {column}"));
                    } else if !works && !refused {
                        report.broken.insert(format!("{logical:?} in {column}: {why}"));
                    }
                }
            )+
        }
    };
}

fits! {
    FitText "fit_text" String = TEXTS.map(str::to_owned).to_vec();
    FitBool "fit_bool" bool = vec![true];
    FitI16 "fit_i16" i16 = vec![7];
    FitI32 "fit_i32" i32 = vec![7];
    FitI64 "fit_i64" i64 = vec![7];
    FitF32 "fit_f32" f32 = vec![1.5];
    FitF64 "fit_f64" f64 = vec![1.5];
    FitDecimal "fit_decimal" Decimal = parsed(&["7.50"]);
    FitBytes "fit_bytes" Vec<u8> = vec![b"abcd".to_vec()];
    FitDate "fit_date" Date = parsed(&["2024-01-02"]);
    FitTime "fit_time" Time = parsed(&["10:00:00"]);
    FitNaive "fit_naive" NaiveDateTime = parsed(&["2024-01-02T03:04:05"]);
    FitMoment "fit_moment" Timestamp = parsed(&["2024-01-02T03:04:05Z"]);
    FitUuid "fit_uuid" Uuid = parsed(&["5a2b8b0e-3a3c-4a57-9d3c-2d6d1c1b7a11"]);
    FitJson "fit_json" serde_json::Value = vec![serde_json::json!({"a": 1})];
}

mod pg_only {
    use super::*;
    fits! {
        FitMood "fit_moods" Mood = vec![Mood::Low];
        FitMoney "fit_money" Money = vec![Money("1.50".parse().unwrap())];
        FitOid "fit_oid" Oid = vec![Oid(7)];
        FitNumeric "fit_numeric" PgNumeric = vec![PgNumeric::from("7.50".parse::<Decimal>().unwrap())];
        FitInterval "fit_interval" PgInterval = vec![PgInterval::days(1)];
        FitIntervalText "fit_interval_text" IntervalText = vec![IntervalText::new("P1D")];
        FitIntervals "fit_intervals" IntervalArray = vec![IntervalArray::of([PgInterval::days(1)])];
        FitInet "fit_inet" Inet = parsed(&["10.0.0.0/8"]);
        FitCidr "fit_cidr" Cidr = parsed(&["10.0.0.0/8"]);
        FitMac "fit_mac" MacAddr = parsed(&["08:00:2b:01:02:03"]);
        FitPoint "fit_point" Point = parsed(&["(1,2)"]);
        FitLine "fit_line" Line = parsed(&["{1,2,3}"]);
        FitLSeg "fit_lseg" LSeg = parsed(&["[(0,0),(1,1)]"]);
        FitBox "fit_box" Box2D = parsed(&["(1,1),(0,0)"]);
        FitPath "fit_path" Path = parsed(&["((0,0),(1,1))"]);
        FitPolygon "fit_polygon" Polygon = parsed(&["((0,0),(1,1))"]);
        FitCircle "fit_circle" Circle = parsed(&["<(1,2),3>"]);
        FitBits "fit_bits" BitString = parsed(&["0101"]);
        FitCitext "fit_citext" Citext = vec![Citext::new("abcdefgh")];
        FitVector "fit_vector" Tsvector = vec![Tsvector::new("'a' 'b'")];
        FitXml "fit_xml" Xml = vec![Xml::new("<abcde/>")];
        FitHstore "fit_hstore" Hstore = vec![Hstore::new().with("a", "1")];
        FitEnd "fit_end" Infinitable<Date> = vec![Infinitable::Infinity];
        FitLast "fit_last" Infinitable<NaiveDateTime> = parsed(&["2024-01-02T03:04:05"]);
        FitForever "fit_forever" Infinitable<Timestamp> = parsed(&["2024-01-02T03:04:05Z"]);
        FitOdd "fit_odd" Odd = vec![Odd::Low];
        FitDocs "fit_docs" Vec<serde_json::Value> = vec![vec![serde_json::json!({"a": 1})]];
        FitLtree "fit_ltree" Ltree = vec![Ltree::parse("a.b").unwrap()];
        FitInts "fit_ints" PgRange<i32> = parsed(&["[1,5)"]);
        FitLongs "fit_longs" PgRange<i64> = parsed(&["[1,5)"]);
        FitDates "fit_dates" PgRange<Date> = parsed(&["[2024-01-01,2024-02-01)"]);
        FitManyInts "fit_many_ints" PgMultirange<i32> = vec![PgMultirange::new(parsed(&["[1,5)"]))];
        FitStrings "fit_strings" Vec<String> = vec![vec!["low".to_owned()], vec!["P1D".to_owned()], vec!["7".to_owned()]];
        FitNumbers "fit_numbers" Vec<i32> = vec![vec![7]];
        FitLongList "fit_long_list" Vec<i64> = vec![vec![7]];
        FitMoods "fit_mood_list" Vec<Mood> = vec![vec![Mood::Low]];
        FitInets "fit_inets" Vec<Inet> = vec![parsed(&["10.0.0.0/8"])];
    }
    pub async fn check(db: &Db, column: &str, report: &mut Report) {
        every_model(db, column, report).await;
    }
}

#[tokio::test]
async fn the_check_accepts_what_postgresql_writes_and_reads() {
    // Two runs may share the database.
    let schema = format!("own_fits_{}", std::process::id());
    let Some(db) = common::pg(&schema).await else {
        return;
    };
    for sql in [
        "CREATE TYPE fit_mood AS ENUM ('low', 'high')",
        "CREATE TYPE fit_tone AS ENUM ('low')",
        "CREATE TYPE \"Odd Kind\" AS ENUM ('low')",
        "CREATE TYPE fit_pair AS (a integer, b text)",
        "CREATE DOMAIN fit_count AS integer CHECK (VALUE > 0)",
        "CREATE DOMAIN fit_name AS varchar(40)",
        "CREATE DOMAIN fit_net AS inet",
        "CREATE DOMAIN fit_loud AS fit_mood",
    ] {
        run(&db, sql).await;
    }
    let mut path = schema.clone();
    for name in ["citext", "hstore", "ltree"] {
        let sql = format!("CREATE EXTENSION IF NOT EXISTS {name} SCHEMA public");
        // Refused when another test makes it at the same time; then it is there.
        raw::execute(&sql).run().on(&db).await.ok();
        let schema = "SELECT extnamespace::regnamespace::text FROM pg_extension WHERE extname = $1";
        let schema = raw::query::<(String,)>(schema).bind(name);
        let (schema,) = schema.one().on(&db).await.unwrap();
        path = format!("{path},{schema}");
    }
    let url = common::pg_server_url().unwrap();
    let mut report = Report::default();
    for column in COLUMNS {
        // A connection for each column type: the tables of all of them have the same names, and what is prepared for
        // one does not fit the next.
        let options = format!("{url}?options=-c%20search_path%3D{path}");
        let db = Db::connect_with(ConnectOptions::new(options))
            .await
            .unwrap();
        every_model(&db, column, &mut report).await;
        pg_only::check(&db, column, &mut report).await;
        db.close().await;
    }
    run(&db, &format!("DROP SCHEMA {schema} CASCADE")).await;
    report.finish(COLUMNS.len() * 52);
}

#[tokio::test]
async fn the_check_accepts_what_sqlite_writes_and_reads() {
    if !common::has_sqlite().await {
        return;
    }
    let columns = [
        "boolean",
        "integer",
        "bigint",
        "smallint",
        "real",
        "float",
        "double",
        "decimal(10,2)",
        "numeric",
        "text",
        "varchar(40)",
        "varchar",
        "char(4)",
        "clob",
        "blob",
        "date",
        "time",
        "datetime",
        "datetime(6)",
        "timestamp",
        "timestamptz",
        "uuid",
        "json",
        "jsonb",
        "",
    ];
    let mut report = Report::default();
    for column in columns {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        every_model(&db, column, &mut report).await;
    }
    // SQLite holds any value in any column: the check is about what the column is declared for.
    report.working.clear();
    report.finish(columns.len() * 15);
}
