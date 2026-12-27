//! `relations_test.rb`: rows once ruled n/a(R03) whose order string is incidental (unit SX,
//! D575). `order("id ASC")` is the typed `Topic::id.asc()`, except where the test is about the text itself
//! (`Arel.sql`, `reverse_order` of a text); the rows read back through the same oracle keys.

use loco_orm::sql::raw_expr;
use loco_orm_conformance::models::{Author, Entrant, Post, Topic};
use loco_orm_conformance::oracle::{known_gap, unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// Why `assert_not_predicate relation, :loaded?` is not asked.
const NO_ROWS: &str =
    "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type";

/// What `assert_no_queries { .. }` records (zero), or an impossible count when the values
/// are not the ones Rails asserted. A `Loaded` read is a plain method, not `async`.
const fn silent(values_hold: bool) -> usize {
    if values_hold {
        0
    } else {
        usize::MAX
    }
}

#[tokio::test]
async fn relations__test_scoped_first() {
    // A relation keeps the row its `first` answered; a query is a value and reads again.
    if known_gap(OracleDialect::Sqlite, "query-remembers-first")
        || known_gap(OracleDialect::Postgres, "query-remembers-first")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query().order(Topic::id.asc());
    let (titles, sql) = Box::pin(capture(async {
        let mut titles = Vec::new();
        for _ in 0..2 {
            let first = topics.clone().first().on(&tx).await.unwrap();
            titles.push(first.and_then(|topic| topic.title));
        }
        titles
    }))
    .await;
    check("L115/0:assert_equal", &titles[0]);
    check("L115/2:assert_equal", &titles[1]);
    check("L115", &sql.statements.len());
    unchecked("L119", &["refute_predicate"], NO_ROWS);
}

#[tokio::test]
async fn relations__test_loaded_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order(Topic::id.asc())
        .load()
        .on(&tx)
        .await
        .unwrap();
    let ok = topics
        .records()
        .first()
        .is_some_and(|t| t.title.as_deref() == Some("The First Topic"));
    check("L126", &silent(ok));
    check_held("L130", &["assert_predicate"], topics.loaded());
}

#[tokio::test]
async fn relations__test_loaded_first_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order(Topic::id.asc())
        .load()
        .on(&tx)
        .await
        .unwrap();
    let titles: Vec<&str> = topics
        .records()
        .iter()
        .take(2)
        .map(|t| t.title.as_deref().unwrap_or_default())
        .collect();
    check(
        "L137",
        &silent(titles == ["The First Topic", "The Second Topic of the day"]),
    );
    check_held("L142", &["assert_predicate"], topics.loaded());
}

#[tokio::test]
async fn relations__test_first_get_more_than_available() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let unloaded = Topic::query()
        .order(Topic::id.asc())
        .limit(10)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let topics = Topic::query()
        .order(Topic::id.asc())
        .load()
        .on(&tx)
        .await
        .unwrap();
    let loaded: Vec<_> = topics.records().iter().take(10).collect();
    let same =
        unloaded.len() == loaded.len() && unloaded.iter().zip(&loaded).all(|(a, b)| a.id == b.id);
    check("L150", &silent(same));
}

#[tokio::test]
async fn relations__test_ordering_with_extra_spaces() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = Author::query()
        .order(raw_expr::<i64>("id DESC , name DESC"))
        .last()
        .on(&tx)
        .await
        .unwrap();
    check("L1846", &last);
}

#[tokio::test]
async fn relations__test_order_by_relation_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(Post.arel_table[:title]).to_a` and `Post.order("title").to_a`.
    let by_arel = Post::query()
        .order(Post::title)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1808#0", &by_arel);
    let by_text = Post::query()
        .order(raw_expr::<String>("title"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1808#0", &by_text);
}

fn titles(topics: &[Topic]) -> Vec<String> {
    topics
        .iter()
        .map(|t| t.title.clone().unwrap_or_default())
        .collect()
}

/// `assert_equal 5, topics.to_a.size` then `topics.first.title`, for an ordered `Topic` query.
async fn size_and_first(tx: &Transaction<'_>, size_key: &str, first_key: &str, q: Query<Topic>) {
    let all = q.clone().all().on(tx).await.unwrap();
    check(size_key, &all.len());
    check(
        first_key,
        &titles(&all).first().cloned().unwrap_or_default(),
    );
}

#[tokio::test]
async fn relations__test_finding_with_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    size_and_first(&tx, "L275", "L276", Topic::query().order(Topic::id)).await;
}

#[tokio::test]
async fn relations__test_finding_with_arel_assoc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query().order(raw_expr::<i64>("id").desc());
    size_and_first(&tx, "L293", "L294", topics).await;
}

#[tokio::test]
async fn relations__test_finding_with_reversed_arel_assoc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order(raw_expr::<i64>("id").asc())
        .reverse_order();
    size_and_first(&tx, "L305", "L306", topics).await;
}

#[tokio::test]
async fn relations__test_reverse_order_with_function() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::query()
        .order(raw_expr::<String>("lower(title)"))
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L311", &first.title);
}

#[tokio::test]
async fn relations__test_reverse_arel_assoc_order_with_function() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::query()
        .order(raw_expr::<String>("lower(title)").asc())
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L321", &first.title);
}

#[tokio::test]
async fn relations__test_reverse_order_with_function_other_predicates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::query()
        .order(raw_expr::<String>("author_name, length(title), id"))
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L326", &first.title);
    let first = Topic::query()
        .order(raw_expr::<String>("length(author_name), id, length(title)"))
        .reverse_order()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L328", &first.title);
}

#[tokio::test]
async fn relations__test_finding_with_order_concatenated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    size_and_first(
        &tx,
        "L430",
        "L431",
        Topic::query().order(Topic::author_name).order(Topic::title),
    )
    .await;
}

#[tokio::test]
async fn relations__test_finding_with_reorder() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query()
        .order(Topic::author_name)
        .order(Topic::title)
        .reorder(Topic::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L449", &titles(&topics));
}

#[tokio::test]
async fn relations__test_finding_with_order_and_take() {
    let cx = Cx::new(&["entrants", "courses"]).await;
    let tx = cx.tx().await;
    let entrants = Entrant::query()
        .order(Entrant::id.asc())
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L472", &entrants.len());
    check("L473", &entrants.first().map(|e| e.name.clone()));
}

#[tokio::test]
async fn relations__test_finding_with_order_limit_and_offset() {
    let cx = Cx::new(&["entrants", "courses"]).await;
    let tx = cx.tx().await;
    let q = Entrant::query().order(Entrant::id.asc()).limit(2);
    let rows = q.clone().offset(1).all().on(&tx).await.unwrap();
    check("L526", &rows.len());
    check("L527", &rows.first().map(|e| e.name.clone()));
    let rows = q.offset(2).all().on(&tx).await.unwrap();
    check("L530", &rows.len());
    check("L531", &rows.first().map(|e| e.name.clone()));
}
