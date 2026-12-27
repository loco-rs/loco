//! A new record holds the value of a column's literal default, whatever the column's type (Rails `base_test.rb`
//! `test_default_in_local_time` and its neighbours, `defaults_test.rb`). Each value is compared with the one the
//! database gives a stored row. A function default (`now()`) stays unset. SQLite always, PostgreSQL when `ORM_PG_URL`
//! is set. The pool's own time zone is `suite_j/xf_default_timezone.rs`.

use loco_orm::pg::{
    BitString, Box2D, Cidr, Circle, Citext, Composite, CompositeType, CustomRange, CustomRangeType,
    Hstore, HstoreArray, Inet, Infinitable, IntervalArray, IntervalText, LSeg, Line, Ltree,
    MacAddr, Money, Oid, Path, PgInterval, PgMultirange, PgNumeric, PgRange, Point, Polygon,
    TsQuery, Tsvector, Xml,
};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::Numeric;
use loco_orm::{Dialect, NewRow as _};

use crate::common;

async fn run(db: &Db, sql: &[&str]) {
    for sql in sql {
        raw::execute(sql).run().on(db).await.unwrap();
    }
}

/// The draft's value of each field is the stored row's, and there is one; nothing counts as changed.
macro_rules! same_as_stored {
    ($model:ident, $db:expr, $($field:ident),+ $(,)?) => {{
        let draft = $model::new().unsaved($db).await.unwrap();
        let row = $model::first().on($db).await.unwrap().unwrap();
        $(
            assert!(row.$field.is_some(), "{} has a default", stringify!($field));
            assert_eq!(draft.get($model::$field), row.$field, "{}", stringify!($field));
        )+
        let changed = draft.changed();
        assert!(changed.is_empty(), "{changed:?}");
        draft
    }};
}

#[db_enum(native = "dv_mood")]
pub enum Mood {
    #[stored("sad")]
    Sad,
    #[stored("very happy")]
    Happy,
}

#[model(table_name = "dv_plain")]
pub struct Plain {
    pub id: Id<Plain>,
    pub flag: Option<bool>,
    pub off: Option<bool>,
    pub small: Option<i16>,
    pub tally: Option<i32>,
    pub big: Option<i64>,
    pub ratio: Option<f64>,
    pub price: Option<Decimal>,
    pub wide: Option<Numeric>,
    pub name: Option<String>,
    pub fixed_date: Option<Date>,
    pub fixed_time: Option<NaiveDateTime>,
    pub fixed_instant: Option<Timestamp>,
    pub other_zone: Option<Timestamp>,
    pub fraction: Option<Timestamp>,
    pub clock: Option<Time>,
    pub token: Option<Uuid>,
    pub settings: Option<serde_json::Value>,
    pub data: Option<Vec<u8>>,
    pub mood: Option<Mood>,
    pub now: Option<Timestamp>,
    pub blank: Option<Date>,
}

const PLAIN_SQLITE: &str = "CREATE TABLE dv_plain (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    flag boolean DEFAULT 1, off boolean DEFAULT 'f', small smallint DEFAULT 3, tally integer DEFAULT -4,
    big bigint DEFAULT 5000000000, ratio double DEFAULT 1.5, price decimal(10,2) DEFAULT 2.78,
    wide TEXT DEFAULT '1234567890123456789.5',
    name varchar DEFAULT 'it''s', fixed_date date DEFAULT '2004-01-01',
    fixed_time datetime DEFAULT '2004-01-01 00:00:00',
    fixed_instant datetime DEFAULT '2004-01-01 00:00:00',
    other_zone datetime DEFAULT '2004-01-01T05:00:00+05:00',
    fraction datetime DEFAULT '2004-01-01 10:11:12.123456',
    clock time DEFAULT '10:20:30', token uuid DEFAULT 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11',
    settings json DEFAULT '{\"a\": [1, null]}', data blob DEFAULT x'00ff80',
    mood varchar DEFAULT 'very happy', now datetime DEFAULT CURRENT_TIMESTAMP, blank date DEFAULT NULL)";

const PLAIN_PG: &str = "CREATE TABLE dv_plain (
    id bigserial PRIMARY KEY,
    flag boolean DEFAULT true, off boolean DEFAULT false, small smallint DEFAULT 3, tally integer DEFAULT -4,
    big bigint DEFAULT 5000000000, ratio double precision DEFAULT 1.5, price decimal(10,2) DEFAULT 2.78,
    wide numeric DEFAULT 123456789012345678901234567890123.5,
    name varchar DEFAULT 'it''s', fixed_date date DEFAULT '2004-01-01',
    fixed_time timestamp DEFAULT '2004-01-01 00:00:00',
    fixed_instant timestamptz DEFAULT '2004-01-01 00:00:00+00',
    other_zone timestamptz DEFAULT '2004-01-01T05:00:00+05:00',
    fraction timestamptz DEFAULT '2004-01-01 10:11:12.123456+00',
    clock time DEFAULT '10:20:30', token uuid DEFAULT 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11',
    settings jsonb DEFAULT '{\"a\": [1, null]}', data bytea DEFAULT '\\x00ff80',
    mood dv_mood DEFAULT 'very happy', now timestamptz DEFAULT now(), blank date DEFAULT NULL)";

#[tokio::test]
async fn a_new_record_holds_the_literal_default_of_every_plain_type() {
    let mut dbs = vec![common::sqlite().await];
    dbs.extend(common::pg("dv_plain").await);
    for db in &dbs {
        if db.dialect() == Dialect::Sqlite {
            run(db, &[PLAIN_SQLITE]).await;
        } else {
            let mood = "CREATE TYPE dv_mood AS ENUM ('sad', 'very happy')";
            run(db, &[mood, PLAIN_PG]).await;
        }
        run(db, &["INSERT INTO dv_plain DEFAULT VALUES"]).await;
        let draft = same_as_stored!(
            Plain,
            db,
            flag,
            off,
            small,
            tally,
            big,
            ratio,
            price,
            wide,
            name,
            fixed_date,
            fixed_time,
            fixed_instant,
            other_zone,
            fraction,
            clock,
            token,
            settings,
            data,
            mood,
        );
        assert_eq!(draft.get(Plain::fixed_date), Date::from_ymd_opt(2004, 1, 1));
        assert_eq!(
            draft.get(Plain::fixed_instant),
            Some("2004-01-01T00:00:00Z".parse().unwrap())
        );
        assert_eq!(draft.get(Plain::data), Some(vec![0x00, 0xff, 0x80]));
        assert_eq!(draft.get(Plain::now), None);
        assert_eq!(draft.get(Plain::blank), None);

        // The same from a schema cache read back from its dump.
        let dump = db.dump_schema_cache().await.unwrap();
        db.clear_schema_cache();
        db.load_schema_cache(&dump).await.unwrap();
        let draft = Plain::new().unsaved(db).await.unwrap();
        assert_eq!(draft.get(Plain::data), Some(vec![0x00, 0xff, 0x80]));
        assert_eq!(draft.get(Plain::fixed_date), Date::from_ymd_opt(2004, 1, 1));
    }
}

/// SQLite reads `DEFAULT \"text\"` as a string (Rails takes it as one too).
#[model(table_name = "dv_quoted")]
pub struct Quoted {
    pub id: Id<Quoted>,
    pub name: Option<String>,
    pub day: Option<Date>,
}

#[tokio::test]
async fn sqlite_reads_a_double_quoted_default() {
    let db = common::sqlite().await;
    run(
        &db,
        &[
            "CREATE TABLE dv_quoted (id INTEGER PRIMARY KEY, name varchar DEFAULT \"a \"\"b\"\"\", day date DEFAULT \"2004-01-01\")",
            "INSERT INTO dv_quoted DEFAULT VALUES",
        ],
    )
    .await;
    same_as_stored!(Quoted, &db, name, day);
}

#[model(table_name = "dv_lists")]
pub struct Lists {
    pub id: Id<Lists>,
    pub flags: Option<Vec<bool>>,
    pub ints: Option<Vec<i32>>,
    pub blank: Option<Vec<i64>>,
    pub gaps: Option<Vec<Option<i32>>>,
    pub grid: Option<Vec<Vec<i32>>>,
    pub words: Option<Vec<String>>,
    pub days: Option<Vec<Date>>,
    pub naive: Option<Vec<NaiveDateTime>>,
    pub instants: Option<Vec<Timestamp>>,
    pub clocks: Option<Vec<Time>>,
    pub prices: Option<Vec<Decimal>>,
    pub tokens: Option<Vec<Uuid>>,
    pub blobs: Option<Vec<Vec<u8>>>,
    pub docs: Option<Vec<serde_json::Value>>,
    pub moods: Option<Vec<Mood>>,
    pub points: Option<Vec<Point>>,
    pub boxes: Option<Vec<Box2D>>,
    pub spans: Option<IntervalArray>,
    pub periods: Option<Vec<PgRange<i32>>>,
    pub built: Option<Vec<i32>>,
}

#[tokio::test]
async fn a_new_record_holds_an_array_default() {
    let Some(db) = common::pg("dv_lists").await else {
        return;
    };
    run(
        &db,
        &[
            "CREATE TYPE dv_mood AS ENUM ('sad', 'very happy')",
            r#"CREATE TABLE dv_lists (
                id bigserial PRIMARY KEY,
                flags boolean[] DEFAULT '{t,f}', ints integer[] DEFAULT '{4,4,2}', blank bigint[] DEFAULT '{}',
                gaps integer[] DEFAULT '{1,NULL,3}', grid integer[] DEFAULT '{{1,2},{3,4}}',
                words varchar[] DEFAULT '{foo,"a, \"b\" \\ {c}","",NULLS}', days date[] DEFAULT '{2004-01-01}',
                naive timestamp[] DEFAULT '{2004-01-01 00:00:00}',
                instants timestamptz[] DEFAULT '{2004-01-01 00:00:00+02}', clocks time[] DEFAULT '{10:20:30}',
                prices numeric[] DEFAULT '{1.50,2}', tokens uuid[] DEFAULT '{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}',
                blobs bytea[] DEFAULT '{"\\xdead"}', docs jsonb[] DEFAULT '{"{\"a\": 1}"}',
                moods dv_mood[] DEFAULT '{sad,very happy}', points point[] DEFAULT '{"(1,2)","(3,4)"}',
                boxes box[] DEFAULT '{(3,4),(1,2);(7,8),(5,6)}', spans interval[] DEFAULT '{1 day,NULL}',
                periods int4range[] DEFAULT '{"[1,3)"}', built integer[] DEFAULT ARRAY[1, 2])"#,
            "INSERT INTO dv_lists DEFAULT VALUES",
        ],
    )
    .await;
    let draft = same_as_stored!(
        Lists, &db, flags, ints, blank, gaps, grid, words, days, naive, instants, clocks, prices,
        tokens, blobs, docs, moods, points, boxes, spans, periods,
    );
    // An expression, as in Rails.
    assert_eq!(draft.get(Lists::built), None);
}

pub struct Address;
impl CompositeType for Address {
    const NAME: &'static str = "dv_address";
    type Value = (Option<String>, String);
    fn dump(v: &Self::Value) -> String {
        loco_orm::pg::composite_text(&[v.0.clone(), Some(v.1.clone())])
    }
    fn load(f: &[Option<String>]) -> std::result::Result<Self::Value, String> {
        match f {
            [city, Some(street)] => Ok((city.clone(), street.clone())),
            _ => Err("not an address".into()),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Floats;
impl CustomRangeType for Floats {
    const NAME: &'static str = "dv_floats";
    const MULTI_NAME: &'static str = "dv_floats_multi";
    type Subtype = f64;
}

#[model(table_name = "dv_values")]
pub struct Values {
    pub id: Id<Values>,
    pub at: Option<Point>,
    pub line: Option<Line>,
    pub seg: Option<LSeg>,
    pub area: Option<Box2D>,
    pub path: Option<Path>,
    pub shape: Option<Polygon>,
    pub ring: Option<Circle>,
    pub cash: Option<Money>,
    pub object: Option<Oid>,
    pub odd: Option<PgNumeric>,
    pub span: Option<PgInterval>,
    pub term: Option<IntervalText>,
    pub host: Option<Inet>,
    pub net: Option<Cidr>,
    pub mac: Option<MacAddr>,
    pub bits: Option<BitString>,
    pub varbits: Option<BitString>,
    pub doc: Option<Xml>,
    pub vector: Option<Tsvector>,
    pub search: Option<TsQuery>,
    pub tags: Option<Hstore>,
    pub more_tags: Option<HstoreArray>,
    pub nick: Option<Citext>,
    pub tree: Option<Ltree>,
    pub address: Option<Composite<Address>>,
}

#[model(table_name = "dv_spans")]
pub struct Spans {
    pub id: Id<Spans>,
    pub ints: Option<PgRange<i32>>,
    pub after: Option<PgRange<Decimal>>,
    pub blank: Option<PgRange<i64>>,
    pub days: Option<PgRange<Date>>,
    pub naive: Option<PgRange<NaiveDateTime>>,
    pub instants: Option<PgRange<Timestamp>>,
    pub open: Option<PgRange<Infinitable<Timestamp>>>,
    pub many: Option<PgMultirange<i32>>,
    pub many_instants: Option<PgMultirange<Timestamp>>,
    pub floats: Option<PgRange<CustomRange<Floats>>>,
    pub day: Option<Infinitable<Date>>,
    pub no_day: Option<Infinitable<Date>>,
    pub moment: Option<Infinitable<Timestamp>>,
    pub never: Option<Infinitable<Timestamp>>,
    pub ides: Option<Date>,
    pub ides_at: Option<Timestamp>,
    pub far: Option<Date>,
    pub far_at: Option<Timestamp>,
    pub ides_span: Option<PgRange<Date>>,
}

#[tokio::test]
async fn a_new_record_holds_the_default_of_a_postgresql_type() {
    let Some((db, _)) = common::pg_database("default_values").await else {
        return;
    };
    run(
        &db,
        &[
            "CREATE EXTENSION hstore",
            "CREATE EXTENSION citext",
            "CREATE EXTENSION ltree",
            "CREATE TYPE dv_address AS (city text, street text)",
            "CREATE TYPE dv_floats AS RANGE (subtype = float8, multirange_type_name = dv_floats_multi)",
            r#"CREATE TABLE dv_values (
                id bigserial PRIMARY KEY,
                at point DEFAULT '(1.5,2)', line line DEFAULT '{1,2,3}', seg lseg DEFAULT '[(1,2),(3,4)]',
                area box DEFAULT '(3,4),(1,2)', path path DEFAULT '((1,2),(3,4))',
                shape polygon DEFAULT '((1,2),(3,4),(5,6))', ring circle DEFAULT '<(1,2),3>',
                cash money DEFAULT '1234.50', object oid DEFAULT 4294967295, odd numeric DEFAULT 'NaN',
                span interval DEFAULT '1 year 2 days 03:00:00.5', term interval DEFAULT '33 years',
                host inet DEFAULT '192.168.1.1/24', net cidr DEFAULT '10.0.0.0/8',
                mac macaddr DEFAULT '08:00:2b:01:02:03', bits bit(4) DEFAULT B'1010', varbits varbit DEFAULT B'101',
                doc xml DEFAULT '<a>1</a>', vector tsvector DEFAULT 'cat rat', search tsquery DEFAULT 'cat & rat',
                tags hstore DEFAULT '"a"=>"1", "b"=>NULL', more_tags hstore[] DEFAULT '{"\"a\"=>\"1\"",NULL}',
                nick citext DEFAULT 'Bob', tree ltree DEFAULT '1.2.3', address dv_address DEFAULT '(,"High ""St"", 1")')"#,
            "INSERT INTO dv_values DEFAULT VALUES",
            r"CREATE TABLE dv_spans (
                id bigserial PRIMARY KEY,
                ints int4range DEFAULT '[1,6)', after numrange DEFAULT '(1.5,2]', blank int8range DEFAULT 'empty',
                days daterange DEFAULT '[2004-01-01,)', naive tsrange DEFAULT '[2004-01-01 00:00,2005-01-01 00:00]',
                instants tstzrange DEFAULT '[2004-01-01 00:00+00,2005-01-01 00:00+02)',
                open tstzrange DEFAULT '[2004-01-01 00:00+00,infinity)', many int4multirange DEFAULT '{[1,3),[5,6)}',
                many_instants tstzmultirange DEFAULT '{[2004-01-01 00:00+00,2005-01-01 00:00+00)}',
                floats dv_floats DEFAULT '[1.5,2.5)', day date DEFAULT '2004-01-01', no_day date DEFAULT 'infinity',
                moment timestamptz DEFAULT '2004-01-01 00:00:00+01', never timestamptz DEFAULT '-infinity',
                ides date DEFAULT '0044-03-15 BC', ides_at timestamptz DEFAULT '0044-03-15 10:00:00+00 BC',
                far date DEFAULT '12004-01-01', far_at timestamptz DEFAULT '12004-01-01 10:00:00+00',
                ides_span daterange DEFAULT '[0044-03-15 BC,0044-03-17 BC)')",
            "INSERT INTO dv_spans DEFAULT VALUES",
        ],
    )
    .await;
    same_as_stored!(
        Values, &db, at, line, seg, area, path, shape, ring, cash, object, odd, span, term, host,
        net, mac, bits, varbits, doc, vector, search, tags, more_tags, nick, tree, address,
    );
    same_as_stored!(
        Spans,
        &db,
        ints,
        after,
        blank,
        days,
        naive,
        instants,
        open,
        many,
        many_instants,
        floats,
        day,
        no_day,
        moment,
        never,
        ides,
        ides_at,
        far,
        far_at,
        ides_span,
    );

    // A value equal to the default is no change; another one is.
    let given = Values::new()
        .set(Values::span, PgInterval::new(12, 2, 10_800_500_000))
        .set(Values::at, Point::new(1.5, 2.0))
        .set(Values::tree, Ltree::parse("4").unwrap())
        .unsaved(&db)
        .await
        .unwrap();
    let changed: Vec<&str> = given.changed().iter().map(|c| c.name()).collect();
    assert_eq!(changed, ["tree"]);
}

fn poor(query: Query<Worker>) -> Query<Worker> {
    query.filter(Worker::name.eq("Jamis") & Worker::salary.eq(50_000))
}

#[model(table_name = "dv_workers", default_scope = poor)]
pub struct Worker {
    pub id: Id<Worker>,
    pub name: Option<String>,
    pub salary: Option<i32>,
    pub grade: Option<i32>,
}

/// `PoorDeveloperCalledJamis.new(name: "David")`: the default scope is laid over the column defaults,
/// and what is given over the scope.
#[tokio::test]
async fn a_new_record_starts_from_the_default_scope() {
    let mut dbs = vec![Db::connect("sqlite::memory:").await.unwrap()];
    dbs.extend(common::pg("dv_workers").await);
    for db in &dbs {
        let id = match db.dialect() {
            Dialect::Postgres => "bigserial PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY AUTOINCREMENT",
        };
        run(
            db,
            &[&format!(
                "CREATE TABLE dv_workers (id {id}, name varchar(100), salary integer DEFAULT 70000, grade integer DEFAULT 3)"
            )],
        )
        .await;
        let shape = || Worker::new().set(Worker::name, "David");
        let draft = shape().unsaved(db).await.unwrap();
        assert_eq!(draft.get(Worker::name).as_deref(), Some("David"));
        assert_eq!(draft.get(Worker::salary), Some(50_000));
        assert_eq!(draft.get(Worker::grade), Some(3));
        let changed: Vec<&str> = draft.changed().iter().map(|c| c.name()).collect();
        assert_eq!(changed, ["name", "salary"]);
        // as the row it is stored as
        let row = shape().create().on(db).await.unwrap();
        assert_eq!((row.salary, row.grade), (Some(50_000), Some(3)));
        // NULL is a value that is given
        let none = Worker::new()
            .set(Worker::salary, None)
            .unsaved(db)
            .await
            .unwrap();
        assert_eq!(none.get(Worker::salary), None);
    }
}
