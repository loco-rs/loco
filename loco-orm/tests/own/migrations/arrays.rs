//! The element type of a PostgreSQL array keeps the length and digits it was given.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColumnBuilder, Compat, DatetimeType, DumpOptions, TableBuilder};
use loco_orm::{raw, Db};

use super::common::pg;
use super::{up, F};

/// The type of every column of `table` but its key, as PostgreSQL spells it.
async fn types(db: &Db, table: &str) -> Vec<String> {
    raw::query::<(String,)>(&format!(
        "SELECT format_type(atttypid, atttypmod) FROM pg_attribute \
         WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped \
         AND attname <> 'id' ORDER BY attnum"
    ))
    .all()
    .on(db)
    .await
    .unwrap()
    .into_iter()
    .map(|(ty,)| ty)
    .collect()
}

/// The column lines of the dump, without the key.
async fn dumped(db: &Db, options: DumpOptions) -> Vec<String> {
    let dump = db.dump_schema(&options).await.unwrap().render();
    dump.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("t.") && !l.starts_with("t.id("))
        .map(str::to_owned)
        .collect()
}

/// Columns, each with the type PostgreSQL gives it; the calls are what a dump writes.
macro_rules! columns {
    ($t:ident: $($call:expr => $ty:literal;)*) => {
        (
            |$t: &mut TableBuilder| { $(_ = $call;)* },
            [$($ty),*],
            [$(concat!(stringify!($call), ";")),*],
        )
    };
}

fn squeezed(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[tokio::test]
async fn an_array_is_dumped_with_the_options_of_its_element() {
    let (_table, wanted, calls) = columns! { t:
        t.array("a", |e| { e.string().limit(10); }) => "character varying(10)[]";
        t.array("b", |e| { e.string(); }) => "character varying[]";
        t.array("c", |e| { e.datetime().precision(3); }) => "timestamp(3) without time zone[]";
        t.array("d", |e| { e.datetime(); }) => "timestamp(6) without time zone[]";
        t.array("e", |e| { e.datetime().precision(None); }) => "timestamp without time zone[]";
        t.array("f", |e| { e.timestamp().precision(0); }) => "timestamp(0) with time zone[]";
        t.array("g", |e| { e.timestamp(); }) => "timestamp(6) with time zone[]";
        t.array("h", |e| { e.timestamp().precision(None); }) => "timestamp with time zone[]";
        t.array("i", |e| { e.time().precision(2); }) => "time(2) without time zone[]";
        t.array("j", |e| { e.time().precision(6); }) => "time(6) without time zone[]";
        t.array("k", |e| { e.time().precision(None); }) => "time without time zone[]";
        t.array("l", |e| { e.decimal(10, 2); }) => "numeric(10,2)[]";
        t.array("m", |e| { e.decimal_unbounded(); }) => "numeric[]";
        t.array("n", |e| { e.float(); }) => "real[]";
        t.array("o", |e| { e.double(); }) => "double precision[]";
        t.array("p", |e| { e.char(3); }) => "character(3)[]";
        t.time("v").precision(None) => "time without time zone";
        t.time("w").precision(6) => "time(6) without time zone";
    };
    // Made by SQL, so that the dump is read against the database's own types.
    let Some(db) = pg("own_mg_array_dump").await else {
        return;
    };
    let list: Vec<String> = calls
        .iter()
        .zip(wanted)
        .map(|(call, ty)| format!("{} {ty} NOT NULL", call.split('"').nth(1).unwrap()))
        .collect();
    let sql = format!(
        "CREATE TABLE lists (id bigserial PRIMARY KEY, {})",
        list.join(", ") + ", x time(3) with time zone[] NOT NULL, y time with time zone NOT NULL"
    );
    raw::execute(&sql).run().on(&db).await.unwrap();
    let lines = dumped(&db, DumpOptions::new()).await;
    let squeeze = |lines: &[String]| lines.iter().map(|l| squeezed(l)).collect::<Vec<_>>();
    let calls: Vec<String> = calls.iter().map(|c| (*c).to_owned()).collect();
    assert_eq!(squeeze(&lines), squeeze(&calls));
    // A type without a call of its own is added by its name.
    let dump = db.dump_schema(&DumpOptions::new()).await.unwrap().render();
    for column in [
        r#"ADD COLUMN \"x\" time(3) with time zone[] NOT NULL"#,
        r#"ADD COLUMN \"y\" time with time zone NOT NULL"#,
    ] {
        assert!(dump.contains(column), "{dump}");
    }
}

#[tokio::test]
async fn a_dump_with_arrays_makes_the_same_table() {
    let Some(db) = pg("own_mg_array_load").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("lists", |t| {
            t.id();
            t.array("a", |e| _ = e.string().limit(10));
            t.array("b", |e| _ = e.datetime().precision(3));
            t.array("c", |e| _ = e.datetime());
            t.array("d", |e| _ = e.datetime().precision(None));
            t.array("e", |e| _ = e.timestamp().precision(0));
            t.array("f", |e| _ = e.time().precision(2));
            t.array("g", |e| _ = e.time().precision(None));
            t.array("h", |e| _ = e.decimal(10, 2));
            t.array("i", |e| _ = e.char(3));
            t.array("j", |e| _ = e.interval().precision(3));
            // Rails gives them as options of the column: `precision: 3, array: true`.
            t.array("k", |e| _ = e.datetime()).precision(3);
            t.composite("l", "character(3)[]");
            t.composite("m", "interval(3)[]");
            t.composite("n", "time(3) with time zone[]");
            t.time("o").precision(None);
        });
    })
    .await
    .unwrap();
    let wanted = [
        "character varying(10)[]",
        "timestamp(3) without time zone[]",
        "timestamp(6) without time zone[]",
        "timestamp without time zone[]",
        "timestamp(0) with time zone[]",
        "time(2) without time zone[]",
        "time without time zone[]",
        "numeric(10,2)[]",
        "character(3)[]",
        "interval(3)[]",
        "timestamp(3) without time zone[]",
        "character(3)[]",
        "interval(3)[]",
        "time(3) with time zone[]",
        "time without time zone",
    ];
    assert_eq!(types(&db, "lists").await, wanted);
}

#[tokio::test]
async fn an_array_column_is_added_and_changed_with_the_options_of_its_element() {
    let Some(db) = pg("own_mg_array_change").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("lists", |t| {
            t.id();
        });
        s.add_column("lists", "a", |c| _ = c.array(|e| _ = e.time().precision(1)));
        s.add_column("lists", "b", |c| _ = c.array(|e| _ = e.text()));
        s.change_column("lists", "b", |c| {
            c.array(|e| _ = e.string().limit(7));
        });
        s.add_column("lists", "c", |c| _ = c.array(|e| _ = e.datetime()));
        s.change_column("lists", "c", |c| {
            c.array(|e| _ = e.datetime().precision(4));
        });
        s.datetime_type(DatetimeType::Timestamptz);
        s.add_column("lists", "d", |c| _ = c.text().null());
        s.change_column("lists", "d", |c| _ = c.datetime())
            .using("NULL::timestamptz");
    })
    .await
    .unwrap();
    assert_eq!(
        types(&db, "lists").await,
        [
            "time(1) without time zone[]",
            "character varying(7)[]",
            "timestamp(4) without time zone[]",
            "timestamp(6) with time zone",
        ]
    );
}

/// `datetime` means the same in an array as in a column, also in a migration of an earlier release.
#[tokio::test]
async fn a_datetime_in_an_array_follows_the_setting() {
    let Some(db) = pg("own_mg_array_datetime").await else {
        return;
    };
    up(&db, 1, |s| {
        s.datetime_type(DatetimeType::Timestamptz);
        s.create_table("new", |t| {
            t.id();
            t.array("at", |e| _ = e.datetime());
            t.array("naive", |e| _ = e.timestamp_naive());
        });
        s.add_column("new", "added", |c| _ = c.array(|e| _ = e.datetime()));
        s.compat(Compat::V6_1);
        s.create_table("old", |t| {
            t.id();
            t.array("at", |e| _ = e.datetime());
        });
    })
    .await
    .unwrap();
    assert_eq!(
        types(&db, "new").await,
        [
            "timestamp(6) with time zone[]",
            "timestamp(6) without time zone[]",
            "timestamp(6) with time zone[]",
        ]
    );
    assert_eq!(types(&db, "old").await, ["timestamp without time zone[]"]);
    let options = DumpOptions::new()
        .only(&["new"])
        .datetime_type(DatetimeType::Timestamptz);
    let lines = dumped(&db, options).await;
    assert!(lines[0].contains("e.datetime();"), "{lines:?}");
    assert!(lines[1].contains("e.timestamp_naive();"), "{lines:?}");
}

/// What belongs to the column is not lost when it is given to the element.
#[tokio::test]
async fn an_option_of_the_column_is_refused_on_the_element() {
    let cases: [fn(&mut ColumnBuilder); 5] = [
        |c| _ = c.array(|e| _ = e.text().null()),
        |c| _ = c.array(|e| _ = e.text().default("x")),
        |c| _ = c.array(|e| _ = e.text().unique()),
        |c| _ = c.array(|e| _ = e.text().index()),
        |c| _ = c.array(|e| _ = e.text().collation(Collation::Binary)),
    ];
    thread_local!(static COLUMN: std::cell::Cell<fn(&mut ColumnBuilder)> = const { std::cell::Cell::new(|_| ()) });
    let db = super::common::sqlite().await;
    for column in cases {
        COLUMN.set(column);
        let one = Migrations::new().add(
            1,
            "one",
            F(|s: &mut Schema| {
                s.create_table("t", |t| {
                    t.id();
                });
                s.add_column("t", "c", |c| COLUMN.get()(c));
            }),
        );
        let error = Migrator::new(&db, one)
            .plan(Direction::Up, loco_orm::Dialect::Postgres)
            .expect_err("the option was dropped")
            .to_string();
        assert!(error.contains("after `array(..)`"), "{error}");
    }
}
