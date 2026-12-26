//! `view_test.rb`.
//!
//! A Rails model over a view is an ordinary model whose primary key is looked up
//! (and is absent for a view). loco-orm says it in the type: `#[model(view)]` is
//! read-only and keyed only by an explicit `#[primary_key]` (`self.primary_key = "id"`),
//! so `does_not_assume_id_column_as_primary_key` and `does_not_have_a_primary_key`
//! read the key flags of the generated columns. `UpdateableViewTest` writes through
//! a PostgreSQL updatable view, which to loco-orm is a table: a plain
//! `#[model(table_name = "printed_books")]`.
use loco_orm::raw;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::oracle::{use_class, Dialect};
use loco_orm_conformance::prelude::*;

/// `ViewBehavior::Ebook`: `self.primary_key = "id"`.
#[model(view, table_name = "ebooks'")]
pub struct Ebook {
    #[primary_key]
    pub id: i32,
    pub name: Option<String>,
    pub cover: Option<String>,
    pub status: Option<i32>,
}

/// The anonymous model of `test_does_not_assume_id_column_as_primary_key`.
#[model(view, table_name = "ebooks'")]
pub struct EbookRow {
    pub id: i32,
    pub name: Option<String>,
    pub cover: Option<String>,
    pub status: Option<i32>,
}

/// `ViewWithoutPrimaryKeyTest::Paperback`.
#[model(view, table_name = "paperbacks")]
pub struct Paperback {
    pub name: Option<String>,
    pub status: Option<i32>,
}

/// `UpdateableViewTest::PrintedBook`: an updatable view, so a writable model.
#[model(table_name = "printed_books")]
pub struct PrintedBook {
    pub id: i32,
    pub name: Option<String>,
    pub status: Option<i32>,
    pub format: Option<String>,
}

const EBOOKS: &str = "CREATE VIEW \"ebooks'\" AS \
                      SELECT id, name, cover, status FROM books WHERE format = 'ebook'";
const PAPERBACKS: &str = "CREATE VIEW paperbacks AS \
                          SELECT name, status FROM books WHERE format = 'paperback'";
const PRINTED_BOOKS: &str = "CREATE VIEW printed_books AS \
                             SELECT id, name, status, format FROM books WHERE format = 'paperback'";

/// `ViewBehavior` runs for a plain view and, on PostgreSQL, again for a materialized one
/// (`MaterializedViewTest`). Each kind: the statement that creates the view.
fn ebook_views() -> Vec<String> {
    let mut kinds = vec![EBOOKS.to_owned()];
    if Dialect::current() == Dialect::Postgres {
        kinds.push(EBOOKS.replace("CREATE VIEW", "CREATE MATERIALIZED VIEW"));
    }
    kinds
}

/// Create the view of one kind in its own transaction, and read that kind's recorded answers.
async fn ebooks<'c>(cx: &'c Cx, sql: &str) -> loco_orm::Transaction<'c> {
    if sql.contains("MATERIALIZED") {
        use_class("MaterializedViewTest");
    }
    let tx = cx.tx().await;
    view(&tx, sql).await;
    tx
}

async fn view(db: &loco_orm::Transaction<'_>, sql: &str) {
    raw::execute(sql)
        .run()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("CREATE VIEW: {e}"));
}

/// The name of the column marked as the model's key, as `Model.primary_key`.
fn primary_key<M: Model>() -> Option<&'static str> {
    M::COLUMNS.iter().find(|c| c.primary_key).map(|c| c.name)
}

/// `record.attributes`.
fn attributes<M: Model>(m: &M) -> serde_json::Value {
    loco_orm_conformance::ser::record(m)["attributes"].clone()
}

#[tokio::test]
async fn view__test_reading() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let books = Ebook::all()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("Ebook.all: {e}"));
        check("L35", &books.iter().map(|b| b.id).collect::<Vec<_>>());
        check(
            "L36",
            &books.iter().map(|b| b.name.clone()).collect::<Vec<_>>(),
        );
    }
}

#[tokio::test]
async fn view__test_attributes() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let first = Ebook::query()
            .first()
            .on(&tx)
            .await
            .required()
            .unwrap_or_else(|e| panic!("Ebook.first: {e}"));
        check("L66", &attributes(&first));
    }
}

#[tokio::test]
async fn view__test_does_not_assume_id_column_as_primary_key() {
    let _cx = Cx::new(&["books"]).await;
    check("L74", &primary_key::<EbookRow>());
}

#[tokio::test]
async fn view__test_reading_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    let books = Paperback::all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("Paperback.all: {e}"));
    let names: Vec<_> = books.into_iter().map(|b| b.name).collect();
    check("L119", &names);
}

#[tokio::test]
async fn view__test_attributes_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    // `take`: `first` on a model without a key adds no order.
    let taken = Paperback::query()
        .take()
        .on(&tx)
        .await
        .required()
        .unwrap_or_else(|e| panic!("Paperback.take: {e}"));
    check("L142", &attributes(&taken));
}

#[tokio::test]
async fn view__test_does_not_have_a_primary_key() {
    let _cx = Cx::new(&["books"]).await;
    check("L147", &primary_key::<Paperback>());
}

#[tokio::test]
async fn view__test_insert_record_populates_primary_key() {
    // PostgreSQL only: SQLite views cannot be written.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PRINTED_BOOKS).await;
    let book = PrintedBook::new()
        .set(PrintedBook::name, "Rails in Action")
        .set(PrintedBook::status, 0)
        .set(PrintedBook::format, "paperback")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("PrintedBook.create!: {e}"));
    check("L195", &book.id);
    check("L196", &(book.id > 0));
}

#[tokio::test]
async fn view__test_update_record_to_fail_view_conditions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PRINTED_BOOKS).await;
    let book = PrintedBook::query()
        .first()
        .on(&tx)
        .await
        .required()
        .unwrap_or_else(|e| panic!("PrintedBook.first: {e}"));
    let book = book
        .change()
        .set(PrintedBook::format, "ebook")
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("save!: {e}"));
    check_err("L204", &book.reload().on(&tx).await);
}

// ---- reflection rows (D120): `db.schema()` over a view ---------------------------------

use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::s2::rails_type;
use loco_orm_conformance::mig::Sym;

async fn column_types(db: &loco_orm::Transaction<'_>, view: &str) -> Vec<(String, Sym)> {
    db.schema()
        .columns(view)
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"))
        .into_iter()
        .map(|c| (c.name, Sym::new(rails_type(c.ty))))
        .collect()
}

#[tokio::test]
async fn view__test_views() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let views = tx
            .schema()
            .views()
            .await
            .unwrap_or_else(|e| panic!("views: {e}"));
        check("L40", &views);
    }
}

#[tokio::test]
async fn view__test_view_exists() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let exists = tx.schema().view_exists("ebooks'").await.unwrap_or(false);
        check("L45", &exists);
    }
}

#[tokio::test]
async fn view__test_table_exists() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let exists = tx.schema().table_exists("ebooks'").await.unwrap_or(true);
        check("L50", &exists);
    }
}

#[tokio::test]
async fn view__test_views_ara_valid_data_sources() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        let exists = tx
            .schema()
            .data_source_exists("ebooks'")
            .await
            .unwrap_or(false);
        check("L55", &exists);
    }
}

#[tokio::test]
async fn view__test_column_definitions() {
    let cx = Cx::new(&["books"]).await;
    for sql in ebook_views() {
        let tx = ebooks(&cx, &sql).await;
        check("L59", &column_types(&tx, "ebooks'").await);
    }
}

#[tokio::test]
async fn view__test_views_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    let views = tx
        .schema()
        .views()
        .await
        .unwrap_or_else(|e| panic!("views: {e}"));
    check("L123", &views);
}

#[tokio::test]
async fn view__test_view_exists_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    let exists = tx.schema().view_exists("paperbacks").await.unwrap_or(false);
    check("L128", &exists);
}

#[tokio::test]
async fn view__test_table_exists_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    let exists = tx.schema().table_exists("paperbacks").await.unwrap_or(true);
    check("L133", &exists);
}

#[tokio::test]
async fn view__test_column_definitions_2() {
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PAPERBACKS).await;
    check("L137", &column_types(&tx, "paperbacks").await);
}

// ---- the schema dump skips a view (D229) ------------------------------------------------

/// `dump_table_schema view`, with `books` and the view in a scratch database.
async fn dump_view(sql: &str, view: &str) -> (loco_orm_conformance::mig::Mig, String) {
    let mut m = loco_orm_conformance::mig::Mig::new().await;
    m.apply(|s| {
        s.create_table("books", |t| {
            t.id();
            t.string("name").null();
            t.string("cover").null();
            t.integer("status").null();
            t.string("format").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("books: {e}"));
    m.execute(sql)
        .await
        .unwrap_or_else(|e| panic!("CREATE VIEW: {e}"));
    let dump = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[view]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    // The scratch database (and the oracle session) lives until the checks are made.
    (m, dump)
}

#[tokio::test]
async fn view__test_does_not_dump_view_as_table() {
    // One database holds a view of either kind in turn.
    for sql in ebook_views() {
        let (_m, schema) = dump_view(&sql, "ebooks'").await;
        if sql.contains("MATERIALIZED") {
            use_class("MaterializedViewTest");
        }
        check_match("L79", &schema, r#"create_table\("ebooks'""#);
    }
}

#[tokio::test]
async fn view__test_does_not_dump_view_as_table_2() {
    let (_m, schema) = dump_view(PAPERBACKS, "paperbacks").await;
    check_match("L152", &schema, r#"create_table\("paperbacks""#);
}

#[tokio::test]
async fn view__test_update_record() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PRINTED_BOOKS).await;
    let book = PrintedBook::query()
        .first()
        .on(&tx)
        .await
        .required()
        .unwrap_or_else(|e| panic!("PrintedBook.first: {e}"));
    let book = book
        .change()
        .set(PrintedBook::name, "AWDwR")
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("save!: {e}"));
    let book = book
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L183", &book.name);
}

#[tokio::test]
async fn view__test_insert_record() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    view(&tx, PRINTED_BOOKS).await;
    PrintedBook::new()
        .set(PrintedBook::name, "Rails in Action")
        .set(PrintedBook::status, 0)
        .set(PrintedBook::format, "paperback")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("PrintedBook.create!: {e}"));
    let last = PrintedBook::query()
        .last()
        .on(&tx)
        .await
        .required()
        .unwrap_or_else(|e| panic!("PrintedBook.last: {e}"));
    check("L190", &last.name);
}
