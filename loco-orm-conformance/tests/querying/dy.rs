//! Unit DY (D240): `sanitize_sql_like` with an escape character (`sanitize_test.rb`) and the
//! optimizer-hint rows of `relation_test.rb`.

use loco_orm::sanitize_like;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_match, check_relation_sql};
use loco_orm_conformance::prelude::*;

#[tokio::test]
#[allow(unused_variables)]
async fn sanitize__test_sanitize_sql_like_with_custom_escape_character() {
    // `Binary.sanitize_sql_like(text, "!")` is the function of the text and the character.
    // The checks need a running test (`Cx`); the function itself touches no database.
    let cx = Cx::new(&[]).await;
    check("L81", &sanitize_like("100%", '!'));
    check("L82", &sanitize_like("snake_cased_string", '!'));
    check("L83", &sanitize_like("great!", '!'));
    check("L84", &sanitize_like("C:\\Programs\\MsPaint", '!'));
    check("L85", &sanitize_like("normal string 42", '!'));
}

#[tokio::test]
#[allow(unused_variables)]
async fn sanitize__test_sanitize_sql_like_with_wildcard_as_escape_character() {
    // The checks need a running test (`Cx`); the function itself touches no database.
    let cx = Cx::new(&[]).await;
    check("L89", &sanitize_like("1_000%", '_'));
    check("L90", &sanitize_like("1_000%", '%'));
}

#[tokio::test]
async fn relation__test_relation_with_optimizer_hints_filters_sql_comment_delimiters() {
    let cx = Cx::new(&["posts"]).await;
    let dialect = cx.db().dialect();
    let hinted = Post::query()
        .filter(Post::id.eq(Id::new(1)))
        .optimizer_hints("**//BADHINT//**")
        .to_sql(dialect)
        .unwrap();
    check_match("L404", &hinted, r#"/\*\+ \*\* //BADHINT// \*\* \*/"#);
    let stripped = Post::query()
        .filter(Post::id.eq(Id::new(1)))
        .optimizer_hints("/*+ BADHINT */")
        .to_sql(dialect)
        .unwrap();
    check_match("L406", &stripped, r#"/\*\+ BADHINT \*/"#);
}

#[tokio::test]
async fn relation__test_does_not_duplicate_optimizer_hints_on_merge() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Post::query()
            .optimizer_hints("OMGHINT")
            .merge(Post::query().optimizer_hints("OMGHINT"))
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    check_relation_sql("L413", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_with_serialization() {
    use loco_orm_conformance::ar::dy::DyDocumentTopic;
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.create!(content: { "foo" => "bar" })`.
    let document: std::collections::BTreeMap<String, String> =
        [("foo".to_owned(), "bar".to_owned())].into();
    let topic = DyDocumentTopic::new()
        .set(DyDocumentTopic::content, Some(Json(document)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Topic.where(id: t.id).pluck(:content)` answers the document, not its text.
    let content = DyDocumentTopic::query()
        .filter(DyDocumentTopic::id.eq(topic.id))
        .select(DyDocumentTopic::content)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1012", &content);
}
