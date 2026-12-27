//! Feature by data-shape pairs: one table per value shape (four distinct values drawn from the shape's
//! members, ascending), and the same typed feature sweep over each. A test is one shape; the
//! features it ran are in its tags. SQLite and, with `ORM_PG_URL`, PostgreSQL.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::cognitive_complexity
)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Decimal, Timestamp};

/// One SQLite file db, and a PostgreSQL schema when `ORM_PG_URL` is set, each with its own DDL.
/// An empty list skips that dialect.
async fn each_db(
    name: &str,
    sqlite_ddl: &[&str],
    pg_ddl: &[&str],
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let mut guards = Vec::new();
    if !sqlite_ddl.is_empty() {
        let path = scratch::path(format!("kv_{name}_{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let db = Db::connect(&url).await.unwrap();
        for sql in sqlite_ddl {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
        out.push(("sqlite", db));
        guards.push(path);
    }
    if let (Ok(pg_url), false) = (crate::common::pg_server_url(), pg_ddl.is_empty()) {
        {
            let admin = Db::connect(&pg_url).await.unwrap();
            let schema = format!("kv_{name}");
            for sql in [
                format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
                format!("CREATE SCHEMA {schema}"),
            ] {
                raw::execute(&sql).run().on(&admin).await.unwrap();
            }
            let db = Db::connect_with(
                ConnectOptions::new(&pg_url)
                    .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
            )
            .await
            .unwrap();
            for sql in pg_ddl {
                raw::execute(sql).run().on(&db).await.unwrap();
            }
            out.push(("postgres", db));
        }
    }
    scratch::Held::new(out, guards)
}

const fn when(secs: i64, micros: u32) -> Timestamp {
    Timestamp::from_timestamp(secs, micros * 1000).unwrap()
}

fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}

macro_rules! shape {
    ($test:ident, $name:literal, $M:ident, $table:literal, $ty:ty, $sq:literal, $pg:literal, $vals:expr) => {
        #[model(table_name = $table)]
        pub struct $M {
            pub id: Id<$M>,
            pub v: $ty,
        }

        #[tokio::test]
        async fn $test() {
            let sq = concat!(
                "CREATE TABLE ",
                $table,
                " (id INTEGER PRIMARY KEY AUTOINCREMENT, v ",
                $sq,
                " NOT NULL)"
            );
            let pg = concat!(
                "CREATE TABLE ",
                $table,
                " (id bigserial PRIMARY KEY, v ",
                $pg,
                " NOT NULL)"
            );
            for (d, db) in each_db($name, &[sq], &[pg]).await {
                let run = async {
                    let v: [$ty; 4] = $vals;
                    // write.create, in a shuffled order
                    for i in [2usize, 0, 3, 1] {
                        let made = $M::new().set($M::v, v[i].clone()).create().on(&db).await?;
                        assert_eq!(made.v, v[i], "{d}: create returns the stored row");
                    }
                    // find.by / filter.eq: each value finds exactly itself
                    for x in &v {
                        let got = $M::find_by($M::v.eq(x.clone())).on(&db).await?;
                        assert_eq!(got.map(|r| r.v), Some(x.clone()), "{d}: find_by");
                        assert_eq!(
                            $M::filter($M::v.eq(x.clone())).count().on(&db).await?,
                            1,
                            "{d}: eq"
                        );
                    }
                    // the ordered comparisons
                    assert_eq!(
                        $M::filter($M::v.ne(v[0].clone())).count().on(&db).await?,
                        3,
                        "{d}: ne"
                    );
                    assert_eq!(
                        $M::filter($M::v.lt(v[2].clone())).count().on(&db).await?,
                        2,
                        "{d}: lt"
                    );
                    assert_eq!(
                        $M::filter($M::v.le(v[2].clone())).count().on(&db).await?,
                        3,
                        "{d}: le"
                    );
                    assert_eq!(
                        $M::filter($M::v.gt(v[1].clone())).count().on(&db).await?,
                        2,
                        "{d}: gt"
                    );
                    assert_eq!(
                        $M::filter($M::v.ge(v[1].clone())).count().on(&db).await?,
                        3,
                        "{d}: ge"
                    );
                    assert_eq!(
                        $M::filter($M::v.between(v[1].clone(), v[2].clone()))
                            .count()
                            .on(&db)
                            .await?,
                        2,
                        "{d}: between"
                    );
                    assert_eq!(
                        $M::filter($M::v.in_list([v[0].clone(), v[3].clone()]))
                            .count()
                            .on(&db)
                            .await?,
                        2,
                        "{d}: in"
                    );
                    assert_eq!(
                        $M::filter($M::v.not_in_list([v[0].clone(), v[3].clone()]))
                            .count()
                            .on(&db)
                            .await?,
                        2,
                        "{d}: not_in"
                    );
                    // order.by, find.first, find.last, select.columns
                    let asc: Vec<$ty> = $M::query()
                        .order($M::v.asc())
                        .all()
                        .on(&db)
                        .await?
                        .into_iter()
                        .map(|r| r.v)
                        .collect();
                    assert_eq!(asc, v.to_vec(), "{d}: order asc");
                    let desc: Vec<$ty> = $M::query()
                        .order($M::v.desc())
                        .all()
                        .on(&db)
                        .await?
                        .into_iter()
                        .map(|r| r.v)
                        .collect();
                    let mut rev = v.to_vec();
                    rev.reverse();
                    assert_eq!(desc, rev, "{d}: order desc");
                    let first = $M::query().order($M::v.asc()).first().on(&db).await?;
                    assert_eq!(first.map(|r| r.v), Some(v[0].clone()), "{d}: first");
                    let last = $M::query().order($M::v.asc()).last().on(&db).await?;
                    assert_eq!(last.map(|r| r.v), Some(v[3].clone()), "{d}: last");
                    let projected: Vec<$ty> = $M::query()
                        .order($M::v.asc())
                        .select($M::v)
                        .all()
                        .on(&db)
                        .await?;
                    assert_eq!(projected, v.to_vec(), "{d}: select columns");
                    // agg.min / agg.max
                    assert_eq!(
                        $M::query().minimum($M::v).on(&db).await?,
                        Some(v[0].clone()),
                        "{d}: min"
                    );
                    assert_eq!(
                        $M::query().maximum($M::v).on(&db).await?,
                        Some(v[3].clone()),
                        "{d}: max"
                    );
                    // write.update and write.update_all
                    let row = $M::find_by($M::v.eq(v[1].clone())).on(&db).await?.unwrap();
                    let up = row
                        .change()
                        .set($M::v, v[3].clone())
                        .update()
                        .on(&db)
                        .await?;
                    assert_eq!(up.v, v[3], "{d}: update returns the row");
                    assert_eq!(
                        $M::filter($M::v.eq(v[3].clone())).count().on(&db).await?,
                        2,
                        "{d}: update"
                    );
                    assert_eq!(
                        $M::filter($M::v.eq(v[1].clone())).count().on(&db).await?,
                        0,
                        "{d}: update"
                    );
                    let n = $M::filter($M::v.eq(v[3].clone()))
                        .change()
                        .set($M::v, v[1].clone())
                        .update_all()
                        .on(&db)
                        .await?;
                    assert_eq!(n, 2, "{d}: update_all");
                    assert_eq!(
                        $M::filter($M::v.eq(v[1].clone())).count().on(&db).await?,
                        2,
                        "{d}: update_all"
                    );
                    // bulk.insert_all on an emptied table
                    $M::filter($M::v.in_list(v.clone()))
                        .delete_all()
                        .on(&db)
                        .await?;
                    let rows = [3usize, 1, 0, 2].map(|i| $M::new().set($M::v, v[i].clone()));
                    let wrote = $M::insert_all(rows).run().on(&db).await?;
                    assert_eq!(wrote, 4, "{d}: insert_many");
                    let all: Vec<$ty> = $M::query()
                        .order($M::v.asc())
                        .all()
                        .on(&db)
                        .await?
                        .into_iter()
                        .map(|r| r.v)
                        .collect();
                    assert_eq!(all, v.to_vec(), "{d}: insert_many rows");
                    // find.or_create: an existing value is found, a new one created once
                    $M::filter($M::v.eq(v[0].clone()))
                        .delete_all()
                        .on(&db)
                        .await?;
                    let (_, made) = $M::query()
                        .find_or_create_by(
                            $M::v.eq(v[0].clone()),
                            $M::new().set($M::v, v[0].clone()),
                        )
                        .on(&db)
                        .await?;
                    assert!(made, "{d}: or_create creates");
                    let (_, made) = $M::query()
                        .find_or_create_by(
                            $M::v.eq(v[0].clone()),
                            $M::new().set($M::v, v[0].clone()),
                        )
                        .on(&db)
                        .await?;
                    assert!(!made, "{d}: or_create finds");
                    assert_eq!(
                        $M::filter($M::v.eq(v[0].clone())).count().on(&db).await?,
                        1,
                        "{d}"
                    );
                    Ok::<(), loco_orm::Error>(())
                };
                run.await.unwrap_or_else(|e| panic!("{d}: {e:?}"));
            }
        }
    };
}

shape!(
    fs_int_bounds,
    "fib",
    FsIb,
    "fs_ib",
    i64,
    "INTEGER",
    "bigint",
    [i64::MIN, -1, (1 << 53) + 1, i64::MAX]
);
shape!(
    fs_dec_precision,
    "fdp",
    FsDp,
    "fs_dp",
    Decimal,
    "NUMERIC",
    "numeric(38, 10)",
    [
        dec("-12345678.5"),
        dec("0.0009765625"),
        dec("1.5"),
        dec("99999999.75")
    ]
);
shape!(
    fs_str_case,
    "fsc",
    FsSc,
    "fs_sc",
    String,
    "TEXT",
    "text",
    [
        "A".to_owned(),
        "a".to_owned(),
        "ss".to_owned(),
        "ß".to_owned()
    ]
);
shape!(
    fs_str_quoting,
    "fsq",
    FsSq,
    "fs_sq",
    String,
    "TEXT",
    "text",
    [
        "\"dq\"".to_owned(),
        "'sq'".to_owned(),
        "a;--b".to_owned(),
        "back\\slash".to_owned()
    ]
);
shape!(
    fs_str_empty_ws,
    "fse",
    FsSe,
    "fs_se",
    String,
    "TEXT",
    "text",
    [
        String::new(),
        "\t".to_owned(),
        " ".to_owned(),
        "x ".to_owned()
    ]
);
shape!(
    fs_uni_astral,
    "fua",
    FsUa,
    "fs_ua",
    String,
    "TEXT",
    "text",
    [
        "a".to_owned(),
        "é".to_owned(),
        "漢".to_owned(),
        "😀".to_owned()
    ]
);
shape!(
    fs_uni_normalization,
    "fun",
    FsUn,
    "fs_un",
    String,
    "TEXT",
    "text",
    [
        "e\u{301}".to_owned(),
        "n\u{303}".to_owned(),
        "\u{e9}".to_owned(),
        "\u{f1}".to_owned()
    ]
);
shape!(
    fs_uni_bidi_invisible,
    "fub",
    FsUb,
    "fs_ub",
    String,
    "TEXT",
    "text",
    [
        "ab".to_owned(),
        "a\u{200B}b".to_owned(),
        "\u{200B}ab".to_owned(),
        "\u{202E}ab".to_owned()
    ]
);
shape!(
    fs_time_precision,
    "ftp",
    FsTp,
    "fs_tp",
    Timestamp,
    "TEXT",
    "timestamptz",
    [
        when(1_700_000_000, 0),
        when(1_700_000_000, 1),
        when(1_700_000_000, 123_456),
        when(1_700_000_000, 999_999)
    ]
);
