//! What the ORM reports without failing, the failures of an attached record found during the save, a
//! foreign key derived from `model_name`, `content_columns` and a raw statement in the background.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::load::RelColumn;
use loco_orm::prelude::*;
use loco_orm::types::LenientJson;
use loco_orm::{error_reporter, raw, Dialect, Graph, RelationInfo};
use std::sync::{Arc, Mutex};

#[model(table_name = "rn_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub payload: Option<LenientJson<Vec<i64>>>,
}

#[model(table_name = "rn_owners")]
#[has_many(plain: Thing, foreign_key = owner_id)]
#[has_many(saved: Thing, foreign_key = owner_id, autosave)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: Option<String>,
}

#[model(table_name = "rn_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub owner_id: Option<Id<Owner>>,
    #[validate(uniqueness)]
    pub code: String,
}

#[model(table_name = "rn_posts", model_name = "Blog::Post")]
#[has_many(comments: Comment)]
#[has_one(only_one: Comment)]
#[has_many(named: Comment, foreign_key = other_id)]
pub struct PostRecord {
    pub id: Id<PostRecord>,
}

#[model(table_name = "rn_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<PostRecord>>,
    pub other_id: Option<Id<PostRecord>>,
}

#[model(table_name = "rn_kinds", sti(column = kind, kinds = ["Small".to_owned()]))]
pub struct Small {
    pub id: Id<Small>,
    pub kind: String,
    #[column(name = "type")]
    pub of: String,
    pub owner_id: Option<i64>,
    pub things_count: i32,
    pub counted: i32,
}

#[test]
fn a_derived_key_takes_the_model_name() {
    let key = |info: RelationInfo| info.foreign_key.map(RelColumn::name);
    assert_eq!(
        key(RelationInfo::describe(PostRecord::comments)),
        Some("post_id")
    );
    assert_eq!(
        key(RelationInfo::describe(PostRecord::only_one)),
        Some("post_id")
    );
    assert_eq!(
        key(RelationInfo::describe(PostRecord::named)),
        Some("other_id")
    );
}

#[test]
fn content_columns_leave_out_the_subtype_column() {
    let names: Vec<&str> = Small::content_columns().iter().map(|c| c.name).collect();
    assert_eq!(names, ["type", "counted"]);
}

async fn table(db: &Db, name: &str, columns: &str) -> Result<()> {
    let key = match db.dialect() {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    raw::execute(&format!("DROP TABLE IF EXISTS {name}"))
        .run()
        .on(db)
        .await?;
    raw::execute(&format!("CREATE TABLE {name} (id {key}, {columns})"))
        .run()
        .on(db)
        .await?;
    Ok(())
}

/// The text of each report while `f` runs, of the ones about a document.
async fn reports<T>(f: impl IntoFuture<Output = Result<T>>) -> Result<(T, Vec<String>)> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let subscription = error_reporter::subscribe(move |error, source| {
        assert_eq!(source, "application.active_record");
        sink.lock().unwrap().push(error.to_string());
    });
    let value = f.await?;
    drop(subscription);
    let seen = std::mem::take(&mut *seen.lock().unwrap());
    Ok((value, seen))
}

async fn bad_documents_are_reported(db: &Db) -> Result<()> {
    table(db, "rn_notes", "payload TEXT").await?;
    let insert = "INSERT INTO rn_notes (payload) VALUES ('[1]'), ('---'), ('[\"secret\"]'), (NULL)";
    raw::execute(insert).run().on(db).await?;
    let (notes, seen) = reports(Note::query().order(Note::id).all().on(db)).await?;
    let read = |at: usize| {
        notes[at]
            .payload
            .as_ref()
            .map(|p| (p.value.clone(), p.raw.as_str()))
    };
    assert_eq!(read(0), Some((Some(vec![1]), "[1]")));
    assert_eq!(read(1), Some((None, "---")));
    assert_eq!(read(2), Some((None, "[\"secret\"]")));
    assert_eq!(read(3), None);
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert!(seen[0].contains("invalid JSON read as `None`"), "{seen:?}");
    // The report of a document of another shape does not quote it.
    assert!(
        seen[1].contains("not a `alloc::vec::Vec<i64>`") && !seen[1].contains("secret"),
        "{seen:?}"
    );
    // The subscription is over.
    assert!(Note::query().all().on(db).await.is_ok());
    Ok(())
}

async fn failures_during_the_save(db: &Db) -> Result<()> {
    table(db, "rn_owners", "name TEXT").await?;
    table(db, "rn_things", "owner_id BIGINT, code TEXT NOT NULL").await?;
    let thing = |code: &str| Thing::new().set(Thing::code, code);
    let failed = |saved: Result<Owner>| match saved {
        Err(Error::Validation(errors)) => errors,
        other => panic!("not refused: {other:?}"),
    };
    // Without `autosave` the relation is invalid; what the record failed on is kept beside it.
    let saved = Graph::create(Owner::new())
        .has_many(Owner::plain, thing("a"))
        .has_many(Owner::plain, thing("a"))
        .save()
        .on(db)
        .await;
    let errors = failed(saved);
    assert_eq!(errors.full_messages(), ["Plain is invalid"]);
    assert!(errors.of_child(Owner::plain, 0).is_none());
    let second = errors.of_child(Owner::plain, 1).unwrap();
    assert_eq!(second.full_messages(), ["Code has already been taken"]);
    // With it the failure is under the relation's column, at its place when the graph indexes.
    let graph = || {
        Graph::create(Owner::new())
            .has_many(Owner::saved, thing("b"))
            .has_many(Owner::saved, thing("b"))
    };
    let errors = failed(graph().save().on(db).await);
    assert_eq!(errors.on_assoc(Owner::saved, Thing::code).count(), 1);
    let errors = failed(graph().index_errors().save().on(db).await);
    assert_eq!(errors.on_assoc_at(Owner::saved, 1, Thing::code).count(), 1);
    assert_eq!(errors.attribute_names(), ["saved[1].code"]);
    assert_eq!(Owner::query().count().on(db).await?, 0);
    assert_eq!(Thing::query().count().on(db).await?, 0);
    // A plain save keeps nothing extra, and a good graph is stored.
    let good = Graph::create(Owner::new())
        .has_many(Owner::plain, thing("c"))
        .save();
    good.on(db).await?;
    assert_eq!(Thing::query().count().on(db).await?, 1);
    Ok(())
}

async fn raw_statements_in_the_background(db: &Db) -> Result<()> {
    let counted = raw::query::<(i64,)>("SELECT COUNT(*) FROM rn_things")
        .load_async()
        .on(db)
        .await?;
    assert!(counted.is_async());
    assert_eq!(counted.then(|rows| rows[0].0).wait().await?, 1);
    let things = raw::query::<Thing>("SELECT id, owner_id, code FROM rn_things").load_async();
    assert_eq!(things.on(db).await?.wait().await?[0].code, "c");
    let wrong = raw::query::<(i64,)>("SELECT nothing FROM rn_things")
        .load_async()
        .on(db)
        .await?;
    assert!(wrong.wait().await.is_err());
    Ok(())
}

async fn every_check(db: &Db) -> Result<()> {
    bad_documents_are_reported(db).await?;
    failures_during_the_save(db).await?;
    raw_statements_in_the_background(db).await
}

#[tokio::test]
async fn both_databases() -> Result<()> {
    // One test: a subscriber hears every report of the process.
    every_check(&Db::connect("sqlite::memory:").await?).await?;
    let Ok(url) = crate::common::pg_test_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db).await?;
    for name in ["rn_notes", "rn_things", "rn_owners"] {
        raw::execute(&format!("DROP TABLE {name}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
