//! D1507: PARTIAL oracle rows of ST's audit, first half by file path, completed with tests.
//! PostgreSQL runs when `ORM_PG_URL` is set. The rows: `reset_table_with_non_integer_pk`,
//! the cursor read under `preventing_writes`, `cidr` `changed_with_nil_values`, citext's
//! `change_table` with a json column, the reflected `tsvector`/`ltree` column types, and the
//! `infinity` float and datetime rows.
#![allow(clippy::unwrap_used, clippy::panic, clippy::too_many_lines)]

use super::scratch;
use chrono::NaiveDate;
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::pg::{Cidr, Infinitable};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::NaiveDateTime;

static PG_LOCK: scratch::Serial = scratch::Serial::new("cw_pg_partials_PG_LOCK");

async fn pg() -> Option<Db> {
    let url = crate::common::pg_url().ok()?;
    Some(Db::connect(&url).await.unwrap())
}

async fn ddl(db: &Db, sqls: &[&str]) {
    for s in sqls {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

/// `adapter__test_reset_table_with_non_integer_pk`: a text key has no sequence; resetting is
/// a no-op and later inserts still work.
#[tokio::test]
async fn reset_pk_sequence_with_non_integer_pk() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_text_pk",
            "CREATE TABLE cw_text_pk (code text PRIMARY KEY, n integer)",
            "INSERT INTO cw_text_pk VALUES ('a', 1)",
        ],
    )
    .await;
    db.schema().reset_pk_sequence("cw_text_pk").await.unwrap();
    db.schema().set_pk_sequence("cw_text_pk", 7).await.unwrap();
    ddl(&db, &["INSERT INTO cw_text_pk VALUES ('b', 2)"]).await;
    let (n,): (i64,) = raw::query("SELECT count(*) FROM cw_text_pk")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 2);
    ddl(&db, &["DROP TABLE cw_text_pk"]).await;
}

/// `test_doesnt_error_when_a_read_query_with_cursors_is_called_while_preventing_writes`.
#[tokio::test]
async fn cursor_reads_under_preventing_writes() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    db.transaction(async |tx| {
        let g = tx.preventing_writes();
        raw::execute("DECLARE cw_cur CURSOR FOR SELECT generate_series(1, 3)")
            .run()
            .on(&g)
            .await?;
        raw::execute("MOVE FORWARD 1 FROM cw_cur")
            .run()
            .on(&g)
            .await?;
        let (v,): (i32,) = raw::query("FETCH 1 FROM cw_cur").one().on(&g).await?;
        assert_eq!(v, 2);
        raw::execute("CLOSE cw_cur").run().on(&g).await?;
        // A real write on the same guard is still refused.
        let w = raw::execute("CREATE TABLE cw_cur_nope (i int)")
            .run()
            .on(&g)
            .await;
        assert!(matches!(w, Err(Error::ReadOnly { .. })), "{w:?}");
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[model(table_name = "cw_cidrs")]
pub struct Net {
    pub id: Id<Net>,
    pub net: Option<Cidr>,
}

/// `cidr__test_changed_with_nil_values`: nil to nil is clean, nil to a value is dirty.
#[tokio::test]
async fn cidr_changed_with_nil_values() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_cidrs",
            "CREATE TABLE cw_cidrs (id bigserial PRIMARY KEY, net cidr)",
        ],
    )
    .await;
    let row = Net::new().create().on(&db).await.unwrap();
    assert!(!row
        .clone()
        .change()
        .set(Net::net, None)
        .has_changes_to_save());
    let net: Cidr = "192.168.0.0/24".parse().unwrap();
    assert!(row
        .clone()
        .change()
        .set(Net::net, net)
        .has_changes_to_save());
    let saved = row
        .change()
        .set(Net::net, net)
        .update()
        .on(&db)
        .await
        .unwrap();
    assert!(!saved
        .clone()
        .change()
        .set(Net::net, net)
        .has_changes_to_save());
    assert!(saved.change().set(Net::net, None).has_changes_to_save());
    ddl(&db, &["DROP TABLE cw_cidrs"]).await;
}

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// `citext__test_change_table_supports_json`: a json column added to a citext table.
#[tokio::test]
async fn citext_change_table_supports_json() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    if raw::execute("CREATE EXTENSION IF NOT EXISTS citext")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        return;
    }
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_citexts",
            "CREATE TABLE cw_citexts (id bigserial PRIMARY KEY, cival citext)",
        ],
    )
    .await;
    // A fresh version per run: the migration table outlives the dropped test table.
    let version: i64 = chrono::Utc::now()
        .format("%Y%m%d%H%M%S")
        .to_string()
        .parse()
        .unwrap();
    Migrator::new(
        &db,
        Migrations::new().add(
            version,
            "add_json",
            Step(|s| {
                s.change_table("cw_citexts", |t| {
                    t.jsonb("payload").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let cols = db.schema().columns("cw_citexts").await.unwrap();
    let payload = cols.iter().find(|c| c.name == "payload").unwrap();
    assert_eq!(payload.sql_type, "jsonb");
    let cival = cols.iter().find(|c| c.name == "cival").unwrap();
    assert_eq!(cival.sql_type, "citext");
    ddl(&db, &["DROP TABLE cw_citexts"]).await;
}

/// `full_text__test_tsvector_column` and `ltree__test_column`: the reflected declared type.
#[tokio::test]
async fn reflected_tsvector_and_ltree_columns() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    let ltree = raw::execute("CREATE EXTENSION IF NOT EXISTS ltree")
        .run()
        .on(&db)
        .await
        .is_ok();
    let cols = if ltree { "ltree" } else { "text" };
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_reflect_ts",
            &format!(
                "CREATE TABLE cw_reflect_ts (id bigserial PRIMARY KEY, body tsvector, p {cols})"
            ),
        ],
    )
    .await;
    let found = db.schema().columns("cw_reflect_ts").await.unwrap();
    let ty = |n: &str| found.iter().find(|c| c.name == n).unwrap().sql_type.clone();
    assert_eq!(ty("body"), "tsvector");
    assert_eq!(ty("p"), cols);
    ddl(&db, &["DROP TABLE cw_reflect_ts"]).await;
}

#[model(table_name = "cw_inf")]
pub struct Inf {
    pub id: Id<Inf>,
    pub name: String,
    pub f: Option<f64>,
    pub at: Option<Infinitable<NaiveDateTime>>,
}

const fn naive(y: i32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, 6, 1)
        .unwrap()
        .and_hms_opt(1, 2, 3)
        .unwrap()
}

/// The `infinity` float and datetime rows: string cast, `update_all`, infinite `between`.
#[tokio::test]
async fn infinity_float_and_datetime() {
    let _t = PG_LOCK.lock().await;
    let Some(db) = pg().await else { return };
    ddl(
        &db,
        &[
            "DROP TABLE IF EXISTS cw_inf",
            "CREATE TABLE cw_inf (id bigserial PRIMARY KEY, name text NOT NULL, f float8, \
             at timestamp)",
        ],
    )
    .await;

    // test_type_casting_string_on_a_float_column: the text "Infinity" parses to the float.
    let pos: f64 = "Infinity".parse().unwrap();
    let neg: f64 = "-Infinity".parse().unwrap();
    assert!(pos.is_infinite() && neg.is_infinite() && neg < 0.0);
    let a = Inf::new()
        .set(Inf::name, "a")
        .set(Inf::f, pos)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Inf::find(a.id).on(&db).await.unwrap().f,
        Some(f64::INFINITY)
    );
    let b = Inf::new()
        .set(Inf::name, "b")
        .set(Inf::f, neg)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Inf::find(b.id).on(&db).await.unwrap().f,
        Some(f64::NEG_INFINITY)
    );

    // test_update_all_with_infinity_on_a_float_column
    let n = Inf::query()
        .filter(Inf::name.eq("a"))
        .change()
        .set(Inf::f, f64::NEG_INFINITY)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        Inf::query()
            .filter(Inf::f.eq(f64::NEG_INFINITY))
            .count()
            .on(&db)
            .await
            .unwrap(),
        2
    );

    // test_update_all_with_infinity_on_a_datetime_column
    for (name, y) in [("c", 2000), ("d", 2020)] {
        Inf::new()
            .set(Inf::name, name)
            .set(Inf::at, Infinitable::Finite(naive(y)))
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let n = Inf::query()
        .filter(Inf::name.eq("c"))
        .change()
        .set(Inf::at, Infinitable::Infinity)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 1);
    Inf::query()
        .filter(Inf::name.eq("d"))
        .change()
        .set(Inf::at, Infinitable::NegInfinity)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        Inf::query()
            .filter(Inf::at.eq(Infinitable::Infinity))
            .count()
            .on(&db)
            .await
            .unwrap(),
        1
    );

    // test_where_clause_with_infinite_range_on_a_datetime_column
    let all = Inf::query()
        .filter(Inf::at.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .count()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(all, 2);
    let finite = Inf::query()
        .filter(Inf::at.between(
            Infinitable::Finite(naive(1990)),
            Infinitable::Finite(naive(2030)),
        ))
        .count()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(finite, 0);
    ddl(&db, &["DROP TABLE cw_inf"]).await;
}
