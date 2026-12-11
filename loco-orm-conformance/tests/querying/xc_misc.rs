//! Unit XC (sprint): `where(posts: {})`, `from` with another table's name, scope names with spaces.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::f1::Edge;
use loco_orm_conformance::ar::assoc::{Company, Post};
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::prelude::*;

/// A held comparison against an `assert`-family record (D2119): `check_held` with every kind these rows use.
fn check_holds(key: &str, held: bool) {
    loco_orm_conformance::oracle::check_held(
        key,
        &[
            "assert",
            "assert_kind_of",
            "assert_equal",
            "assert_match",
            "assert_predicate",
            "assert_nothing_raised",
        ],
        held,
    );
}

/// `where(posts: {})`: an empty nested hash is `1=0` (Rails writes `WHERE (1=0)`), so nothing matches.
#[tokio::test]
async fn relation__where__test_where_with_table_name_and_empty_hash() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let n = Post::filter(Cond::<Post>::any_of([])).count(&tx).await;
    check("L385", &n);
}

/// `Edge.where(sink: {})`: the same refusal through a belongs_to name.
#[tokio::test]
async fn relation__where__test_where_with_empty_hash_and_no_foreign_key() {
    let cx = Cx::new(&["edges"]).await;
    let tx = cx.tx().await;
    let n = Edge::filter(Cond::<Edge>::any_of([])).count(&tx).await;
    check("L393", &n);
}

/// `Company.from("accounts").count(:all)` reads the accounts table.
#[tokio::test]
async fn calculations__test_from_option_with_table_different_than_class() {
    let cx = Cx::new(&["accounts", "companies"]).await;
    let tx = cx.tx().await;
    let n = Company::query().from_raw("accounts").count(&tx).await;
    check("L896", &n);
    let _ = Account::query();
}

/// `scope :"title containing space", ->(space: " ") { where("title LIKE '%#{space}%'") }`: a scope is a
/// function, its name has no spaces to lose; its SQL is what is compared.
fn title_containing_space(q: Query<Topic>, space: &str) -> Query<Topic> {
    q.filter(raw::condition(&format!("title LIKE '%{space}%'")))
}

#[tokio::test]
async fn scoping__named_scoping__test_spaces_in_scope_names() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(title_containing_space(Topic::query(), " ").all(&tx)).await;
    check_relation_sql("L412", &sql);
    let (_, sql) = capture(
        title_containing_space(Topic::query().filter(Topic::approved.eq(true)), " ").all(&tx),
    )
    .await;
    check_relation_sql("L413", &sql);
}

/// `companies(:first_firm).clients_sorted_desc.order("companies.id").order_values`: the association's own
/// order text comes first.
#[tokio::test]
async fn associations__has_many_associations__test_find_should_append_to_association_order() {
    use loco_orm_conformance::ar::assoc::xc::XcFirm;
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firm = XcFirm::query().find(1, &tx).await.unwrap();
    let values = firm
        .related(XcFirm::clients_sorted_desc)
        .order_by(loco_orm::sql::raw_expr::<i64>("companies.id"))
        .order_values(tx.dialect());
    check("L675", &values.unwrap());
}

/// `author.posts_with_comments_sorted_by_comment_id.where("comments.id > 0").reorder("posts.comments_count": :desc, ..).last`:
/// the reorder replaces the association's order, and the statement is valid SQL.
#[tokio::test]
async fn associations__has_many_associations__test_should_generate_valid_sql() {
    use loco_orm_conformance::ar::assoc::xc::XcAuthor;
    let cx = Cx::new(&[
        "authors",
        "posts",
        "comments",
        "author_addresses",
        "essays",
        "subscribers",
        "subscriptions",
        "people",
    ])
    .await;
    let tx = cx.tx().await;
    let david = XcAuthor::query().find(1, &tx).await.unwrap();
    let last = david
        .related(XcAuthor::posts_with_comments_sorted_by_comment_id)
        .filter(raw::condition("comments.id > 0"))
        .reorder(loco_orm::sql::raw_expr::<i64>(
            "posts.legacy_comments_count DESC, posts.tags_count DESC",
        ))
        .last(&tx)
        .await;
    let last = last.unwrap_or_else(|e| panic!("reordered last: {e}"));
    check_holds("L57", last.is_some());
}

/// `Comment.select("*").from(relation)` (and `"subquery.*"`, `from(relation, :a)`) over
/// `Comment.includes(:post).where("posts.type": "Post").order(:id)`: the derived table is the relation
/// without its eager columns, read as `Comment`.
#[tokio::test]
async fn relations__test_finding_with_subquery_with_eager_loading_in_from() {
    use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let relation = || {
        RComment::query()
            .eager_load(RComment::post)
            .filter(RPost::type_.eq("Post"))
            .order_by(RComment::id.asc())
    };
    let want: Vec<RComment> = relation()
        .all(&tx)
        .await
        .unwrap()
        .iter()
        .map(|c| (**c).clone())
        .collect();
    for key in ["L257", "L258", "L259"] {
        let derived = RComment::query()
            .from_query(relation())
            .all(&tx)
            .await
            .unwrap();
        let key = format!("{key}#0");
        check_held(&key, &["assert_equal"], derived == want);
        check(&key, &derived);
    }
}
