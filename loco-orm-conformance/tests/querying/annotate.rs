//! `annotate_test.rb` (unit QL, D230): `Query::annotate` renders a SQL comment the way Arel
//! does. `Post.select(:id)` is `QlPost`, a model that holds only its key, so the statement
//! is Rails' `SELECT "posts"."id" FROM "posts" /* .. */`.

use loco_orm_conformance::ar::ql::QlPost;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts` (`annotate_test.rb:7`).
const FIXTURES: &[&str] = &["posts"];

/// What follows `SELECT "posts"."id" FROM "posts" ` in the statement `posts.first` sent.
async fn first_with(tx: &Transaction<'_>, notes: &[&'static str]) -> (Option<QlPost>, String) {
    let mut query = QlPost::query();
    for note in notes {
        query = query.annotate(*note);
    }
    let (post, sql) = capture(query.first().on(tx)).await;
    (
        post.unwrap_or_else(|e| panic!("first: {e}")),
        sql.only().to_owned(),
    )
}

#[tokio::test]
async fn annotate__test_annotate_wraps_content_in_an_inline_comment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = first_with(&tx, &["foo"]).await;
    check_match(
        "L13",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* foo \*/"#,
    );
    check("L13/0:assert", &post);
}

#[tokio::test]
async fn annotate__test_annotate_is_sanitized() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = first_with(&tx, &["*/foo/*"]).await;
    check_match(
        "L23",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* \* /foo/ \* \*/"#,
    );
    check("L23/0:assert", &post);

    let (post, sql) = first_with(&tx, &["**//foo//**"]).await;
    check_match(
        "L28",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* \*\* //foo// \*\* \*/"#,
    );
    check("L28/0:assert", &post);

    let (post, sql) = first_with(&tx, &["* *//foo//* *"]).await;
    check_match(
        "L33",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* \* \* //foo// \* \* \*/"#,
    );
    check("L33/0:assert", &post);

    let (post, sql) = first_with(&tx, &["*/foo/*", "*/bar"]).await;
    check_match(
        "L38",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* \* /foo/ \* \*/ /\* \* /bar \*/"#,
    );
    check("L38/0:assert", &post);

    let (post, sql) = first_with(&tx, &["+ MAX_EXECUTION_TIME(1)"]).await;
    check_match(
        "L43",
        &sql,
        r#"(?i)SELECT "posts"\."id" FROM "posts" /\* \+ MAX_EXECUTION_TIME\(1\) \*/"#,
    );
    check("L43/0:assert", &post);
}
