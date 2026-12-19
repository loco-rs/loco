//! `change_column_default_to` (Rails' one-value `change_column_default(table, column, value)`,
//! D1126): sets the default without saying what it was, so it is irreversible. SQLite
//! rebuilds the table, PostgreSQL runs `ALTER COLUMN .. SET/DROP DEFAULT`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator, RecordedOp};
use loco_orm::{raw, Error};

use super::common;
use common::{dbs, two, F};

fn base(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.integer("votes").default(0);
        t.string("title").null();
    });
}

async fn votes_of_new_row(db: &loco_orm::Db) -> i64 {
    raw::execute("INSERT INTO posts (title) VALUES ('x')")
        .run()
        .on(db)
        .await
        .unwrap();
    let (votes,): (i64,) = raw::query("SELECT votes FROM posts WHERE title = 'x'")
        .one()
        .on(db)
        .await
        .unwrap();
    raw::execute("DELETE FROM posts")
        .run()
        .on(db)
        .await
        .unwrap();
    votes
}

#[tokio::test]
async fn schema_form_sets_and_drops_the_default_on_both_dialects() {
    for db in dbs("sx_cdt_a").await {
        let migrations = two(
            F(base),
            F(|s| s.change_column_default_to("posts", "votes", 5)),
        )
        .add(
            3,
            "drop",
            F(|s| s.change_column_default_to("posts", "title", DefaultValue::none())),
        );
        let m = Migrator::new(&db, migrations);
        m.up_to(1).await.unwrap();
        assert_eq!(votes_of_new_row(&db).await, 0);
        m.up_to(2).await.unwrap();
        assert_eq!(votes_of_new_row(&db).await, 5);
        m.up().await.unwrap();
        assert_eq!(votes_of_new_row(&db).await, 5);
    }
}

#[tokio::test]
async fn table_form_and_irreversibility() {
    for db in dbs("sx_cdt_b").await {
        let migrations = two(
            F(base),
            F(|s| {
                s.change_table("posts", |t| {
                    t.change_default_to("votes", 9);
                });
            }),
        );
        let Err(Error::Irreversible { operation, .. }) = migrations.check_reversible() else {
            panic!("a one-value change_default must be irreversible");
        };
        assert_eq!(operation, "change_column_default posts.votes");
        let m = Migrator::new(&db, migrations);
        m.up().await.unwrap();
        assert_eq!(votes_of_new_row(&db).await, 9);
        let err = m.down(1).await.unwrap_err();
        assert!(matches!(err, Error::Irreversible { .. }), "{err:?}");
    }
}

#[test]
fn recorded_op_has_no_from() {
    let ops = Migrations::new()
        .add(
            1,
            "m",
            F(|s| s.change_column_default_to("posts", "votes", 1)),
        )
        .recorded(1, Direction::Up)
        .unwrap();
    assert_eq!(
        ops[0],
        RecordedOp::ChangeDefault {
            table: "posts".to_owned(),
            column: "votes".to_owned(),
            from: None,
            to: 1.into(),
        }
    );
}
