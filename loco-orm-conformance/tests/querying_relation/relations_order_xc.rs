//! `relations_test.rb`: order text across tables and with values (unit XC, D2221). `Tag.includes(:taggings).order("tags.name asc",
//! Arel.sql(..))` is `eager_load(Tag::taggings)` (Rails infers the join from the table named in the order text; here it is
//! written) with `raw_expr` terms; `order([Arel.sql("field(id, ?)"), [1, 3, 2]])` is `raw::condition(..).bind_list(..).expr()`.
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::f1::Tag;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["tags", "taggings", "posts", "authors", "author_addresses"];
const REPLACE: &str = "REPLACE('abc', taggings.taggable_type, taggings.taggable_type)";

#[tokio::test]
async fn relations__test_finding_with_cross_table_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tags = Tag::query()
        .eager_load(Tag::taggings)
        .order((
            raw_expr::<String>("tags.name asc"),
            raw_expr::<String>("taggings.taggable_id asc"),
            raw_expr::<String>(REPLACE),
        ))
        .limit(1)
        .all()
        .on(&tx)
        .await
        .expect("tags");
    check("L480", &tags.len());
}

#[tokio::test]
async fn relations__test_finding_with_complex_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tags = Tag::query()
        .eager_load(Tag::taggings)
        .order(raw_expr::<String>(REPLACE))
        .limit(1)
        .all()
        .on(&tx)
        .await
        .expect("tags");
    check("L485", &tags.len());
}

#[tokio::test]
async fn relations__test_finding_with_complex_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tags = Tag::query()
        .eager_load(Tag::taggings)
        .order(raw_expr::<String>(REPLACE))
        .all()
        .on(&tx)
        .await
        .expect("tags");
    check("L490", &tags.len());
}

const FIELD: &str = r"ORDER BY field\(id, 1,\s*3,\s*2\)";
const FIELD_NULL: &str = r"ORDER BY field\(id, NULL\)";

#[tokio::test]
async fn relations__test_finding_with_sanitized_order() {
    let cx = Cx::new(&[]).await;
    let dialect = cx.tx().await.dialect();
    let order = |c: raw::RawCond| {
        Tag::query()
            .order(c.expr::<i64>())
            .to_sql_inline(dialect)
            .expect("sql")
    };
    let list = raw::condition("field(id, ?)").bind_list(vec![1_i64, 3, 2]);
    check_match("L498", &order(list), FIELD);
    let empty = raw::condition("field(id, ?)").bind_list(Vec::<i64>::new());
    check_match("L502", &order(empty), FIELD_NULL);
    let nil = raw::condition("field(id, ?)").bind_null();
    check_match("L505", &order(nil), FIELD_NULL);
}

#[tokio::test]
async fn relations__test_finding_with_arel_sql_order() {
    let cx = Cx::new(&[]).await;
    let dialect = cx.tx().await.dialect();
    let order = |c: raw::RawCond| {
        Tag::query()
            .order(c.expr::<i64>())
            .to_sql_inline(dialect)
            .expect("sql")
    };
    let list = raw::condition("field(id, ?)").bind_list(vec![1_i64, 3, 2]);
    check_match("L513", &order(list), r"ORDER BY field\(id, 1, 3, 2\)");
    let empty = raw::condition("field(id, ?)").bind_list(Vec::<i64>::new());
    check_match("L517", &order(empty), FIELD_NULL);
    let nil = raw::condition("field(id, ?)").bind_null();
    check_match("L520", &order(nil), FIELD_NULL);
}

/// `Post.where(Arel.sql("'Welcome to the weblog'").eq(Post.arel_table[:title]))`: a raw literal compared with the column; `unscope(where: :title)`
/// removes the condition because the column is on one side. With the text on the column's side (`Arel.sql("posts.title")`) no attribute is
/// named, so nothing is removed.
#[tokio::test]
async fn relations__test_unscope_with_arel_sql() {
    use loco_orm_conformance::ar::assoc::Post;
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let posts = Post::filter(raw_expr::<String>("'Welcome to the weblog'").eq(Post::title));
    check(
        "L2375",
        &posts.clone().count().on(&tx).await.expect("count"),
    );
    check(
        "L2376",
        &posts
            .unscope(Post::title)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
    let posts = Post::filter(raw_expr::<String>("posts.title").eq("Welcome to the weblog"));
    check(
        "L2380",
        &posts.clone().count().on(&tx).await.expect("count"),
    );
    check(
        "L2381",
        &posts
            .unscope(Post::title)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
}

/// `Post.includes(:comments).order("comments.id").select(:type)`: `size` and `load.size` are each one statement and 11.
#[tokio::test]
async fn relations__test_size_with_eager_loading_and_custom_select_and_order() {
    use loco_orm_conformance::ar::assoc::Post;
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["posts", "comments", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let posts = || {
        Post::query()
            .eager_load(Post::comments)
            .order(raw_expr::<i64>("comments.id"))
            .select(Post::type_)
    };
    let (n, sql, control) = capture_counted(posts().count().on(&tx)).await;
    check("L1091", &(sql.statements.len() + control));
    check("L1091/0:assert_equal", &n.expect("size"));
    // `posts.load.size` counts records, one per parent: the eager join repeats each parent, so the load reads whole
    // records (a projection's rows are values, not entities, and are not merged).
    let loaded = || {
        Post::query()
            .eager_load(Post::comments)
            .order(raw_expr::<i64>("comments.id"))
    };
    let (rows, sql, control) = capture_counted(loaded().all().on(&tx)).await;
    check("L1092", &(sql.statements.len() + control));
    check("L1092/0:assert_equal", &rows.expect("load").len());
}

// `references_values` (Rails infers a table from a condition on it, from an order text that starts with `table.`).
mod references {
    use loco_orm::sql::raw_expr;
    use loco_orm_conformance::ar::assoc::{Comment, Post};
    use loco_orm_conformance::prelude::*;

    fn posts() -> loco_orm::Query<Post> {
        Post::query()
    }

    fn text(t: &str) -> loco_orm::Expr<(), String, loco_orm::types::Nullable> {
        raw_expr::<String>(t)
    }

    #[tokio::test]
    async fn relations__test_automatically_added_where_references() {
        let _cx = Cx::new(&[]).await;
        // `Post.where(comments: { body: "Bla" })` and `Post.where("comments.body" => "Bla")`: the condition is on a column of `comments`.
        let scope = posts()
            .joins(Post::comments)
            .filter(Comment::body.eq("Bla"));
        check("L1937", &scope.references_values());
        let scope = posts()
            .joins(Post::comments)
            .filter(Comment::body.eq("Bla"));
        check("L1940", &scope.references_values());
    }

    #[tokio::test]
    async fn relations__test_automatically_added_where_not_references() {
        let _cx = Cx::new(&[]).await;
        let scope = posts()
            .joins(Post::comments)
            .filter(Comment::body.ne("Bla"));
        check("L1945", &scope.references_values());
        let scope = posts()
            .joins(Post::comments)
            .filter(Comment::body.ne("Bla"));
        check("L1948", &scope.references_values());
    }

    #[tokio::test]
    async fn relations__test_automatically_added_having_references() {
        let _cx = Cx::new(&[]).await;
        let scope = posts()
            .joins(Post::comments)
            .having(Comment::body.eq("Bla"));
        check("L1953", &scope.references_values());
        let scope = posts()
            .joins(Post::comments)
            .having(Comment::body.eq("Bla"));
        check("L1956", &scope.references_values());
    }

    #[tokio::test]
    async fn relations__test_automatically_added_order_references() {
        let _cx = Cx::new(&[]).await;
        check(
            "L1961",
            &posts().order(text("comments.body")).references_values(),
        );
        check(
            "L1965",
            &posts()
                .order(text("\"comments\".\"id\""))
                .references_values(),
        );
        check(
            "L1968",
            &posts()
                .order((text("comments.body"), text("yaks.body")))
                .references_values(),
        );
        // Not inferring `yaks`: one text, one table.
        check(
            "L1972",
            &posts()
                .order(text("comments.body, yaks.body"))
                .references_values(),
        );
        check(
            "L1975",
            &posts().order(text("comments.body asc")).references_values(),
        );
        check(
            "L1978",
            &posts()
                .order(text("foo(comments.body)"))
                .references_values(),
        );
    }

    #[tokio::test]
    async fn relations__test_automatically_added_reorder_references() {
        let _cx = Cx::new(&[]).await;
        check(
            "L1983",
            &posts().reorder(text("comments.body")).references_values(),
        );
        check(
            "L1987",
            &posts()
                .reorder(text("\"comments\".\"id\""))
                .references_values(),
        );
        check(
            "L1990",
            &posts()
                .reorder((text("comments.body"), text("yaks.body")))
                .references_values(),
        );
        check(
            "L1994",
            &posts()
                .reorder(text("comments.body, yaks.body"))
                .references_values(),
        );
        check(
            "L1997",
            &posts()
                .reorder(text("comments.body asc"))
                .references_values(),
        );
        check(
            "L2000",
            &posts()
                .reorder(text("foo(comments.body)"))
                .references_values(),
        );
    }
}

/// `Post.select("author_id, COUNT(author_id) AS num_posts").group("author_id").order("author_id").includes(:author)`: the relation is
/// preloaded under the grouped projection (one extra statement), and reading each row's author afterwards sends none.
#[tokio::test]
async fn relations__test_group_with_select_and_includes() {
    use loco_orm::sql::count_of;
    use loco_orm_conformance::ar::assoc::t3::Post;
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let rows = Post::query()
        .group(Post::author_id)
        .order(Post::author_id)
        .select((Post::author_id, count_of(Post::author_id)))
        .with_related(Post::author, |(author_id, _)| *author_id)
        .on(&tx)
        .await
        .expect("rows");
    let (result, sql, control) = capture_counted(async {
        rows.iter()
            .map(|((_, num_posts), author)| (*num_posts, author.as_ref().map(|a| a.name.clone())))
            .collect::<Vec<_>>()
    })
    .await;
    check("L2261", &(sql.statements.len() + control));
    check("L2261/0:assert_equal", &result);
}
