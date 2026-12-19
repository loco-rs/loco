//! `adapters/sqlite3/sqlite3_adapter_test.rb`: the rows the trace recorded (D2211). Rails runs them on SQLite only; on
//! PostgreSQL the port stops at `rails_skipped`. The table `ex` is Rails' `with_example_table`.
use loco_orm::raw::{self, Cast};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

/// `with_example_table(definition)`: `CREATE TABLE ex(<definition>)`.
async fn ex(m: &Mig, definition: &str) {
    raw::execute(&format!("CREATE TABLE ex ({definition})"))
        .run()
        .on(m.db())
        .await
        .unwrap();
}

const EX: &str = "id integer PRIMARY KEY AUTOINCREMENT, number integer";

fn int(c: &Cast) -> i64 {
    match c {
        Cast::Int(n) => *n,
        other => panic!("not an integer: {other:?}"),
    }
}

/// `exec_insert("insert into ex (number) VALUES (?)", vals)`, then `exec_query` it back.
async fn insert_and_read(m: &Mig, insert: &str, select: &str) -> (i64, i64) {
    raw::insert(insert)
        .bind(10_i64)
        .run()
        .on(m.db())
        .await
        .unwrap();
    let r = raw::exec_query(select)
        .bind(10_i64)
        .run()
        .on(m.db())
        .await
        .unwrap();
    (i64::try_from(r.len()).unwrap(), int(&r.rows()[0][0]))
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let (n, number) = insert_and_read(
        &m,
        "insert into ex (number) VALUES (?)",
        "select number from ex where number = ?",
    )
    .await;
    check("L104", &n);
    check("L105", &number);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_with_quote() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let (n, number) = insert_and_read(
        &m,
        "insert into \"ex\" (number) VALUES (?)",
        "select number from \"ex\" where number = ?",
    )
    .await;
    check("L117", &n);
    check("L118", &number);
}

fn strings(c: &[String]) -> Vec<String> {
    c.to_vec()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_no_binds() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, "id int, data string").await;
    let r = raw::exec_query("SELECT id, data FROM ex")
        .run()
        .on(m.db())
        .await
        .unwrap();
    check("L432", &i64::try_from(r.len()).unwrap());
    check("L433", &i64::try_from(r.columns().len()).unwrap());
    check("L434", &strings(r.columns()));
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex")
        .run()
        .on(m.db())
        .await
        .unwrap();
    check("L438", &i64::try_from(r.len()).unwrap());
    check("L439", &i64::try_from(r.columns().len()).unwrap());
    check("L441", &pairs(&r));
}

/// `result.rows` of `[id, data]` rows.
fn pairs(r: &loco_orm::raw::ResultSet) -> Vec<(i64, String)> {
    r.rows()
        .iter()
        .map(|row| match (&row[0], &row[1]) {
            (Cast::Int(i), Cast::Text(t)) => (i.to_owned(), t.clone()),
            other => panic!("unexpected row {other:?}"),
        })
        .collect()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_query_with_binds() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, "id int, data string").await;
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex WHERE id = ?")
        .bind(1_i64)
        .run()
        .on(m.db())
        .await
        .unwrap();
    check("L451", &i64::try_from(r.len()).unwrap());
    check("L452", &i64::try_from(r.columns().len()).unwrap());
    check("L454", &pairs(&r));
}

/// `QueryAttribute.new("id", "1-fuu", Type::Integer.new)` binds 1: the integer cast reads the leading digits.
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_query_typecasts_bind_vals() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, "id int, data string").await;
    raw::exec_query("INSERT INTO ex (id, data) VALUES (1, 'foo')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let id = loco_orm::types::Attr::<loco_orm::types::IntegerAttr<i64>>::cast("1-fuu")
        .unwrap()
        .unwrap();
    let r = raw::exec_query("SELECT id, data FROM ex WHERE id = ?")
        .bind(id.0)
        .run()
        .on(m.db())
        .await
        .unwrap();
    check("L465", &i64::try_from(r.len()).unwrap());
    check("L466", &i64::try_from(r.columns().len()).unwrap());
    check("L468", &pairs(&r));
}

#[loco_orm::model(table_name = "dual_encodings")]
pub struct DualEncoding {
    pub id: loco_orm::Id<DualEncoding>,
    pub name: Option<String>,
    pub data: Option<Vec<u8>>,
}

/// A lone `0x80` byte in a binary column survives (quoted as a blob, not as text).
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_quote_binary_column_escapes_it() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    raw::execute("CREATE TABLE IF NOT EXISTS dual_encodings (id integer PRIMARY KEY AUTOINCREMENT, name varchar(255), data binary)")
        .run().on(m.db())
        .await
        .unwrap();
    let row = DualEncoding::new()
        .set(DualEncoding::name, "いただきます！")
        .set(DualEncoding::data, vec![0x80_u8])
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L483", &row.data.unwrap());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_execute() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    raw::execute("INSERT INTO ex (number) VALUES (10)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let r = raw::select_all("SELECT * FROM ex")
        .run()
        .on(m.db())
        .await
        .unwrap();
    check("L500", &i64::try_from(r.len()).unwrap());
    let record = r.first().unwrap();
    check("L503", &int(record.get("number").unwrap()));
    check("L504", &int(record.get("id").unwrap()));
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_with_returning_disabled() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let id = raw::insert("insert into ex (number) VALUES ('foo')")
        .read_back("ex", "id")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let _max = raw::query::<(i64,)>("select max(id) from ex")
        .one()
        .on(m.db())
        .await
        .unwrap()
        .0;
    check("L541", &id.unwrap_or_default());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_exec_insert_default_values_with_returning_disabled(
) {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let id = raw::insert("insert into ex DEFAULT VALUES")
        .read_back("ex", "id")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let _max = raw::query::<(i64,)>("select max(id) from ex")
        .one()
        .on(m.db())
        .await
        .unwrap()
        .0;
    check("L556", &id.unwrap_or_default());
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_select_rows() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    for i in 0..2_i64 {
        raw::insert("INSERT INTO ex (number) VALUES (?)")
            .bind(i)
            .run()
            .on(m.db())
            .await
            .unwrap();
    }
    let rows = raw::select_all("select number, id from ex")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let rows: Vec<(i64, i64)> = rows
        .rows()
        .iter()
        .map(|r| (int(&r[0]), int(&r[1])))
        .collect();
    check("L567", &rows);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_transaction() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let tx = m.db().begin().await.unwrap();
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
    check("L588", &n);
    tx.rollback().await.unwrap();
    let n = raw::query::<(i64,)>("select count(*) from ex")
        .one()
        .on(m.db())
        .await
        .unwrap()
        .0;
    check("L590", &n);
}

// ---- DDL: add_column / remove_column / change_table / primary keys ----------------------------------------------

use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_holds;

async fn col(m: &Mig, table: &str, name: &str) -> loco_orm::migrate::reflect::DbColumn {
    m.db()
        .schema()
        .columns(table)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == name)
        .unwrap()
}

async fn count(m: &Mig, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .one()
        .on(m.db())
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_add_column_with_not_null() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("ex", |t| {
            t.id();
            t.integer("number");
        });
    })
    .await
    .unwrap();
    let added = m
        .apply(|s| {
            s.add_column("ex", "name", |c| {
                c.string();
            });
        })
        .await;
    check_holds("L652", added.is_ok());
    check("L654", &col(&m, "ex", "name").await.null);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_copy_table_with_existing_records_have_custom_primary_key(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcode_custom_pks", |t| {
            t.string("code").limit(42).primary_key();
            t.text("other_attr").null();
        });
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO barcode_custom_pks (code, other_attr) VALUES ('214fe0c2-dd47-46df-b53b-66090b3c1d40', 'xxx')")
        .run().on(m.db())
        .await
        .unwrap();
    m.apply(|s| s.remove_column("barcode_custom_pks", "other_attr"))
        .await
        .unwrap();
    let first = raw::query::<(String,)>("SELECT code FROM barcode_custom_pks")
        .first()
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L845", &first.0);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_copy_table_with_composite_primary_keys() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcode_cpks", |t| {
            t.string("region");
            t.string("code");
            t.text("other_attr");
            t.primary_key(["region", "code"]);
        });
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO barcode_cpks (region, code, other_attr) VALUES ('US', '214fe0c2-dd47-46df-b53b-66090b3c1d40', 'xxx')")
        .run().on(m.db())
        .await
        .unwrap();
    m.apply(|s| s.remove_column("barcode_cpks", "other_attr"))
        .await
        .unwrap();
    check(
        "L867",
        &m.db().schema().primary_key("barcode_cpks").await.unwrap(),
    );
    let row = raw::query::<(String, String)>("SELECT region, code FROM barcode_cpks")
        .one()
        .on(m.db())
        .await
        .unwrap();
    check("L870", &row.0);
    check("L871", &row.1);
}

/// `assert_equal "id", connection.primary_key("barcodes")`, `:string`, `not null`.
async fn string_pk(m: &Mig, key_key: &str, type_key: &str, null_key: &str) {
    let keys = m.db().schema().primary_key("barcodes").await.unwrap();
    check(key_key, &keys.first().cloned().unwrap_or_default());
    let c = col(m, "barcodes", "id").await;
    let ty = match c.ty {
        loco_orm::migrate::reflect::DbColumnType::Varchar => "string",
        other => panic!("not a string column: {other:?}"),
    };
    check(type_key, &Sym::new(ty));
    check(null_key, &c.null);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_custom_primary_key_in_create_table() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcodes", |t| {
            t.string("id").primary_key();
        });
    })
    .await
    .unwrap();
    string_pk(&m, "L882", "L886", "L887").await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_custom_primary_key_in_change_table() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcodes", |t| {
            t.integer("dummy").null();
        });
    })
    .await
    .unwrap();
    m.apply(|s| {
        s.change_table("barcodes", |t| {
            t.string("id").primary_key();
        });
    })
    .await
    .unwrap();
    string_pk(&m, "L901", "L905", "L906").await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_add_column_with_custom_primary_key() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("barcodes", |t| {
            t.integer("dummy").null();
        });
    })
    .await
    .unwrap();
    m.apply(|s| {
        s.add_column("barcodes", "id", |c| {
            c.string().primary_key();
        });
    })
    .await
    .unwrap();
    string_pk(&m, "L918", "L922", "L923").await;
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_remove_column_preserves_index_options() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table_force("barcodes", |t| {
            t.string("code").null();
            t.string("region").null();
            t.boolean("bool_attr").null();
            t.index("code").unique().name("unique");
            t.index("code").where_("bool_attr").name("partial");
            t.index("code").desc("code").name("ordered");
        });
    })
    .await
    .unwrap();
    m.apply(|s| s.remove_column("barcodes", "region"))
        .await
        .unwrap();
    let indexes = m.db().schema().indexes("barcodes").await.unwrap();
    let find = |n: &str| indexes.iter().find(|i| i.name == n).unwrap();
    check(
        "L944",
        &find("partial").where_clause.clone().unwrap_or_default(),
    );
    check("L947", &find("unique").unique);
    check(
        "L950",
        &Sym::new(if find("ordered").desc == ["code"] {
            "desc"
        } else {
            "asc"
        }),
    );
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_auto_increment_preserved_on_table_changes() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    async fn pk_sql(m: &Mig) -> (bool, bool) {
        let auto = col(m, "barcodes", "id").await.auto_increment;
        let sql =
            raw::query::<(String,)>("SELECT sql FROM sqlite_master WHERE tbl_name='barcodes'")
                .first()
                .on(m.db())
                .await
                .unwrap()
                .unwrap()
                .0;
        (auto, sql.contains("PRIMARY KEY AUTOINCREMENT"))
    }
    m.apply(|s| {
        s.create_table_force("barcodes", |t| {
            t.id();
            t.string("code");
        });
    })
    .await
    .unwrap();
    let (auto, sql) = pk_sql(&m).await;
    check("L964", &auto);
    check("L965", &sql);
    m.apply(|s| {
        s.change_column("barcodes", "code", |c| {
            c.integer();
        });
    })
    .await
    .unwrap();
    let (auto, sql) = pk_sql(&m).await;
    check("L972", &auto);
    check("L973", &sql);
}

fn cascade(s: &mut loco_orm::migrate::Schema, table: &str, column: &str, ref_table: &str) {
    s.add_foreign_key(table, ref_table)
        .column(column)
        .on_delete(loco_orm::migrate::OnDelete::Cascade);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_fk_preserves_rows_when_referenced_table_altered(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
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
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO authors (id, name) VALUES (1, 'Douglas Adams')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO books (id, title, author_id) VALUES (42, 'The Hitchhiker''s Guide', 1), (43, 'Restaurant at the End', 1)")
        .run().on(m.db())
        .await
        .unwrap();
    check("L1189", &count(&m, "books").await);
    m.apply(|s| {
        s.add_column("authors", "email", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap();
    check("L1196", &count(&m, "books").await);
    check("L1197", &count(&m, "authors").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_fk_preserves_rows_when_adding_fk_to_referenced_table(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("groups", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("users", |t| {
            t.id();
            t.string("username");
        });
        s.create_table("reports", |t| {
            t.id();
            t.bigint("group_id");
            t.string("title");
        });
        cascade(s, "reports", "group_id", "groups");
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO groups (id, name) VALUES (1, 'Admin Group')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO users (id, username) VALUES (1, 'alice')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute(
        "INSERT INTO reports (id, title, group_id) VALUES (1, 'Report A', 1), (2, 'Report B', 1)",
    )
    .run()
    .on(m.db())
    .await
    .unwrap();
    check("L1225", &count(&m, "reports").await);
    m.apply(|s| {
        s.add_column("groups", "owner_id", |c| {
            c.bigint().null();
        });
        s.add_foreign_key("groups", "users").column("owner_id");
    })
    .await
    .unwrap();
    check("L1233", &count(&m, "reports").await);
    check("L1234", &count(&m, "groups").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_alter_table_with_multiple_cascade_fks_preserves_all_data(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("authors", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("books", |t| {
            t.id();
            t.string("title");
            t.bigint("author_id");
        });
        s.create_table("articles", |t| {
            t.id();
            t.string("headline");
            t.bigint("author_id");
        });
        cascade(s, "books", "author_id", "authors");
        cascade(s, "articles", "author_id", "authors");
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO authors (id, name) VALUES (1, 'Douglas Adams')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO books (id, title, author_id) VALUES (1, 'HHGTTG', 1)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO articles (id, headline, author_id) VALUES (1, 'Towel Day', 1)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    m.apply(|s| {
        s.add_column("authors", "bio", |c| {
            c.text().null();
        });
    })
    .await
    .unwrap();
    check("L1267", &count(&m, "books").await);
    check("L1268", &count(&m, "articles").await);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_rename_table_with_cascade_fk_preserves_referencing_data(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("authors", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("books", |t| {
            t.id();
            t.string("title");
            t.bigint("author_id");
        });
        cascade(s, "books", "author_id", "authors");
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO authors (id, name) VALUES (1, 'Douglas Adams')")
        .run()
        .on(m.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO books (id, title, author_id) VALUES (1, 'HHGTTG', 1)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    m.apply(|s| s.rename_table("authors", "writers"))
        .await
        .unwrap();
    check("L1292", &count(&m, "books").await);
}

/// `insert(sql, nil, nil, "vuvuzela")` answers the id the caller chose, whatever its type.
#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_insert_id_value_returned() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let id = raw::insert("INSERT INTO ex (number) VALUES (10)")
        .id_value_of("vuvuzela")
        .run_value()
        .on(m.db())
        .await
        .unwrap();
    check("L527", &id.unwrap());
}

/// Rails' `assert_logged`: `[sql, name, binds]` of every statement `f` sent.
async fn logged(
    db: &loco_orm::Db,
    f: impl std::future::Future<Output = ()>,
) -> Vec<(String, String, Vec<String>)> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    db.on_statement(move |e| {
        log.lock().unwrap().push((
            e.sql().to_owned(),
            e.name().unwrap_or_default(),
            e.binds().iter().map(|b| format!("{b:?}")).collect(),
        ));
    });
    f.await;

    seen.lock().unwrap().clone()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_select_rows_logged() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let log = logged(m.db(), async {
        raw::select_all("select * from ex")
            .named("foo")
            .run()
            .on(m.db())
            .await
            .unwrap();
    })
    .await;
    check("L572", &log);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_insert_logged() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let log = logged(m.db(), async {
        raw::insert("INSERT INTO ex (number) VALUES (10)")
            .named("foo")
            .returning_primary_key()
            .run()
            .on(m.db())
            .await
            .unwrap();
    })
    .await;
    check("L509", &log);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_tables_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    let log = logged(m.db(), async {
        m.db().schema().tables().await.unwrap();
    })
    .await;
    check("L608", &log);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_table_exists_logs_name() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let mut exists = false;
    let log = logged(m.db(), async {
        exists = m.db().schema().table_exists("ex").await.unwrap();
    })
    .await;
    check("L614", &exists);
    check("L614", &log);
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_indexes_logs() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, EX).await;
    let log = logged(m.db(), async {
        m.db().schema().indexes("ex").await.unwrap();
    })
    .await;
    check("L659", &log);
}

/// A column read back from the database, spelled as the recorded `SQLite3::Column` (`__column` with its parts).
fn column_value(c: &loco_orm::reflect::DbColumn) -> serde_json::Value {
    use loco_orm::reflect::DbColumnType as T;
    let ty = match c.ty {
        T::Integer => "integer",
        T::Varchar => "string",
        _ => "other",
    };
    serde_json::json!({
        "__column": "ActiveRecord::ConnectionAdapters::SQLite3::Column",
        "parts": {
            "name": c.name,
            "sql_type": c.sql_type.to_lowercase(),
            "type": ty,
            "null": c.null,
            "default": serde_json::Value::Null,
            "default_function": serde_json::Value::Null,
            "comment": c.comment,
            "collation": c.collation,
            "limit": c.limit,
            "precision": c.precision,
            "scale": c.scale,
            "auto_increment": serde_json::Value::Null,
            "rowid": c.identity,
            "generated_type": c.generated.as_ref().map(|_| if c.generated_virtual { "virtual" } else { "stored" }),
            "virtual": c.generated_virtual,
        }
    })
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_rowid_changes_column_equality() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(&m, "id integer PRIMARY KEY AUTOINCREMENT").await;
    let rowid = m.db().schema().columns("ex").await.unwrap().remove(0);
    raw::execute("CREATE TABLE plain (id integer)")
        .run()
        .on(m.db())
        .await
        .unwrap();
    let regular = m.db().schema().columns("plain").await.unwrap().remove(0);
    // `refute_equal`: the columns differ in `rowid`; an equal pair reads as no column at all.
    let differ = column_value(&rowid) != column_value(&regular);
    let second = if differ {
        column_value(&regular)
    } else {
        serde_json::Value::Null
    };
    check("L1158", &second);
}

async fn named_column(m: &Mig, table: &str) -> loco_orm::reflect::DbColumn {
    m.db()
        .schema()
        .columns(table)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.name == "name")
        .unwrap()
}

#[tokio::test]
async fn adapters__sqlite3__sqlite3_adapter__test_generated_type_changes_column_equality() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    ex(
        &m,
        "base varchar, name varchar GENERATED ALWAYS AS (base) STORED",
    )
    .await;
    raw::execute(
        "CREATE TABLE ex2 (base varchar, name varchar GENERATED ALWAYS AS (base) VIRTUAL)",
    )
    .run()
    .on(m.db())
    .await
    .unwrap();
    let stored = named_column(&m, "ex").await;
    let virt = named_column(&m, "ex2").await;
    let differ = column_value(&stored) != column_value(&virt);
    let second = if differ {
        column_value(&virt)
    } else {
        serde_json::Value::Null
    };
    check("L1168", &second);
}
