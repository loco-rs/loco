//! Adapter error translation and statement shapes (unit AG, D1373): Rails `adapter_test`
//! `*_violations_are_translated_to_specific_exception`, `create_record_with_pk_as_zero`,
//! `select_methods_passing_a_relation`, `database_related_exceptions_are_translated_to_statement_invalid`
//! — through typed models. SQLite always runs; PostgreSQL runs when `ORM_PG_URL` is set.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ag_ad_authors")]
pub struct AdAuthor {
    pub id: Id<AdAuthor>,
    pub name: String,
    pub rank: i32,
}

#[model(table_name = "ag_ad_books")]
pub struct AdBook {
    pub id: Id<AdBook>,
    pub author_id: Id<AdAuthor>,
    pub title: Option<String>,
}

async fn setup(db: &Db, pg: bool) {
    let (pk, rank, name) = if pg {
        ("bigserial PRIMARY KEY", "smallint", "varchar(10)")
    } else {
        ("integer PRIMARY KEY AUTOINCREMENT", "integer", "text")
    };
    for sql in [
        "DROP TABLE IF EXISTS ag_ad_books".to_owned(),
        "DROP TABLE IF EXISTS ag_ad_authors".to_owned(),
        format!("CREATE TABLE ag_ad_authors (id {pk}, name {name} NOT NULL UNIQUE, rank {rank} NOT NULL DEFAULT 0)"),
        format!("CREATE TABLE ag_ad_books (id {pk}, author_id bigint NOT NULL REFERENCES ag_ad_authors(id), title text NOT NULL)"),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

async fn scenario(db: &Db, pg: bool) {
    setup(db, pg).await;
    let ann = AdAuthor::new()
        .set(AdAuthor::name, "ann")
        .set(AdAuthor::rank, 1)
        .create()
        .on(db)
        .await
        .unwrap();

    // unique
    let err = AdAuthor::new()
        .set(AdAuthor::name, "ann")
        .set(AdAuthor::rank, 2)
        .skip_validation()
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UniqueViolation(_)), "{err:?}");

    // not null (a nullable model field over a NOT NULL column)
    let err = AdBook::new()
        .set(AdBook::author_id, ann.id)
        .set(AdBook::title, None)
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotNullViolation(_)), "{err:?}");

    // foreign key on insert, then on delete of the parent
    let err = AdBook::new()
        .set(AdBook::author_id, Id::new(987_654))
        .set(AdBook::title, Some("x".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");
    let book = AdBook::new()
        .set(AdBook::author_id, ann.id)
        .set(AdBook::title, Some("t".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap();
    let err = ann.destroy().on(db).await.unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");

    if pg {
        let err = AdAuthor::new()
            .set(AdAuthor::name, "abcdefghijk")
            .set(AdAuthor::rank, 0)
            .create()
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::ValueTooLong { .. }), "{err:?}");
        let err = AdAuthor::new()
            .set(AdAuthor::name, "big")
            .set(AdAuthor::rank, 40_000)
            .create()
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::ValueOutOfRange { .. }), "{err:?}");
    }

    // a relation passed where a value is expected: the subquery form
    let by_relation = AdBook::query()
        .filter(AdBook::author_id.in_query(AdAuthor::query().select(AdAuthor::id)))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(by_relation.len(), 1);
    assert_eq!(by_relation[0].id, book.id);

    // a bad statement is a database error, not a panic or a typed violation
    let err = raw::execute("SELECT nope FROM nowhere")
        .run()
        .on(db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Database(_)), "{err:?}");

    // a record created with a primary key of zero
    let zero = AdAuthor::new()
        .set(AdAuthor::id, Id::new(0))
        .set(AdAuthor::name, "zero")
        .set(AdAuthor::rank, 0)
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(AdAuthor::find(zero.id).on(db).await.unwrap().name, "zero");
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    scenario(&db, false).await;
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    scenario(&db, true).await;
}
