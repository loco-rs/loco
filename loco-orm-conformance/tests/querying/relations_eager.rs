//! `relations_test.rb` rows on `eager_load` with an explicit relation (`spec-gap:12.5`, queue 205, D2522).
//!
//! Rails promotes `includes` to a JOIN when a string `order` / `where` names the included table
//! (`eager_loading?`, `references_values`). loco-orm never infers a table from a string: a column outside the query's
//! scope does not compile, and `with` (preload) and `eager_load` (JOIN) are two calls. The rows are ported on the
//! explicit form: what Rails decides from the string, the caller says, and the SQL Rails sends for it is checked.
//! `EPost` / `EComment` are `posts` / `comments` with every column (`has_one :last_comment, -> { order("id desc") }`).
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::sql::Sql;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "authors"];

#[model(table = "posts")]
#[has_one(last_comment: EComment, foreign_key = post_id, scope = |q| q.order_by(EComment::id.desc()))]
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

#[model(table = "comments")]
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
        .order_by(loco_orm::sql::raw_expr::<i64>("comments.id DESC"));
    check_relation_sql("L776", &Sql::of(&query, cx.db().dialect()));
}
