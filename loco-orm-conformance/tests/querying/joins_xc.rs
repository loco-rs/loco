//! Rows once ruled n/a(R03) whose subject is a join written as SQL text (Rails `joins("LEFT JOIN ..")`, `joins([..])`),
//! and `last` of a raw order text Rails cannot reverse (unit XC, D2220). `joins_sql(text)` writes the text after the typed
//! joins, as Rails writes its string joins; a blank text adds nothing.
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::a2::Firm;
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::ar::hm::HmTopic;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::{check_err, check_match, check_unordered};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relations__test_find_all_with_join() {
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let developers = Developer::query()
        .joins_sql(
            "LEFT JOIN developers_projects ON developers.id = developers_projects.developer_id",
        )
        .filter(raw::condition("project_id=1"))
        .all()
        .on(&tx)
        .await
        .expect("developers");
    check("L559", &developers.len());
    let names: Vec<Option<String>> = developers.iter().map(|d| d.name.clone()).collect();
    check_unordered("L561", &names);
    check_unordered("L562", &names);
}

const CATEGORY_JOINS: [&str; 2] = [
    "INNER JOIN categorizations ON categorizations.post_id = posts.id",
    "INNER JOIN categories ON categories.id = categorizations.category_id AND categories.type = 'SpecialCategory'",
];

async fn special_posts(tx: &Transaction<'_>) -> usize {
    let mut q = Post::query();
    for join in CATEGORY_JOINS {
        q = q.joins_sql(join);
    }
    q.all().on(tx).await.expect("posts").len()
}

#[tokio::test]
async fn relations__test_joins_with_string_array() {
    let cx = Cx::new(&["posts", "categories", "categorizations"]).await;
    let tx = cx.tx().await;
    check("L576", &special_posts(&tx).await);
}

#[tokio::test]
async fn finder__test_joins_with_string_array() {
    let cx = Cx::new(&["posts", "categories", "categorizations"]).await;
    let tx = cx.tx().await;
    check("L1791", &special_posts(&tx).await);
}

#[tokio::test]
async fn finder__test_joins_dont_clobber_id() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let first = Firm::query()
        .joins_sql("INNER JOIN companies clients ON clients.firm_id = companies.id")
        .filter(raw::condition("companies.id = 1"))
        .first()
        .on(&tx)
        .await
        .expect("first")
        .expect("a firm");
    check("L1783", &first.id);
}

#[tokio::test]
async fn finder__test_last_with_irreversible_order_value() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let last = HmTopic::query()
        .order(raw_expr::<String>("coalesce(author_name, title)"))
        .last()
        .on(&tx)
        .await;
    check_err("L1214", &last);
    let message = last.err().map(|e| e.to_string()).unwrap_or_default();
    check_match(
        "L1217",
        &message,
        r"Order .* cannot be reversed automatically",
    );
}

/// `Post.where(..).joins("LEFT JOIN comments ON posts.id=comments.post_id").count`, and the comma-join forms whose
/// `joins` text is `"p, comments co"` (the table alias and the second table written after `posts`).
#[tokio::test]
async fn base__test_count_with_join() {
    // `base_test.rb` loads `posts` but not `comments`, so the left join matches nothing.
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let res2 = Post::filter(raw::condition("posts.type = 'Post'"))
        .joins_sql("LEFT JOIN comments ON posts.id=comments.post_id")
        .count()
        .on(&tx)
        .await
        .expect("count");
    let raw_count = async |sql: &str| {
        raw::query::<(i64,)>(sql)
            .one()
            .on(&tx)
            .await
            .expect("count_by_sql")
            .0
    };
    let res = raw_count(
        "SELECT COUNT(*) FROM posts LEFT JOIN comments ON posts.id=comments.post_id \
         WHERE posts.type = 'Post'",
    )
    .await;
    check("L1382", &(res == res2).then_some(res2));
    let res5 = Post::filter(raw::condition("p.type = 'Post' AND p.id=co.post_id"))
        .joins_sql("p, comments co")
        .select(raw_expr::<i64>("p.id"))
        .count()
        .on(&tx)
        .await
        .expect("count");
    let res4 = raw_count(
        "SELECT COUNT(p.id) FROM posts p, comments co WHERE p.type = 'Post' AND p.id=co.post_id",
    )
    .await;
    check("L1386", &(res4 == res5).then_some(res5));
    let res7 = Post::filter(raw::condition("p.type = 'Post' AND p.id=co.post_id"))
        .joins_sql("p, comments co")
        .select(raw_expr::<i64>("p.id"))
        .distinct()
        .count()
        .on(&tx)
        .await
        .expect("count");
    let res6 = raw_count(
        "SELECT COUNT(DISTINCT p.id) FROM posts p, comments co \
         WHERE p.type = 'Post' AND p.id=co.post_id",
    )
    .await;
    check("L1390", &(res6 == res7).then_some(res7));
}

const COMMENT_FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

async fn comment_ids(
    tx: &Transaction<'_>,
    from: &'static str,
) -> loco_orm::Result<Vec<Id<Comment>>> {
    Comment::query()
        .from_raw(from)
        .joins(Comment::post)
        .select(Comment::id)
        .order(Comment::id)
        .all()
        .on(tx)
        .await
}

macro_rules! from_row {
    ($name:ident, $key:literal, $from:literal) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(COMMENT_FIXTURES).await;
            let tx = cx.tx().await;
            check($key, &comment_ids(&tx, $from).await);
        }
    };
}

/// `relation.pluck(:id)` and `subquery.pluck(:id)`.
macro_rules! from_pluck_row {
    ($name:ident, $key:literal, $from:literal) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(COMMENT_FIXTURES).await;
            let tx = cx.tx().await;
            let relation = || {
                Comment::query()
                    .joins(Comment::post)
                    .order(Comment::id.asc())
            };
            let plain = relation().pluck(Comment::id).on(&tx).await;
            check($key, &plain.unwrap());
            let subquery = relation().from_raw($from);
            check($key, &subquery.pluck(Comment::id).on(&tx).await.unwrap());
        }
    };
}

// `Comment.from("comments /*! USE INDEX (PRIMARY) */").joins(:post).select(:id).order(:id)`, and its `pluck(:id)`.
from_row!(
    relations__test_select_with_from_includes_original_table_name,
    "L197",
    "comments /*! USE INDEX (PRIMARY) */"
);
from_pluck_row!(
    relations__test_pluck_with_from_includes_original_table_name,
    "L203#0",
    "comments /*! USE INDEX (PRIMARY) */"
);
from_row!(
    relations__test_select_with_from_includes_quoted_original_table_name,
    "L209",
    "\"comments\" /*! USE INDEX (PRIMARY) */"
);
from_pluck_row!(
    relations__test_pluck_with_from_includes_quoted_original_table_name,
    "L215#0",
    "\"comments\" /*! USE INDEX (PRIMARY) */"
);

/// `Comment.group(:type).select("COUNT(post_id) AS post_count, type")` as `to_sql`.
fn grouped_sql(dialect: loco_orm::Dialect) -> String {
    Comment::query()
        .group(Comment::type_)
        .select(raw_expr::<i64>("COUNT(post_id) AS post_count, type"))
        .to_sql(dialect)
        .expect("to_sql")
}

#[tokio::test]
async fn relations__test_select_with_subquery_string_in_from_does_not_use_original_table_name() {
    let cx = Cx::new(COMMENT_FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Comment::query()
        .from_text(format!("({}) comments_grouped", grouped_sql(tx.dialect())))
        .select((raw_expr::<String>("type"), raw_expr::<i64>("post_count")))
        .all()
        .on(&tx)
        .await
        .expect("rows");
    let mut counts: Vec<i64> = rows.iter().filter_map(|(_, n)| *n).collect();
    counts.sort_unstable();
    check("L246", &counts);
}
