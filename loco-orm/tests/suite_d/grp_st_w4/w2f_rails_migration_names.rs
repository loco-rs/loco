//! Migration methods under their Rails names: `add_foreign_key(from, to)` infers the
//! columns (`.column(..)` / `.primary_key(..)` name them), `t.bigint`, `t.check_constraint`,
//! `add_check_constraint`, `change_column_null`, `change_column_default` and
//! `t.index(..).unique()`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator, RecordedOp};
use loco_orm::raw;

use super::common;
use common::{dbs, F};

fn base(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name");
    });
    s.create_table("posts", |t| {
        t.id();
        t.bigint("author_id");
        t.bigint("editor_id").null();
        t.integer("votes").default(0);
        t.string("slug").null();
        t.check_constraint("votes_positive", "votes >= 0");
        t.index("slug").unique();
    });
}

fn changes(s: &mut Schema) {
    s.add_foreign_key("posts", "authors");
    s.add_foreign_key("posts", "authors").column("editor_id");
    s.change_column_default("posts", "votes", 0, 1);
    s.change_column_null("posts", "slug", false)
        .backfill("none".to_owned());
}

fn migrations() -> Migrations {
    Migrations::new()
        .add(1, "base", F(base))
        .add(2, "changes", F(changes))
}

#[test]
fn foreign_keys_are_inferred_or_named_by_column() {
    let ops = migrations().recorded(2, Direction::Up).unwrap();
    let fks: Vec<_> = ops
        .iter()
        .filter_map(|op| match op {
            RecordedOp::AddForeignKey(fk) => Some((fk.columns.clone(), fk.ref_table.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        fks,
        vec![
            (vec!["author_id".to_owned()], "authors".to_owned()),
            (vec!["editor_id".to_owned()], "authors".to_owned()),
        ]
    );
    let verbs: Vec<_> = ops.iter().map(RecordedOp::verb).collect();
    assert_eq!(
        verbs,
        [
            "add_foreign_key",
            "add_foreign_key",
            "change_column_default",
            "change_column_null"
        ]
    );
}

#[test]
fn check_constraint_and_unique_index_are_recorded() {
    let ops = Migrations::new()
        .add(
            1,
            "m",
            F(|s| {
                s.add_check_constraint("posts", "votes_positive", "votes >= 0");
                s.add_index("posts", "slug").unique();
            }),
        )
        .recorded(1, Direction::Up)
        .unwrap();
    assert!(matches!(
        &ops[0],
        RecordedOp::AddCheck { name, sql, .. } if name == "votes_positive" && sql == "votes >= 0"
    ));
    assert_eq!(ops[0].verb(), "add_check_constraint");
    assert!(matches!(&ops[1], RecordedOp::AddIndex(ix) if ix.unique));
}

#[tokio::test]
async fn the_renamed_methods_run_and_revert_on_both_dialects() {
    for db in dbs("w2f_rails_mig").await {
        let m = Migrator::new(&db, migrations());
        m.up_to(1).await.unwrap();
        raw::execute("INSERT INTO authors (name) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("INSERT INTO posts (author_id) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        assert!(
            raw::execute("INSERT INTO posts (author_id, votes) VALUES (1, -1)")
                .run()
                .on(&db)
                .await
                .is_err(),
            "t.check_constraint is enforced"
        );
        assert!(
            raw::execute(
                "INSERT INTO posts (author_id, slug) VALUES (1, NULL), (1, 'x'), (1, 'x')"
            )
            .run()
            .on(&db)
            .await
            .is_err(),
            "t.index(..).unique() is enforced"
        );

        m.up().await.unwrap();
        let (slug,): (String,) = raw::query("SELECT slug FROM posts")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(slug, "none", "change_column_null backfills");
        raw::execute("INSERT INTO posts (author_id, slug) VALUES (1, 'b')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let (votes,): (i64,) = raw::query("SELECT votes FROM posts WHERE slug = 'b'")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(votes, 1, "change_column_default");

        m.down(1).await.unwrap();
        raw::execute("INSERT INTO posts (author_id) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}
