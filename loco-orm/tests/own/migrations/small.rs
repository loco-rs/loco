//! Single schema calls: defaults of `timestamps`, a constraint removed by name, a key's sequence by name.
use loco_orm::{raw, Dialect, Reflect as _};

use super::common::dbs;
use super::{run, up};

/// Rails `t.timestamps default: -> { "CURRENT_TIMESTAMP" }`.
#[tokio::test]
async fn timestamps_take_a_default() {
    for db in dbs("own_mg_stamps").await {
        up(&db, 1, |s| {
            s.create_table("notes", |t| {
                t.id();
                t.text("body");
                t.timestamps().default_sql("CURRENT_TIMESTAMP");
            });
            s.create_table("fixed", |t| {
                t.id();
                t.text("body");
                t.timestamps().default("2020-01-02 03:04:05");
            });
        })
        .await
        .unwrap();
        for table in ["notes", "fixed"] {
            run(&db, &format!("INSERT INTO {table} (body) VALUES ('a')")).await;
            let sql = format!(
                "SELECT count(*) FROM {table} WHERE created_at IS NOT NULL AND updated_at IS NOT NULL"
            );
            let set = raw::query::<(i64,)>(&sql).one().on(&db).await.unwrap();
            assert_eq!(set.0, 1, "{table}");
        }
        let year = "SELECT count(*) FROM fixed WHERE created_at < '2020-01-03' AND updated_at < '2020-01-03'";
        assert_eq!(raw::query::<(i64,)>(year).one().on(&db).await.unwrap().0, 1);
    }
}

#[tokio::test]
async fn a_constraint_is_removed_by_its_name() {
    for db in dbs("own_mg_constraint").await {
        up(&db, 1, |s| {
            s.create_table("prices", |t| {
                t.id();
                t.integer("cents");
                t.check_constraint("positive", "cents > 0");
            });
        })
        .await
        .unwrap();
        up(&db, 2, |s| s.remove_constraint("prices", "positive"))
            .await
            .unwrap();
        assert!(db
            .schema()
            .check_constraints("prices")
            .await
            .unwrap()
            .is_empty());
    }
}

/// Rails `reset_pk_sequence!(table, primary_key, sequence)`: the sequence need not belong to the column.
#[tokio::test]
async fn a_named_sequence_is_reset() {
    for db in dbs("own_mg_sequence").await {
        if db.dialect() != Dialect::Postgres {
            db.schema()
                .reset_pk_sequence_named("t", "id", "s")
                .await
                .unwrap();
            continue;
        }
        for sql in [
            "CREATE SEQUENCE \"Loose_seq\" MINVALUE 5",
            "CREATE TABLE loose (id bigint PRIMARY KEY )",
            "INSERT INTO loose VALUES (40)",
        ] {
            run(&db, sql).await;
        }
        let next = async || {
            let sql = "INSERT INTO loose VALUES (nextval('\"Loose_seq\"')) RETURNING id";
            raw::query::<(i64,)>(sql).one().on(&db).await.unwrap().0
        };
        // It belongs to no column, so the call that looks for it finds none.
        db.schema().reset_pk_sequence("loose").await.unwrap();
        assert_eq!(next().await, 5);
        let reset = async || {
            db.schema()
                .reset_pk_sequence_named("loose", "id", "Loose_seq")
                .await
        };
        reset().await.unwrap();
        assert_eq!(next().await, 41);
        run(&db, "DELETE FROM loose").await;
        reset().await.unwrap();
        assert_eq!(next().await, 5);
    }
}

/// SQLite would index the text `email COLLATE NOCASE` itself, and a unique index would let one row in.
#[tokio::test]
async fn an_expression_given_as_an_index_column_is_refused() {
    let with_sql: fn(&mut loco_orm::migrate::Schema) =
        |s| _ = s.add_index("people", "email COLLATE NOCASE").unique();
    let with_table: fn(&mut loco_orm::migrate::Schema) = |s| {
        s.create_table("pets", |t| {
            t.string("name");
            t.index("lower(name)");
        });
    };
    for (change, column) in [
        (with_sql, "email COLLATE NOCASE"),
        (with_table, "lower(name)"),
    ] {
        let db = super::common::sqlite().await;
        up(&db, 1, |s| {
            s.create_table("people", |t| {
                t.string("email");
                t.string("home town");
            });
        })
        .await
        .unwrap();
        let error = up(&db, 2, change).await.unwrap_err().to_string();
        let expected = format!("has no column `{column}`");
        assert!(error.contains(&expected), "{error}");
        up(&db, 2, |s| {
            _ = s.add_index("people", ["EMAIL", "home town"]).unique()
        })
        .await
        .unwrap();
    }
}
