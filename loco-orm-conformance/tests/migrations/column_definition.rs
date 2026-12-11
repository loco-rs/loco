//! `column_definition_test.rb`: Rails renders a `ColumnDefinition` with a dummy adapter. loco-orm renders a column only
//! inside `CREATE TABLE`, so each row creates a one-column table, reads the column's fragment out of the statement the
//! migration sent, and unquotes the identifier (Rails' dummy adapter does not quote).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

/// The column definition `CREATE TABLE "t" (<definition>)` carried, with its identifier unquoted.
async fn definition(
    build: impl Fn(&mut loco_orm::migrate::TableBuilder) + Send + Sync + 'static,
) -> (Mig, String) {
    let mut m = Mig::new().await;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    m.db().on_statement(move |e| {
        if e.sql().starts_with("CREATE TABLE \"t\"") {
            log.lock().unwrap().push(e.sql().to_owned());
        }
    });
    m.apply(move |s| {
        s.create_table("t", &build);
    })
    .await
    .unwrap();
    let sql = seen.lock().unwrap().first().cloned().unwrap();
    let open = sql.find('(').unwrap();
    let close = sql.rfind(')').unwrap();
    let def = sql[open + 1..close].trim().replace('"', "");
    (m, def)
}

#[tokio::test]
async fn column_definition__test_should_not_include_default_clause_when_default_is_null() {
    let (_m, def) = definition(|t| {
        t.string("title").limit(20).null();
    })
    .await;
    check("L29", &def);
}

#[tokio::test]
async fn column_definition__test_should_include_default_clause_when_default_is_present() {
    let (_m, def) = definition(|t| {
        t.string("title").limit(20).null().default("Hello");
    })
    .await;
    check("L34", &def);
}

#[tokio::test]
async fn column_definition__test_should_specify_not_null_if_null_option_is_false() {
    let (_m, def) = definition(|t| {
        t.string("title").limit(20).default("Hello");
    })
    .await;
    check("L39", &def);
}
