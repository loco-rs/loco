//! Rails `adapters/sqlite3/sqlite3_adapter_test.rb`, the 24 `deferred(oracle-trace)` rows (D1175-D1178).
//! One function per manifest id. The oracle has no trace for them, so none is flipped (D960).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

#[allow(unused_imports)]
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw::{self, Cast};
use loco_orm::types::{Attr, IntegerAttr};
use loco_orm::{Db, Error};

use super::common;
use common::UpOnly;

async fn mem() -> Db {
    common::sqlite().await
}

async fn ex(db: &Db, definition: &str) {
    raw::execute(&format!("CREATE TABLE ex ({definition})"))
        .run()
        .on(db)
        .await
        .unwrap();
}

const EX: &str = "id integer PRIMARY KEY AUTOINCREMENT, number integer";

type Step = fn(&mut loco_orm::migrate::Schema);

/// Migrations 1..n. A SQLite rebuild reads the catalog the earlier migrations recorded
/// (SPEC 10.6, D72.5), where Rails reflects the live table, so a table that a rebuild
/// changes is created by an earlier step and not by raw SQL.
struct Steps(Vec<Step>);

impl Steps {
    async fn up_to(&self, db: &Db, n: usize) {
        let mut m = Migrations::new();
        for (i, f) in self.0.iter().take(n).enumerate() {
            m = m.add(i64::try_from(i).unwrap() + 1, "m", UpOnly(*f));
        }
        Migrator::new(db, m).up().await.unwrap();
    }
}

async fn count(db: &Db, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

// ---- exec_insert / exec_query -------------------------------------------------------------

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert() {
    let db = mem().await;
    ex(&db, EX).await;
    raw::insert("insert into ex (number) VALUES (?)")
        .bind(10_i64)
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::exec_query("select number from ex where number = ?")
        .bind(10_i64)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r.rows()[0][0], Cast::Int(10));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_with_quote() {
    let db = mem().await;
    ex(&db, EX).await;
    raw::insert("insert into \"ex\" (number) VALUES (?)")
        .bind(10_i64)
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::exec_query("select number from \"ex\" where number = ?")
        .bind(10_i64)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r.rows()[0][0], Cast::Int(10));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_no_binds() {
    let db = mem().await;
    ex(&db, "id int, data string").await;
    let r = raw::exec_query("SELECT id, data FROM ex")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 0);
    assert_eq!(r.columns(), ["id", "data"]);
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r.columns().len(), 2);
    assert_eq!(r.rows(), [vec![Cast::Int(1), Cast::Text("foo".into())]]);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_query_with_binds() {
    let db = mem().await;
    ex(&db, "id int, data string").await;
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex WHERE id = ?")
        .bind(1_i64)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r.columns().len(), 2);
    assert_eq!(r.rows(), [vec![Cast::Int(1), Cast::Text("foo".into())]]);
}

/// `QueryAttribute.new("id", "1-fuu", Type::Integer.new)` binds 1: the integer cast reads the
/// leading digits.
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_query_typecasts_bind_vals() {
    let db = mem().await;
    ex(&db, "id int, data string").await;
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let id = Attr::<IntegerAttr<i64>>::cast("1-fuu").unwrap().unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex WHERE id = ?")
        .bind(id.0)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r.columns().len(), 2);
    assert_eq!(r.rows(), [vec![Cast::Int(1), Cast::Text("foo".into())]]);
}

#[model(table_name = "dual_encodings")]
pub struct DualEncoding {
    pub id: Id<DualEncoding>,
    pub name: Option<String>,
    pub data: Option<Vec<u8>>,
}

/// A lone `0x80` byte in a binary column survives (quoted as a blob, not as text).
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_quote_binary_column_escapes_it() {
    let db = mem().await;
    raw::execute("CREATE TABLE IF NOT EXISTS dual_encodings (id integer PRIMARY KEY AUTOINCREMENT, name varchar(255), data binary)")
        .run().on(&db).await.unwrap();
    let row = DualEncoding::new()
        .set(DualEncoding::name, "いただきます！")
        .set(DualEncoding::data, vec![0x80_u8])
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(row.data, Some(vec![0x80_u8]));
    assert_eq!(
        DualEncoding::find(row.id).on(&db).await.unwrap().data,
        Some(vec![0x80_u8])
    );
}

// ---- execute / insert / select_rows / transaction -----------------------------------------

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_execute() {
    let db = mem().await;
    ex(&db, EX).await;
    raw::execute("INSERT INTO ex (number) VALUES (10)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::select_all("SELECT * FROM ex")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    let record = r.first().unwrap();
    assert_eq!(record.get("number"), Some(&Cast::Int(10)));
    assert_eq!(record.get("id"), Some(&Cast::Int(1)));
}

/// `insert(sql, nil, nil, idval)` answers the id the caller chose. The id is an `i64` here:
/// a key is typed, so Rails' `"vuvuzela"` becomes a number.
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_insert_id_value_returned() {
    let db = mem().await;
    ex(&db, EX).await;
    let id = raw::insert("INSERT INTO ex (number) VALUES (10)")
        .id_value(77)
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(id, Some(77));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_with_returning_disabled() {
    let db = mem().await;
    ex(&db, EX).await;
    db.transaction(async |tx| -> Result<(), Error> {
        let id = raw::insert("insert into ex (number) VALUES ('foo')")
            .read_back("ex", "id")
            .run()
            .on(tx)
            .await?;
        let max = raw::query::<(i64,)>("select max(id) from ex")
            .one()
            .on(tx)
            .await?
            .0;
        assert_eq!(id, Some(max));
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_default_values_with_returning_disabled(
) {
    let db = mem().await;
    ex(&db, EX).await;
    db.transaction(async |tx| -> Result<(), Error> {
        let id = raw::insert("insert into ex DEFAULT VALUES")
            .read_back("ex", "id")
            .run()
            .on(tx)
            .await?;
        let max = raw::query::<(i64,)>("select max(id) from ex")
            .one()
            .on(tx)
            .await?
            .0;
        assert_eq!(id, Some(max));
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_select_rows() {
    let db = mem().await;
    ex(&db, EX).await;
    for i in 0..2_i64 {
        raw::insert("INSERT INTO ex (number) VALUES (?)")
            .bind(i)
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    let rows = raw::select_all("select number, id from ex")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        rows.rows(),
        [
            vec![Cast::Int(0), Cast::Int(1)],
            vec![Cast::Int(1), Cast::Int(2)]
        ]
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_transaction() {
    let db = mem().await;
    ex(&db, EX).await;
    let tx = db.begin().await.unwrap();
    raw::insert("INSERT INTO ex (number) VALUES (10)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let n = raw::query::<(i64,)>("select count(*) from ex")
        .one()
        .on(&tx)
        .await
        .unwrap()
        .0;
    assert_eq!(n, 1);
    tx.rollback().await.unwrap();
    assert_eq!(count(&db, "ex").await, 0);
}

// ---- DDL: add_column / remove_column / change_table / primary keys ---------------------------

async fn col(db: &Db, table: &str, name: &str) -> loco_orm::migrate::reflect::DbColumn {
    db.schema()
        .columns(table)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_add_column_with_not_null() {
    let db = mem().await;
    Steps(vec![
        |s| {
            s.create_table("ex", |t| {
                t.id();
                t.integer("number");
            });
        },
        |s| {
            s.add_column("ex", "name", |c| {
                c.string();
            });
        },
    ])
    .up_to(&db, 2)
    .await;
    assert!(!col(&db, "ex", "name").await.null);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_copy_table_with_existing_records_have_custom_primary_key(
) {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("barcode_custom_pks", |t| {
                t.string("code").limit(42).primary_key();
                t.text("other_attr").null();
            });
        },
        |s| s.remove_column("barcode_custom_pks", "other_attr"),
    ]);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO barcode_custom_pks (code, other_attr) VALUES ('214fe0c2-dd47-46df-b53b-66090b3c1d40', 'x')")
        .run().on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    let first = raw::query::<(String,)>("SELECT code FROM barcode_custom_pks")
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(first.0, "214fe0c2-dd47-46df-b53b-66090b3c1d40");
    assert_eq!(
        db.schema().primary_key("barcode_custom_pks").await.unwrap(),
        ["code"]
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_copy_table_with_composite_primary_keys() {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("barcodes_composite", |t| {
                t.integer("region");
                t.string("code").limit(42);
                t.text("other_attr").null();
                t.primary_key(["region", "code"]);
            });
        },
        |s| s.remove_column("barcodes_composite", "other_attr"),
    ]);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO barcodes_composite VALUES (1, 'abc', 'x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    assert_eq!(
        db.schema().primary_key("barcodes_composite").await.unwrap(),
        ["region", "code"]
    );
    let row = raw::query::<(i64, String)>("SELECT region, code FROM barcodes_composite")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(row, (1, "abc".to_owned()));
}

async fn assert_string_pk(db: &Db) {
    assert_eq!(db.schema().primary_key("barcodes").await.unwrap(), ["id"]);
    let c = col(db, "barcodes", "id").await;
    assert!(
        matches!(c.ty, loco_orm::migrate::reflect::DbColumnType::Varchar),
        "{:?}",
        c.ty
    );
    assert!(!c.null);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_custom_primary_key_in_create_table() {
    let db = mem().await;
    Steps(vec![|s| {
        s.create_table("barcodes", |t| {
            t.string("id").primary_key();
        });
    }])
    .up_to(&db, 1)
    .await;
    assert_string_pk(&db).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_custom_primary_key_in_change_table() {
    let db = mem().await;
    Steps(vec![
        |s| {
            s.create_table("barcodes", |t| {
                t.integer("dummy").null();
            });
        },
        |s| {
            s.change_table("barcodes", |t| {
                t.string("id").primary_key();
            });
        },
    ])
    .up_to(&db, 2)
    .await;
    assert_string_pk(&db).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_add_column_with_custom_primary_key() {
    let db = mem().await;
    Steps(vec![
        |s| {
            s.create_table("barcodes", |t| {
                t.integer("dummy").null();
            });
        },
        |s| {
            s.add_column("barcodes", "id", |c| {
                c.string().primary_key();
            });
        },
    ])
    .up_to(&db, 2)
    .await;
    assert_string_pk(&db).await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_remove_column_preserves_index_options() {
    let db = mem().await;
    Steps(vec![
        |s| {
            s.create_table_force("barcodes", |t| {
                t.string("code").null();
                t.string("region").null();
                t.boolean("bool_attr").null();
                t.index("code").unique().name("unique");
                t.index("code").where_("bool_attr").name("partial");
                t.index("code").desc("code").name("ordered");
            });
        },
        |s| s.remove_column("barcodes", "region"),
    ])
    .up_to(&db, 2)
    .await;
    let indexes = db.schema().indexes("barcodes").await.unwrap();
    let find = |n: &str| indexes.iter().find(|i| i.name == n).unwrap();
    assert_eq!(find("partial").where_clause.as_deref(), Some("bool_attr"));
    assert!(find("unique").unique);
    assert_eq!(find("ordered").desc, ["code"]);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_auto_increment_preserved_on_table_changes() {
    let db = mem().await;
    async fn check(db: &Db) {
        assert!(col(db, "barcodes", "id").await.auto_increment);
        let sql =
            raw::query::<(String,)>("SELECT sql FROM sqlite_master WHERE tbl_name='barcodes'")
                .first()
                .on(db)
                .await
                .unwrap()
                .unwrap()
                .0;
        assert!(sql.contains("PRIMARY KEY AUTOINCREMENT"), "{sql}");
    }
    let steps = Steps(vec![
        |s| {
            s.create_table_force("barcodes", |t| {
                t.id();
                t.string("code");
            });
        },
        |s| {
            s.change_column("barcodes", "code", |c| {
                c.integer();
            });
        },
    ]);
    steps.up_to(&db, 1).await;
    check(&db).await;
    steps.up_to(&db, 2).await;
    check(&db).await;
}

// ---- foreign keys survive a rebuild of either table (`foreign_keys` is ON) --------------------

fn cascade(s: &mut loco_orm::migrate::Schema, table: &str, column: &str, ref_table: &str) {
    s.add_foreign_key(table, ref_table)
        .column(column)
        .on_delete(loco_orm::migrate::OnDelete::Cascade);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_fk_preserves_rows_when_referenced_table_altered(
) {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("authors", |t| {
                t.id();
                t.string("name");
            });
            s.create_table("books", |t| {
                t.id();
                t.bigint("author_id");
                t.string("title");
            });
            cascade(s, "books", "author_id", "authors");
        },
        |s| {
            s.add_column("authors", "email", |c| {
                c.string().null();
            });
        },
    ]);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO authors (name) VALUES ('a')")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO books (author_id, title) VALUES (1, 'x'), (1, 'y')")
        .run()
        .on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    assert_eq!(count(&db, "books").await, 2);
    assert_eq!(count(&db, "authors").await, 1);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_fk_preserves_rows_when_adding_fk_to_referenced_table(
) {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("users", |t| {
                t.id();
            });
            s.create_table("groups", |t| {
                t.id();
            });
            s.create_table("reports", |t| {
                t.id();
                t.bigint("group_id");
            });
            cascade(s, "reports", "group_id", "groups");
        },
        |s| {
            s.add_column("groups", "owner_id", |c| {
                c.bigint().null();
            });
            s.add_foreign_key("groups", "users").column("owner_id");
        },
    ]);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO groups DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO reports (group_id) VALUES (1), (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    assert_eq!(count(&db, "reports").await, 2);
    assert_eq!(count(&db, "groups").await, 1);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_multiple_cascade_fks_preserves_all_data(
) {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("authors", |t| {
                t.id();
            });
            s.create_table("books", |t| {
                t.id();
                t.bigint("author_id");
            });
            s.create_table("articles", |t| {
                t.id();
                t.bigint("author_id");
            });
            cascade(s, "books", "author_id", "authors");
            cascade(s, "articles", "author_id", "authors");
        },
        |s| {
            s.add_column("authors", "bio", |c| {
                c.text().null();
            });
        },
    ]);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO authors DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO books (author_id) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO articles (author_id) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    assert_eq!(count(&db, "books").await, 1);
    assert_eq!(count(&db, "articles").await, 1);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_rename_table_with_cascade_fk_preserves_referencing_data(
) {
    let db = mem().await;
    let steps = Steps(vec![
        |s| {
            s.create_table("authors", |t| {
                t.id();
            });
            s.create_table("books", |t| {
                t.id();
                t.bigint("author_id");
            });
            cascade(s, "books", "author_id", "authors");
        },
        |s| s.rename_table("authors", "writers"),
    ]);
    // The rows only prove something while the cascade is armed.
    let on = raw::query::<(i64,)>("PRAGMA foreign_keys")
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
    assert_eq!(on, 1);
    steps.up_to(&db, 1).await;
    raw::execute("INSERT INTO authors DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO books (author_id) VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    steps.up_to(&db, 2).await;
    assert_eq!(count(&db, "books").await, 1);
    assert_eq!(count(&db, "writers").await, 1);
}
