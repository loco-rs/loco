//! Unit AT (D254-F3): `Serialized<T>` / `SerializedBlob<T>`, Rails' `serialize :content, type: Hash`:
//! a typed document whose NULL reads as the type's default. Behaviour runs on SQLite always and on
//! PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §143.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use std::collections::BTreeMap;

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

/// `serialize :settings, type: Hash`.
pub type Hash = BTreeMap<String, String>;

/// A topic: a Hash document, an Array document, an Array document in a `binary` column, and a
/// plain `Json` document for contrast.
#[model(table_name = "at_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub settings: Option<Serialized<Hash>>,
    pub tags: Option<Serialized<Vec<String>>>,
    pub blob: Option<SerializedBlob<Vec<String>>>,
    pub plain: Option<Json<Hash>>,
}

/// The same table read with the Array declaration on the Hash column.
#[model(table_name = "at_topics")]
pub struct Mismatched {
    pub id: Id<Mismatched>,
    pub settings: Option<Serialized<Vec<String>>>,
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE at_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, settings TEXT, tags TEXT, blob BLOB, plain TEXT)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE at_topics (id bigserial PRIMARY KEY, settings text, tags text, blob bytea, plain text)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

fn hash(pairs: &[(&str, &str)]) -> Hash {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// How many rows of `at_topics` hold SQL NULL in `column`.
async fn nulls(db: &Db, column: &str) -> i64 {
    let (n,) = raw::query::<(i64,)>(&format!(
        "SELECT COUNT(*) FROM at_topics WHERE {column} IS NULL"
    ))
    .one()
    .on(db)
    .await
    .unwrap();
    n
}

// ---- NULL reads as the default -------------------------------------------------------------

#[tokio::test]
async fn guide_null_reads_as_the_default() {
    for db in databases("at_serialized_null").await {
        // `Topic.new` with nothing set: every column is NULL in the table.
        let topic = Topic::new().create().on(&db).await.unwrap();
        assert_eq!(topic.settings, Some(Serialized(Hash::new())));
        assert_eq!(topic.tags, Some(Serialized(Vec::new())));
        assert_eq!(topic.blob, Some(SerializedBlob(Vec::new())));
        // A plain `Json` column keeps `None` for NULL.
        assert_eq!(topic.plain, None);
        assert_eq!(nulls(&db, "settings").await, 1);

        let found = Topic::find(topic.id).on(&db).await.unwrap();
        assert_eq!(found.settings, Some(Serialized(Hash::new())));
        assert_eq!(found.blob, Some(SerializedBlob(Vec::new())));
        assert_eq!(found.plain, None);
    }
}

#[tokio::test]
async fn guide_a_document_is_written_as_the_document() {
    for db in databases("at_serialized_write").await {
        let topic = Topic::new()
            .set(Topic::settings, Serialized(hash(&[("color", "blue")])))
            .set(Topic::tags, Serialized(vec!["a".to_owned()]))
            .set(Topic::blob, SerializedBlob(vec!["b".to_owned()]))
            .create()
            .on(&db)
            .await
            .unwrap();
        let found = Topic::find(topic.id).on(&db).await.unwrap();
        assert_eq!(found.settings, Some(Serialized(hash(&[("color", "blue")]))));
        assert_eq!(found.tags, Some(Serialized(vec!["a".to_owned()])));
        assert_eq!(found.blob, Some(SerializedBlob(vec!["b".to_owned()])));
        assert_eq!(nulls(&db, "settings").await, 0);

        // `None` is NULL, and so is the empty document (D396, as in Rails).
        let cleared = found
            .change()
            .set(Topic::settings, None::<Serialized<Hash>>)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(cleared.settings, Some(Serialized(Hash::new())));
        assert_eq!(nulls(&db, "settings").await, 1);
        let emptied = Topic::new()
            .set(Topic::settings, Serialized(Hash::new()))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(nulls(&db, "settings").await, 2);
        assert_eq!(emptied.settings, Some(Serialized(Hash::new())));

        // `where(settings: nil)` finds both NULL rows.
        let ids: Vec<Id<Topic>> = Topic::query()
            .filter(Topic::settings.is_null())
            .order(Topic::id.asc())
            .all()
            .on(&db)
            .await
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, vec![cleared.id, emptied.id]);
    }
}

#[tokio::test]
async fn guide_the_json_text_null_and_a_blank_blob_read_as_the_default() {
    for db in databases("at_serialized_legacy").await {
        let empty_blob = match db.dialect() {
            Dialect::Sqlite => "X''",
            _ => "''::bytea",
        };
        // An old writer stored the JSON text `null` for NULL; a blank blob is no document either.
        raw::execute(&format!(
            "INSERT INTO at_topics (settings, tags, blob) VALUES ('null', 'null', {empty_blob})"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        let topic = Topic::query().first().on(&db).await.unwrap().unwrap();
        assert_eq!(topic.settings, Some(Serialized(Hash::new())));
        assert_eq!(topic.tags, Some(Serialized(Vec::new())));
        assert_eq!(topic.blob, Some(SerializedBlob(Vec::new())));
        assert_eq!(nulls(&db, "settings").await, 0);
    }
}

// ---- a stored document that is not the declared type fails, it is not defaulted --------------

#[tokio::test]
async fn guide_a_document_of_another_type_is_an_error() {
    for db in databases("at_serialized_mismatch").await {
        let topic = Topic::new()
            .set(Topic::settings, Serialized(hash(&[("zomg", "true")])))
            .create()
            .on(&db)
            .await
            .unwrap();
        // `Topic.serialize :settings, type: Array` on a stored Hash.
        let error = Mismatched::find(Id::new(*topic.id.get()))
            .on(&db)
            .await
            .unwrap_err();
        assert!(error.to_string().contains("invalid type"), "{error}");

        // A blob that is not JSON.
        let garbage = match db.dialect() {
            Dialect::Sqlite => "X'7B'",
            _ => "'{'::bytea",
        };
        raw::execute(&format!("INSERT INTO at_topics (blob) VALUES ({garbage})"))
            .run()
            .on(&db)
            .await
            .unwrap();
        let rows = Topic::query().all().on(&db).await;
        assert!(rows.is_err());
    }
}
