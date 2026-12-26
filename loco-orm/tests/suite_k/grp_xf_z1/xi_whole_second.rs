//! SQLite stores a whole-second time as `2024-06-15 12:00:00` and adds `.ffffff` only when the
//! microseconds are not zero (Rails' `quoted_date`), in binds, inlined literals and `quote`. The
//! expected text is `ActiveRecord` 8.1's on the same values; a `.000000` row written by hand still
//! reads back, and, compared as text, is not equal to the whole-second bind (as in Rails).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw::{self, quoting};
use loco_orm::types::Bind;
use loco_orm::{ConnectOptions, Dialect};

#[model(table_name = "xi_whole_second")]
pub struct Ev {
    pub id: Id<Ev>,
    pub at: Timestamp,
    pub tm: Option<Time>,
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

const fn tm(h: u32, us: u32) -> Time {
    Time::from_hms_micro_opt(h, 0, 0, us).unwrap()
}

async fn stored(db: &Db) -> Vec<(String, Option<String>)> {
    raw::query("SELECT at, tm FROM xi_whole_second ORDER BY id")
        .all()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn sqlite_writes_the_fraction_only_when_there_is_one() {
    for prepared in [true, false] {
        let opts = ConnectOptions::new("sqlite::memory:").max_connections(1);
        let db = Db::connect_with(opts.prepared_statements(prepared))
            .await
            .unwrap();
        raw::execute(
            "CREATE TABLE xi_whole_second (id INTEGER PRIMARY KEY, at TEXT NOT NULL, tm TEXT)",
        )
        .run()
        .on(&db)
        .await
        .unwrap();
        for (a, t) in [
            ("2024-06-15T12:00:00Z", tm(12, 0)),
            ("2024-06-15T12:00:00.123456Z", tm(12, 5)),
            ("2024-06-15T12:00:00.000500Z", tm(12, 0)),
        ] {
            let ev = Ev::new().set(Ev::at, at(a)).set(Ev::tm, Some(t));
            ev.create().on(&db).await.unwrap();
        }
        assert_eq!(
            stored(&db).await,
            [
                ("2024-06-15 12:00:00", "2000-01-01 12:00:00"),
                ("2024-06-15 12:00:00.123456", "2000-01-01 12:00:00.000005"),
                ("2024-06-15 12:00:00.000500", "2000-01-01 12:00:00"),
            ]
            .map(|(a, t)| (a.to_owned(), Some(t.to_owned())))
        );
        raw::execute("INSERT INTO xi_whole_second (at) VALUES ('2024-06-15 12:00:00.000000')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let noon = at("2024-06-15T12:00:00Z");
        let last = Ev::query()
            .order(Ev::id.desc())
            .first()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(last.map(|e| e.at), Some(noon));
        assert_eq!(
            Ev::filter(Ev::at.eq(noon)).count().on(&db).await.unwrap(),
            1
        );
    }
    let quote = |b: Bind| quoting::quote(&b, Dialect::Sqlite).unwrap();
    let noon = at("2024-06-15T12:00:00Z");
    assert_eq!(quote(Bind::Timestamp(noon)), "'2024-06-15 12:00:00'");
    assert_eq!(
        quote(Bind::NaiveDateTime(noon.naive_utc())),
        "'2024-06-15 12:00:00'"
    );
    assert_eq!(quote(Bind::Time(tm(9, 0))), "'2000-01-01 09:00:00'");
    assert_eq!(quote(Bind::Time(tm(9, 7))), "'2000-01-01 09:00:00.000007'");
}
