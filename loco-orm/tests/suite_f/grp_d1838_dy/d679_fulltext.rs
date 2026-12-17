//! Typed full-text search (D679): `to_tsvector`/`websearch_to_tsquery`, `@@`, `ts_rank`, `setweight`.
//! PG renders them; SQLite answers `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{plainto_tsquery, to_tsvector, websearch_to_tsquery, TsvectorOps, Weight};
use loco_orm::prelude::*;
use loco_orm::Dialect;

#[model(table_name = "d679_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
}

macro_rules! doc {
    () => {
        to_tsvector("english", Post::title)
            .set_weight(Weight::A)
            .concat_vector(to_tsvector("english", Post::body).set_weight(Weight::B))
    };
}

#[test]
fn renders_on_postgres() {
    let q = websearch_to_tsquery("english", "rust -java");
    let sql = Post::query()
        .filter(doc!().matches(q.clone()))
        .select((Post::id, doc!().rank(q.clone())))
        .order(doc!().rank(q).desc())
        .to_sql(Dialect::Postgres)
        .unwrap();
    assert!(
        sql.contains("to_tsvector(CAST(? AS regconfig)")
            || sql.contains("to_tsvector(CAST($1 AS regconfig)"),
        "{sql}"
    );
    assert!(sql.contains("setweight("), "{sql}");
    assert!(sql.contains(" @@ "), "{sql}");
    assert!(sql.contains("ts_rank("), "{sql}");
    assert!(sql.contains("websearch_to_tsquery("), "{sql}");
}

#[test]
fn plain_query_and_rank_cd_render() {
    let q = plainto_tsquery("simple", "a b");
    let sql = Post::query()
        .select(doc!().rank_cd(q))
        .to_sql(Dialect::Postgres)
        .unwrap();
    assert!(sql.contains("ts_rank_cd("), "{sql}");
    assert!(sql.contains("plainto_tsquery("), "{sql}");
}

#[test]
fn sqlite_is_unsupported() {
    let q = websearch_to_tsquery("english", "rust");
    let err = Post::query()
        .filter(doc!().matches(q))
        .to_sql(Dialect::Sqlite)
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}
