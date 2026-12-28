//! `relations_test.rb` rows on `eager_load` with an explicit relation (`spec-gap:12.5`, queue 205, D2522).
//!
//! Rails promotes `includes` to a JOIN when a string `order` / `where` names the included table
//! (`eager_loading?`, `references_values`). loco-orm never infers a table from a string: a column outside the query's
//! scope does not compile, and `includes` (preload) and `eager_load` (JOIN) are two calls. The rows are ported on the
//! explicit form: what Rails decides from the string, the caller says, and the SQL Rails sends for it is checked.
//! `EPost` / `EComment` are `posts` / `comments` with every column (`has_one :last_comment, -> { order("id desc") }`).
use loco_orm_conformance::oracle::{check, check_relation_sql};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::Sql;

const FIXTURES: &[&str] = &["posts", "comments", "authors"];

#[model(table_name = "posts")]
#[has_one(last_comment: EComment, foreign_key = post_id, scope = |q| q.order(EComment::id.desc()))]
#[has_many(comments: EComment, foreign_key = post_id)]
pub struct EPost {
    pub id: Id<EPost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[model(table_name = "comments")]
#[belongs_to(post: EPost)]
pub struct EComment {
    pub id: Id<EComment>,
    pub post_id: Id<EPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}

#[tokio::test]
async fn relations__test_to_sql_on_eager_join() {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .eager_load(EPost::last_comment)
        .order(loco_orm::sql::raw_expr::<i64>("comments.id DESC"));
    check_relation_sql("L776#0", &Sql::of(&query, cx.db().dialect()));
    // `capture_sql { relation.to_a }.first`, the other side: the statement the read sends.
    let tx = cx.tx().await;
    let (rows, sql) = capture(query.all().on(&tx)).await;
    rows.unwrap();
    check_relation_sql("L776#0", &sql);
}

/// Whether the statement a relation sends is the JOIN form (Rails `eager_loading?`: `includes` + a reference to the table).
fn joined(query: &impl loco_orm_conformance::sql::Renders, cx: &Cx) -> bool {
    Sql::of(query, cx.db().dialect())
        .only()
        .contains("LEFT OUTER JOIN")
}

#[tokio::test]
async fn relations__test_references_triggers_eager_loading() {
    let cx = Cx::new(FIXTURES).await;
    let scope = EPost::query().includes(EPost::comments);
    check("L1896#0", &!scope.eager_loading());
    // `includes(:comments)` alone preloads: no JOIN.
    check("L1896#0", &!joined(&scope, &cx));
    let scope = scope.references(EPost::comments);
    check("L1897#0", &scope.eager_loading());
    check("L1897#0", &joined(&scope, &cx));
}

#[tokio::test]
async fn relations__test_references_doesnt_trigger_eager_loading_if_reference_not_included() {
    let cx = Cx::new(FIXTURES).await;
    let scope = EPost::query().references(EPost::comments);
    check("L1902#0", &!scope.eager_loading());
    // No table is joined either.
    check("L1902#0", &!joined(&scope, &cx));
}

#[tokio::test]
async fn relations__test_order_triggers_eager_loading() {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(loco_orm::sql::raw_expr::<i64>("comments.label ASC"));
    check("L1907", &(query.eager_loading() && joined(&query, &cx)));
}

#[tokio::test]
async fn relations__test_order_doesnt_trigger_eager_loading_when_ordering_using_the_owner_table() {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(loco_orm::sql::raw_expr::<i64>("posts.title ASC"));
    check("L1912", &!(query.eager_loading() || joined(&query, &cx)));
}

#[tokio::test]
async fn relations__test_order_triggers_eager_loading_when_ordering_using_symbols() {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(loco_orm::sql::raw_expr::<i64>("comments.label"));
    check("L1917", &(query.eager_loading() && joined(&query, &cx)));
}

#[tokio::test]
async fn relations__test_order_doesnt_trigger_eager_loading_when_ordering_using_owner_table_and_symbols(
) {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(EPost::title.asc());
    check("L1922", &!(query.eager_loading() || joined(&query, &cx)));
}

#[tokio::test]
async fn relations__test_order_triggers_eager_loading_when_ordering_using_hash_syntax() {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(loco_orm::sql::raw_expr::<i64>("comments.label ASC"));
    check("L1927", &(query.eager_loading() && joined(&query, &cx)));
}

#[tokio::test]
async fn relations__test_order_doesnt_trigger_eager_loading_when_ordering_using_the_owner_table_and_hash_syntax(
) {
    let cx = Cx::new(FIXTURES).await;
    let query = EPost::query()
        .includes(EPost::comments)
        .order(EPost::title.asc());
    check("L1932", &!(query.eager_loading() || joined(&query, &cx)));
}
