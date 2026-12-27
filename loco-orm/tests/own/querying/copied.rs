//! `insert_select`: rows copied by a statement, past those a unique index refuses.
use loco_orm::prelude::*;
use loco_orm::Db;

use super::{run, support::targets};

#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "words")]
pub struct Word {
    pub id: Id<Word>,
    pub name: String,
}

/// Whatever the select ends in, SQLite must not read `ON CONFLICT` as a join's `ON`.
#[tokio::test]
async fn a_copy_that_skips_conflicts_takes_any_select() {
    for options in targets("own_copied").await {
        let db = Db::connect_with(options).await.unwrap();
        let id = match db.dialect() {
            loco_orm::Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(
            &db,
            &format!("CREATE TABLE tags (id {id}, name TEXT NOT NULL UNIQUE)"),
        )
        .await;
        run(
            &db,
            &format!("CREATE TABLE words (id {id}, name TEXT NOT NULL)"),
        )
        .await;
        run(
            &db,
            "INSERT INTO words (name) VALUES ('a'), ('b'), ('a'), ('c')",
        )
        .await;
        let words = || Word::query().select(Word::name);
        let some = |names: &'static [&'static str]| {
            Word::filter(Word::name.in_list(names.to_vec())).select(Word::name)
        };
        let selects = [
            ("all", words(), 3),
            ("noted", Word::query().annotate("why").select(Word::name), 3),
            ("distinct", words().distinct(), 3),
            ("filtered", some(&["a", "c"]), 2),
            ("ordered", words().order(Word::name), 3),
            ("limited", words().order(Word::id).limit(1), 1),
            ("union", some(&["a"]).union(some(&["b"])), 2),
            ("union of all", words().union_all(words()), 3),
        ];
        for (name, select, copied) in selects {
            run(&db, "DELETE FROM tags").await;
            let copy = || Tag::insert_select(Tag::name, select.clone()).on_conflict_ignore();
            let at = db.dialect();
            assert_eq!(copy().run().on(&db).await.unwrap(), copied, "{name} {at:?}");
            assert_eq!(copy().run().on(&db).await.unwrap(), 0, "{name} {at:?}");
        }
    }
}
