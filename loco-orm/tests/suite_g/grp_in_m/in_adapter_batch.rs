//! D788: text/binary limit validation, public `table_alias_for`, NaN-aware dirty tracking.
#![allow(dead_code)]
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::raw::quoting::{table_alias_for, table_alias_length};
use loco_orm::Dialect;

#[test]
fn table_alias() {
    assert_eq!(table_alias_for("posts", 10), "posts");
    assert_eq!(table_alias_for("posts_comments", 10), "posts_comm");
    assert_eq!(table_alias_for("dbo.posts", 10), "dbo_posts");
    assert_eq!(table_alias_length(Dialect::Postgres), 63);
    assert_eq!(table_alias_length(Dialect::Sqlite), 64);
}

struct Limits(u32);
impl Change for Limits {
    fn change(&self, s: &mut Schema) {
        let n = self.0;
        s.create_table("ab_limits", |t| {
            t.id();
            t.text("body").limit(n);
            t.binary("blob").limit(n);
        });
    }
}

#[tokio::test]
async fn text_and_binary_limits() {
    let mut urls = vec!["sqlite::memory:".to_string()];
    if let Ok(u) = crate::common::pg_url() {
        urls.push(u);
    }
    for url in urls {
        let db = Db::connect(&url).await.unwrap();
        let pg = db.dialect() == Dialect::Postgres;
        for table in ["ab_limits", "schema_migrations"] {
            raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        // Within 1 GB: "limitless", accepted.
        Migrator::new(
            &db,
            Migrations::new().add(20_261_100_000_001, "ok", Limits(100_000)),
        )
        .up()
        .await
        .unwrap();
        raw::execute("DROP TABLE ab_limits")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("DROP TABLE schema_migrations")
            .run()
            .on(&db)
            .await
            .unwrap();
        // Past it: PostgreSQL raises (Rails ArgumentError), SQLite ignores the limit.
        let res = Migrator::new(
            &db,
            Migrations::new().add(20_261_100_000_002, "big", Limits(4_294_967_295)),
        )
        .up()
        .await;
        if pg {
            let err = res.unwrap_err().to_string();
            assert!(err.contains("1GB - 1byte"), "{err}");
        } else {
            res.unwrap();
        }
        raw::execute("DROP TABLE IF EXISTS ab_limits")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("DROP TABLE IF EXISTS schema_migrations")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}

#[model(table_name = "ab_numbers")]
pub struct AbNumber {
    pub id: Id<AbNumber>,
    pub single: f32,
    pub double: f64,
}

#[tokio::test]
async fn reassigning_nan_and_infinity_is_not_a_change() {
    let mut urls = vec!["sqlite::memory:".to_string()];
    if let Ok(u) = crate::common::pg_url() {
        urls.push(u);
    }
    for url in urls {
        let db = Db::connect(&url).await.unwrap();
        let pg = db.dialect() == Dialect::Postgres;
        raw::execute("DROP TABLE IF EXISTS ab_numbers")
            .run()
            .on(&db)
            .await
            .unwrap();
        let pk = if pg {
            "bigserial primary key"
        } else {
            "integer primary key"
        };
        let real = if pg { "real" } else { "float" };
        raw::execute(&format!(
            "CREATE TABLE ab_numbers (id {pk}, single {real} not null, double {} not null)",
            if pg { "double precision" } else { "float" }
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        // Infinity everywhere; NaN only where the database stores it (SQLite turns NaN into NULL).
        let cases: &[(f32, f64)] = if pg {
            &[(f32::INFINITY, f64::NEG_INFINITY), (f32::NAN, f64::NAN)]
        } else {
            &[(f32::INFINITY, f64::NEG_INFINITY)]
        };
        for &(s, d) in cases {
            let rec = AbNumber::new()
                .set(AbNumber::single, s)
                .set(AbNumber::double, d)
                .create()
                .on(&db)
                .await
                .unwrap();
            let rec = AbNumber::find(rec.id).on(&db).await.unwrap();
            let change = rec
                .change()
                .set(AbNumber::single, s)
                .set(AbNumber::double, d);
            assert!(!change.has_changes_to_save(), "{url} {s} {d}");
        }
        raw::execute("DROP TABLE ab_numbers")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}
