//! Schema reflection (D120): `db.schema()` reads tables, columns, indexes, foreign keys,
//! check and unique constraints back as typed values. SQL snapshots of the catalog
//! statements for both dialects; behaviour on SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §56 is `guide_reflection`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::{DbAction, DbColumnType, DbDefault};

#[model(table = "s2_books")]
pub struct S2Book {
    pub id: Id<S2Book>,
    pub author_id: i64,
    pub title: String,
    pub price: Decimal,
    pub flag: bool,
    pub note: Option<String>,
}

#[test]
fn catalog_sql_snapshot() {
    use loco_orm::migrate::reflect_sql::{sql, Read};
    let s = sql(Dialect::Sqlite, Read::Columns).unwrap();
    assert!(s.starts_with("SELECT name, type, \"notnull\", dflt_value, pk, hidden FROM pragma_table_xinfo(?)"));
    let p = sql(Dialect::Postgres, Read::Columns).unwrap();
    assert!(p.contains("format_type(a.atttypid, a.atttypmod)") && p.contains("to_regclass(quote_ident($1::text))"));
    assert!(sql(Dialect::Sqlite, Read::Uniques).is_none());
    assert!(sql(Dialect::Postgres, Read::Uniques).unwrap().contains("contype = 'u'"));
}

async fn setup(db: &Db, ddl: &[&str]) -> Result<()> {
    for stmt in ddl {
        raw::execute(stmt).run(db).await?;
    }
    Ok(())
}

/// The guide example.
async fn guide_reflection(db: &Db) -> Result<()> {
    let schema = db.schema();
    assert!(schema.table_exists("s2_authors").await?);
    let name = schema.column("s2_authors", "name").await?.unwrap();
    assert_eq!(name.ty, DbColumnType::Varchar);
    assert_eq!(name.limit, Some(40));
    assert!(!name.null);
    assert_eq!(name.default_text(), Some("anon"));
    assert_eq!(schema.primary_key("s2_authors").await?, ["id"]);
    Ok(())
}

async fn every_check(db: &Db) -> Result<()> {
    guide_reflection(db).await?;
    let schema = db.schema();
    assert!(!schema.table_exists("s2_nope").await?);
    assert!(schema.view_exists("s2_view").await?);
    assert!(!schema.table_exists("s2_view").await?);
    assert!(schema.data_source_exists("s2_view").await?);

    let cols = schema.columns("s2_books").await?;
    let names: Vec<_> = cols.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["id", "author_id", "title", "price", "flag", "note"]);
    let price = &cols[3];
    assert_eq!((price.ty, price.precision, price.scale), (DbColumnType::Numeric, Some(8), Some(2)));
    assert_eq!(price.default, Some(DbDefault::Literal("1.5".into())));
    assert_eq!(cols[4].default_bool(), Some(true));
    assert!(cols[5].null && cols[5].default.is_none());
    assert!(cols[0].primary_key && cols[0].auto_increment);

    let idx = schema.indexes("s2_books").await?;
    assert_eq!(idx.len(), 2);
    assert!(schema.index_exists("s2_books", &["author_id", "title"]).await?);
    assert!(schema.index_exists("s2_books", &["title"]).await?);
    assert!(!schema.index_exists("s2_books", &["note"]).await?);
    let u = schema.index_named("s2_books", "s2_books_title").await?.unwrap();
    assert!(u.unique);

    let fks = schema.foreign_keys("s2_books").await?;
    assert_eq!(fks.len(), 1);
    assert_eq!(fks[0].to_table, "s2_authors");
    assert_eq!(fks[0].columns, ["author_id"]);
    assert_eq!(fks[0].primary_keys, ["id"]);
    assert_eq!(fks[0].on_delete, DbAction::Cascade);
    assert!(schema.foreign_key_exists("s2_books", "s2_authors").await?);
    assert!(schema.foreign_key_exists_on("s2_books", "author_id").await?);
    assert!(!schema.foreign_key_exists_on("s2_books", "title").await?);

    // the typed forms: a model and typed columns, no strings
    assert_eq!(schema.columns_of::<S2Book>().await?.len(), 6);
    assert_eq!(schema.indexes_of::<S2Book>().await?.len(), 2);
    assert_eq!(schema.foreign_keys_of::<S2Book>().await?.len(), 1);
    assert_eq!(schema.primary_key_of::<S2Book>().await?, ["id"]);
    assert!(schema.table_exists_of::<S2Book>().await?);
    assert!(schema.column_exists_of(S2Book::title).await?);
    assert_eq!(schema.column_of(S2Book::price).await?.unwrap().scale, Some(2));
    assert!(schema.index_exists_of(S2Book::title).await?);
    assert!(!schema.index_exists_of(S2Book::note).await?);
    assert!(schema.foreign_key_exists_of(S2Book::author_id).await?);
    assert!(!schema.foreign_key_exists_of(S2Book::title).await?);
    assert_eq!(schema.check_constraints_of::<S2Book>().await?.len(), 1);

    let checks = schema.check_constraints("s2_books").await?;
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].name.as_deref(), Some("price_positive"));
    assert!(checks[0].expression.contains("price"));
    Ok(())
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE s2_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name varchar(40) NOT NULL DEFAULT 'anon')",
    "CREATE TABLE s2_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, \
     title varchar(255) NOT NULL, price decimal(8,2) NOT NULL DEFAULT 1.5, flag boolean NOT NULL DEFAULT 1, \
     note text, CONSTRAINT price_positive CHECK (price > 0), \
     CONSTRAINT fk_books_authors FOREIGN KEY (\"author_id\") REFERENCES s2_authors(id) ON DELETE CASCADE)",
    "CREATE INDEX s2_books_author_title ON s2_books (author_id, title)",
    "CREATE UNIQUE INDEX s2_books_title ON s2_books (title)",
    "CREATE VIEW s2_view AS SELECT id FROM s2_authors",
];

const POSTGRES_DDL: [&str; 7] = [
    "DROP VIEW IF EXISTS s2_view",
    "DROP TABLE IF EXISTS s2_books",
    "DROP TABLE IF EXISTS s2_authors",
    "CREATE TABLE s2_authors (id bigserial PRIMARY KEY, name varchar(40) NOT NULL DEFAULT 'anon')",
    "CREATE TABLE s2_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, \
     title varchar(255) NOT NULL, price numeric(8,2) NOT NULL DEFAULT 1.5, flag boolean NOT NULL DEFAULT true, \
     note text, CONSTRAINT price_positive CHECK (price > 0), \
     CONSTRAINT fk_books_authors FOREIGN KEY (author_id) REFERENCES s2_authors(id) ON DELETE CASCADE); \
     CREATE INDEX s2_books_author_title ON s2_books (author_id, title)",
    "CREATE UNIQUE INDEX s2_books_title ON s2_books (title)",
    "CREATE VIEW s2_view AS SELECT id FROM s2_authors",
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    setup(&db, &SQLITE_DDL).await?;
    every_check(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("s2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let ddl: Vec<&str> = POSTGRES_DDL.iter().flat_map(|s| s.split("; ")).collect();
    setup(&db, &ddl).await?;
    every_check(&db).await
}
