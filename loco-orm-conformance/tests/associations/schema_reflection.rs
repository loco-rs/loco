//! `reflection_test.rb`, the schema-reflection rows (D120). `Topic.columns` is
//! `db.schema().columns("topics")`; `column_for_attribute(:x)` is `column("topics", "x")`, which is
//! `None` (not a `NullColumn`) for a name the table lacks. `type_for_attribute` goes through the
//! same column, and loco-orm has no `alias_attribute`, so the `heading` alias asserts (L85, L86) and
//! the identity-type object rows are left out / gaps.
use loco_orm::reflect::Reflect;
use loco_orm_conformance::ar::assoc::s2::{content_columns, rails_type};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, :customers, :companies, :subscribers, :price_estimates`.
const FIXTURES: &[&str] = &["topics", "subscribers"];

#[tokio::test]
async fn reflection__test_read_attribute_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut names: Vec<String> = tx
        .schema()
        .columns("topics")
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"))
        .into_iter()
        .map(|c| c.name)
        .collect();
    names.sort();
    check("L54", &names);
}

#[tokio::test]
async fn reflection__test_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = tx.schema().columns("topics").await.map(|c| c.len());
    check("L61", &n.unwrap_or(0));
}

#[tokio::test]
async fn reflection__test_columns_are_returned_in_the_order_they_were_declared() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let names: Vec<String> = tx
        .schema()
        .columns("topics")
        .await
        .unwrap_or_else(|e| panic!("columns: {e}"))
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L66", &names);
}

#[tokio::test]
async fn reflection__test_content_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut names = content_columns(&tx, "topics").await;
    check("L72", &names.len());
    names.sort();
    check("L73", &names);
}

#[tokio::test]
async fn reflection__test_column_string_type_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = tx
        .schema()
        .column("topics", "title")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    let ty = || title.as_ref().map(|c| Sym::new(rails_type(c.ty)));
    // `column_for_attribute` and `type_for_attribute` (string / symbol) are one reflected column.
    check("L81", &ty());
    check("L82", &ty());
    check("L83", &ty());
    check("L84", &ty());
    // L85 / L86: `type_for_attribute("heading")`, an `alias_attribute`: not expressible.
    check("L87", &title.and_then(|c| c.limit));
}

#[tokio::test]
async fn reflection__test_column_null_not_null() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let null = |name: &'static str| {
        let tx = &tx;
        async move {
            tx.schema()
                .column("subscribers", name)
                .await
                .unwrap_or_else(|e| panic!("column: {e}"))
                .map(|c| c.null)
        }
    };
    check("L92", &null("name").await);
    check("L93", &null("nick").await);
}

#[tokio::test]
async fn reflection__test_integer_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = tx
        .schema()
        .column("topics", "id")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"));
    let ty = || id.as_ref().map(|c| Sym::new(rails_type(c.ty)));
    check("L101", &ty());
    check("L102", &ty());
    check("L103", &ty());
    check("L104", &ty());
}

#[tokio::test]
async fn reflection__test_non_existent_columns_return_null_object() {
    if known_gap(Dialect::Sqlite, "null-column-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "null-column-object") {
        return;
    }
}

#[tokio::test]
async fn reflection__test_non_existent_types_are_identity_types() {
    if known_gap(Dialect::Sqlite, "null-column-object") {
        return;
    }
    if known_gap(Dialect::Postgres, "null-column-object") {
        return;
    }
}

#[tokio::test]
async fn reflection__test_content_columns_excludes_all_composite_primary_key_components() {
    // The generated schema keys `cpk_books` by `id`, so the table is built with Rails' key.
    let mut m = loco_orm_conformance::mig::Mig::new().await;
    m.apply(|s| {
        s.create_table("cpk_books", |t| {
            t.integer("author_id");
            t.integer("id");
            t.string("title").null();
            t.integer("revision").null();
            t.primary_key(["author_id", "id"]);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    check("L77", &content_columns(m.db(), "cpk_books").await);
}
