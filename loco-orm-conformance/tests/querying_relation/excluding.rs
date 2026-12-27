//! `excluding_test.rb` (unit RQ, D196): `Query::excluding(records)` (Rails `excluding` and its alias
//! `without`) and `excluding_query(query)`.
//!
//! `assert_not_includes relation, record` records the relation (its SQL text, `check_relation_sql`)
//! and, nested under the key, the membership probe's verdict (`/2:refute`, `/2:assert`); on a
//! loaded array the array itself is the value.

use loco_orm_conformance::ar::rq::*;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::CpkBook;
use loco_orm_conformance::oracle::{check_match, check_relation_sql};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments", "cpk_books"];

fn n(v: impl TryInto<i64>) -> i64 {
    v.try_into().ok().unwrap()
}

async fn post(id: i64, tx: &impl Executor) -> RqPost {
    RqPost::find(Id::new(id)).on(tx).await.unwrap()
}

async fn comment(id: i64, tx: &impl Executor) -> RqComment {
    RqComment::find(Id::new(id)).on(tx).await.unwrap()
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_single_excluded_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    // `Post.excluding(@post)`: the relation, then its rows as an array.
    let relation = || RqPost::query().excluding([&welcome]);
    check_relation_sql("L14", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L14/2:refute",
        &relation().contains(welcome.key()).on(&tx).await,
    );
    let records = relation()
        .order(RqPost::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_unordered("L15", &records);
    check("L15/2:refute", &records.iter().any(|p| p.id == welcome.id));
    // `Post.without(@post)` is Rails' alias of `excluding`.
    check_relation_sql("L17", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L17/2:refute",
        &relation().contains(welcome.key()).on(&tx).await,
    );
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_collection_of_excluded_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let thinking = post(fixtures::posts::THINKING, &tx).await;
    let relation = || RqPost::query().excluding([&welcome, &thinking]);
    check_relation_sql("L22", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L22/2:refute",
        &relation().contains(welcome.key()).on(&tx).await,
    );
    check_relation_sql("L23", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L23/2:refute",
        &relation().contains(thinking.key()).on(&tx).await,
    );
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_collection_of_excluded_records_from_a_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    // `query = Post.where(id: @post)`; `Post.excluding(query)` selects the query's ids in a
    // subquery, in the one statement.
    let query = RqPost::filter(RqPost::id.eq(welcome.id));
    let (records, sql) = capture(
        RqPost::query()
            .excluding_query(query)
            .order(RqPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    let records = records.unwrap();
    check_match("L29", sql.only(), r#"SELECT "posts"\."id" FROM"#);
    check_unordered("L29/0:refute_operator", &records);
    check("L29/2:refute", &records.iter().any(|p| p.id == welcome.id));
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_collection_of_excluded_records_from_a_loaded_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    // `query = Post.where(id: @post).load`: the rows are in hand, excluding them is one statement.
    let loaded = RqPost::filter(RqPost::id.eq(welcome.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (records, sql) = capture(
        RqPost::query()
            .excluding(&loaded)
            .order(RqPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    let records = records.unwrap();
    check("L39/1:assert_equal", &n(sql.statements.len()));
    check_unordered("L43", &records);
    check("L43/2:refute", &records.iter().any(|p| p.id == welcome.id));
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_collection_of_excluded_records_and_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let thinking = post(fixtures::posts::THINKING, &tx).await;
    // `Post.excluding(@post, Post.where(id: thinking))`: Rails reads the query's rows (one
    // statement), then excludes both (a second one).
    let (records, sql) = Box::pin(capture(async {
        let mut skipped = RqPost::filter(RqPost::id.eq(thinking.id))
            .all()
            .on(&tx)
            .await?;
        skipped.push(welcome.clone());
        RqPost::query()
            .excluding(&skipped)
            .order(RqPost::id.asc())
            .all()
            .on(&tx)
            .await
    }))
    .await;
    let records = records.unwrap();
    check("L49/1:assert_equal", &n(sql.statements.len()));
    check_unordered("L53", &records);
    check("L53/2:refute", &records.iter().any(|p| p.id == welcome.id));
    check_unordered("L54", &records);
    check("L54/2:refute", &records.iter().any(|p| p.id == thinking.id));
    // The record and the query given as they are: loco-orm reads the query inside the one statement, where Rails sends
    // two (L49), so that count is this port's own.
    let (chained, sql) = capture(
        RqPost::query()
            .excluding([&welcome])
            .excluding_query(RqPost::filter(RqPost::id.eq(thinking.id)))
            .all()
            .on(&tx),
    )
    .await;
    expect_eq("statements", &sql.statements.len(), &1);
    check_unordered("L53#0", &chained);
}

#[tokio::test]
async fn excluding__test_result_set_through_association_does_not_include_single_excluded_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let greetings = comment(fixtures::comments::GREETINGS, &tx).await;
    let more_greetings = comment(fixtures::comments::MORE_GREETINGS, &tx).await;
    let relation = || welcome.related(RqPost::comments).excluding([&greetings]);
    check_relation_sql("L61", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L61/2:refute",
        &relation().contains(greetings.key()).on(&tx).await,
    );
    check_relation_sql("L62", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L62/2:assert",
        &relation().contains(more_greetings.key()).on(&tx).await,
    );
}

#[tokio::test]
async fn excluding__test_result_set_through_association_does_not_include_collection_of_excluded_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let greetings = comment(fixtures::comments::GREETINGS, &tx).await;
    let more_greetings = comment(fixtures::comments::MORE_GREETINGS, &tx).await;
    let relation = || {
        welcome
            .related(RqPost::comments)
            .excluding([&greetings, &more_greetings])
    };
    check_relation_sql("L69", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L69/2:refute",
        &relation().contains(greetings.key()).on(&tx).await,
    );
    check_relation_sql("L70", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L70/2:refute",
        &relation().contains(more_greetings.key()).on(&tx).await,
    );
}

#[tokio::test]
async fn excluding__test_result_set_through_association_does_not_include_collection_of_excluded_records_from_a_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let (records, sql) = capture(
        RqComment::query()
            .excluding_query(welcome.related(RqPost::comments))
            .order(RqComment::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    let records = records.unwrap();
    check_match("L76", sql.only(), r#"SELECT "comments"\."id" FROM"#);
    check_unordered("L76/0:refute_empty", &records);
    check("L76/2:refute", &records.is_empty());
    let comments_empty = welcome.related(RqPost::comments).is_empty();
    check("L76/6:refute", &comments_empty.on(&tx).await);
    let mine = welcome
        .related(RqPost::comments)
        .order(RqComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let intersection: Vec<RqComment> = records
        .iter()
        .filter(|c| mine.iter().any(|m| m.id == c.id))
        .cloned()
        .collect();
    check("L76/8:assert_empty", &intersection);
}

#[tokio::test]
async fn excluding__test_result_set_through_association_does_not_include_collection_of_excluded_records_from_a_loaded_relation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    // `relation = @post.comments.load`.
    let loaded = welcome
        .related(RqPost::comments)
        .order(RqComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (records, sql) = capture(
        RqComment::query()
            .excluding(&loaded)
            .order(RqComment::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    let records = records.unwrap();
    check("L88/1:assert_equal", &n(sql.statements.len()));
    check_unordered("L92", &records);
    check("L93/1:refute", &loaded.is_empty());
    let intersection: Vec<RqComment> = records
        .iter()
        .filter(|c| loaded.iter().any(|m| m.id == c.id))
        .cloned()
        .collect();
    check("L94", &intersection);
}

#[tokio::test]
async fn excluding__test_does_not_exclude_records_when_no_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(fixtures::posts::WELCOME, &tx).await;
    let total = RqPost::query().count().on(&tx).await.unwrap();
    // `Post.excluding`, `(nil)`, `([])`, `([nil])`: none excludes anything. Rails prints the
    // empty exclusion as `WHERE 1=1` (L133's relation text); loco-orm sends no `WHERE`, so the
    // relations' SQL is not compared, their rows and counts are.
    let none: [&RqPost; 0] = [];
    let no_records: Vec<&RqPost> = Vec::new();
    let nil_inside = std::iter::once(None::<&RqPost>).flatten();
    let relations = [
        RqPost::query().excluding(none),
        RqPost::query().excluding(None),
        RqPost::query().excluding(no_records),
        RqPost::query().excluding(nil_inside),
    ];
    for (i, relation) in relations.into_iter().enumerate() {
        check(
            &format!("L133#{i}/2:assert"),
            &relation.clone().contains(welcome.key()).on(&tx).await,
        );
        check(&format!("L134#{i}"), &relation.count().on(&tx).await);
    }
    check("L134#0", &total);
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_excluded_records_for_a_composite_primary_key_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let excluded = CpkBook::find((550_090_038, 342_015_473))
        .on(&tx)
        .await
        .unwrap();
    let other = CpkBook::find((550_090_038, 385_957_113))
        .on(&tx)
        .await
        .unwrap();
    let relation =
        || CpkBook::filter(CpkBook::author_id.eq(excluded.author_id)).excluding([&excluded]);
    check_relation_sql("L117", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L117/2:refute",
        &relation().contains(excluded.key()).on(&tx).await,
    );
    check_relation_sql("L118", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L118/2:assert",
        &relation().contains(other.key()).on(&tx).await,
    );
}

#[tokio::test]
async fn excluding__test_result_set_does_not_include_excluded_records_from_a_query_for_a_composite_primary_key_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let excluded = CpkBook::find((550_090_038, 342_015_473))
        .on(&tx)
        .await
        .unwrap();
    let other = CpkBook::find((550_090_038, 385_957_113))
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Book.where(id: excluded.id)`: on a composite key Rails reads the query's keys, then
    // writes `NOT (author_id = ? AND id = ?)`: the same two steps here.
    let query = CpkBook::query().filter_keys([excluded.key()]);
    let keys = query.clone().all().on(&tx).await.unwrap();
    let relation = || CpkBook::filter(CpkBook::author_id.eq(excluded.author_id)).excluding(&keys);
    check_relation_sql("L127", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L127/2:refute",
        &relation().contains(excluded.key()).on(&tx).await,
    );
    check_relation_sql("L128", &Sql::of(&relation(), cx.db().dialect()));
    check(
        "L128/2:assert",
        &relation().contains(other.key()).on(&tx).await,
    );
    // The query given as it is, read inside the one statement.
    let relation =
        CpkBook::filter(CpkBook::author_id.eq(excluded.author_id)).excluding_query(query);
    check(
        "L127/2:refute",
        &relation.clone().contains(excluded.key()).on(&tx).await,
    );
    check(
        "L128/2:assert",
        &relation.contains(other.key()).on(&tx).await,
    );
}
