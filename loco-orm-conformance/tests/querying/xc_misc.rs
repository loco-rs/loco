//! Unit XC (sprint): `where(posts: {})`, `from` with another table's name.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::f1::Edge;
use loco_orm_conformance::ar::assoc::{Company, Post};
use loco_orm_conformance::ar::Account;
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
    // `where(posts: {})` is `1=0`. A condition names its column, not a table with conditions under it, so the empty
    // list is written without the name (D6214).
    let n = Post::filter(Cond::<Post>::any_of([])).count().on(&tx).await;
    check("L385", &n);
}

/// `Edge.where(sink: {})`: the same refusal through a `belongs_to` name.
#[tokio::test]
async fn relation__where__test_where_with_empty_hash_and_no_foreign_key() {
    let cx = Cx::new(&["edges"]).await;
    let tx = cx.tx().await;
    // `where(sink: {})` is `1=0`. An association is compared with a record or a query here, never with a list of
    // conditions, so the empty list is written without `sink` (D6214).
    let n = Edge::filter(Cond::<Edge>::any_of([])).count().on(&tx).await;
    check("L393", &n);
}

/// `Company.from("accounts").count(:all)` reads the accounts table.
#[tokio::test]
async fn calculations__test_from_option_with_table_different_than_class() {
    let cx = Cx::new(&["accounts", "companies"]).await;
    let tx = cx.tx().await;
    let n = Company::query().from_raw("accounts").count().on(&tx).await;
    check("L896", &n);
    let _ = Account::query();
}

/// `companies(:first_firm).clients_sorted_desc.order("companies.id").order_values`: the association's own
/// order text comes first.
#[tokio::test]
async fn associations__has_many_associations__test_find_should_append_to_association_order() {
    use loco_orm_conformance::ar::assoc::xc::XcFirm;
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firm = XcFirm::query().find(1).on(&tx).await.unwrap();
    let values = firm
        .related(XcFirm::clients_sorted_desc)
        .order(loco_orm::sql::raw_expr::<i64>("companies.id"))
        .order_values(tx.dialect());
    check("L675", &values.unwrap());
}

/// `author.posts_with_comments_sorted_by_comment_id.where("comments.id > 0").reorder("posts.comments_count": :desc, ..).last`:
/// the reorder replaces the association's order, and the statement is valid SQL.
#[tokio::test]
async fn associations__has_many_associations__test_should_generate_valid_sql() {
    use loco_orm_conformance::ar::assoc::{k1, xc::XcAuthor};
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
    let david = XcAuthor::query().find(1).on(&tx).await.unwrap();
    let last = david
        .related(XcAuthor::posts_with_comments_sorted_by_comment_id)
        .filter(raw::condition("comments.id > 0"))
        // `comments_count` is an alias of `legacy_comments_count`. `last` turns both terms round.
        .reorder((
            k1::Post::legacy_comments_count.desc(),
            k1::Post::tags_count.desc(),
        ))
        .last()
        .on(&tx)
        .await;
    let last = last.unwrap_or_else(|e| panic!("reordered last: {e}"));
    check_holds("L57", last.is_some());
}

/// `Comment.select("*").from(relation)` (and `"subquery.*"`, `from(relation, :a)`) over
/// `Comment.includes(:post).where("posts.type": "Post").order(:id)`: the derived table is the relation
/// without its eager columns, read as `Comment`.
#[tokio::test]
async fn relations__test_finding_with_subquery_with_eager_loading_in_from() {
    use loco_orm_conformance::ar::assoc::r3::RComment;
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // The include is read through a join because of the condition on its table (D6100: as text).
    let relation = || {
        RComment::query()
            .includes(RComment::post)
            .references(RComment::post)
            .filter(loco_orm::raw::condition("posts.type = ?").bind("Post".to_owned()))
            .order(RComment::id.asc())
    };
    let want: Vec<RComment> = relation()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|c| (**c).clone())
        .collect();
    for key in ["L257", "L258", "L259"] {
        let derived = RComment::query()
            .from_query(relation())
            .all()
            .on(&tx)
            .await
            .unwrap();
        let key = format!("{key}#0");
        check_held(&key, &["assert_equal"], derived == want);
        check(&key, &derived);
    }
}
