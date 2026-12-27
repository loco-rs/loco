//! The generic fixture every row runs on, and the generic invariants (the stand-in for an app's
//! `invariants.sql` until a row names one). Same schema on both dialects.
use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::raw;

pub const SEED_ROWS: i64 = 2000;

pub async fn reset(db: &Db, dialect: Dialect) {
    for t in ["fx_child", "fx_ex", "fx_mig", "fx"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    let ddl = [
        "CREATE TABLE fx (id bigint PRIMARY KEY, n bigint NOT NULL CHECK (n >= 0), tag text NOT NULL)",
        "CREATE TABLE fx_child (id bigint PRIMARY KEY, fx_id bigint NOT NULL REFERENCES fx(id))",
    ];
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    if dialect == Dialect::Postgres {
        raw::execute(
            "CREATE TABLE fx_ex (id bigint PRIMARY KEY, n bigint, EXCLUDE USING btree (n WITH =))",
        )
        .run()
        .on(db)
        .await
        .unwrap();
        raw::execute(&format!(
            "INSERT INTO fx SELECT g, 0, repeat('x', 40) FROM generate_series(1, {SEED_ROWS}) g"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    } else {
        raw::execute("CREATE TABLE fx_ex (id bigint PRIMARY KEY, n bigint UNIQUE)")
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(&format!(
            "WITH RECURSIVE s(g) AS (SELECT 1 UNION ALL SELECT g + 1 FROM s WHERE g < {SEED_ROWS}) \
             INSERT INTO fx SELECT g, 0, 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx' FROM s"
        ))
        .run()
        .on(db)
        .await
        .unwrap();
    }
    raw::execute("INSERT INTO fx_child VALUES (1, 1), (2, 2)")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("INSERT INTO fx_ex VALUES (1, 7)")
        .run()
        .on(db)
        .await
        .unwrap();
}

/// Pass criterion 4. Each query returns zero rows when the database is consistent.
pub const INVARIANTS: [(&str, &str); 3] = [
    ("fx.n_non_negative", "SELECT id FROM fx WHERE n < 0"),
    (
        "fx_child.no_orphans",
        "SELECT c.id FROM fx_child c LEFT JOIN fx p ON p.id = c.fx_id WHERE p.id IS NULL",
    ),
    (
        "fx.seed_rows_present",
        "SELECT 1 WHERE (SELECT count(*) FROM fx WHERE id <= 2000) <> 2000",
    ),
];

pub async fn invariant_violations(db: &Db) -> Vec<String> {
    let mut bad = Vec::new();
    for (name, sql) in INVARIANTS {
        match raw::query::<(i64,)>(sql).all().on(db).await {
            Ok(rows) if rows.is_empty() => {}
            Ok(rows) => bad.push(format!("{name}: {} row(s)", rows.len())),
            Err(e) => bad.push(format!("{name}: query failed: {e}")),
        }
    }
    bad
}
