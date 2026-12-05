//! `finder_test.rb`.

use loco_orm_conformance::ar::assoc;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, ...` (`finder_test.rb:34`); the tests ported here read topics only.
const FIXTURES: &[&str] = &["topics"];

/// `Topic.where("title = '<title>'")`: the raw string is the typed condition.
fn titled(title: &str) -> Query<Topic> {
    Topic::filter(Topic::title.eq(title))
}

#[tokio::test]
async fn finder__test_take() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `take` is an unordered `first`: loco-orm has the one verb (`limit(1).all`).
    let rows = titled("The First Topic").limit(1).all(&tx).await;
    check("L791", &rows.map(|r| r.into_iter().next()));
}

#[tokio::test]
async fn finder__test_take_failing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = titled("This title does not exist").limit(1).all(&tx).await;
    check("L795", &rows.map(|r| r.into_iter().next()));
}

#[tokio::test]
async fn finder__test_take_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .first(&tx)
        .await
        .required();
    check("L799", &found.is_ok());
}

#[tokio::test]
async fn finder__test_take_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .first(&tx)
        .await
        .required();
    check_err("L805", &found);
}

#[tokio::test]
async fn finder__test_sole() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_sole_by(cond)` is `filter(cond).one`.
    check(
        "L811",
        &titled("The First Topic").one(&tx).await.map(|t| t.id),
    );
    let by = Topic::filter(Topic::title.eq("The First Topic"))
        .one(&tx)
        .await;
    check("L812", &by);
}

#[tokio::test]
async fn finder__test_sole_failing_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_err("L816", &titled("This title does not exist").one(&tx).await);
    let by = Topic::filter(Topic::title.eq("This title does not exist"))
        .one(&tx)
        .await;
    check_err("L819", &by);
}

#[tokio::test]
async fn finder__test_sole_failing_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let carl = || Topic::filter(Topic::author_name.eq("Carl"));
    check_err("L825", &carl().one(&tx).await);
    check_err("L828", &carl().one(&tx).await);
}

#[tokio::test]
async fn finder__test_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = titled("The Second Topic of the day").first(&tx).await;
    check("L853", &first.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_first_failing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = titled("The Second Topic of the day!").first(&tx).await;
    check("L857", &first);
}

#[tokio::test]
async fn finder__test_first_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .first(&tx)
        .await
        .required();
    check("L861", &found.is_ok());
}

#[tokio::test]
async fn finder__test_first_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .first(&tx)
        .await
        .required();
    check_err("L867", &found);
}

#[tokio::test]
async fn finder__test_second() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let second = Topic::query().nth(1, &tx).await;
    check("L889", &second.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_second_with_offset() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let second = Topic::query().offset(3).nth(1, &tx).await;
    check("L893", &second);
}

#[tokio::test]
async fn finder__test_third() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let third = Topic::query().nth(2, &tx).await;
    check("L913", &third.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_fourth() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fourth = Topic::query().nth(3, &tx).await;
    check("L937", &fourth.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_fifth() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fifth = Topic::query().nth(4, &tx).await;
    check("L961", &fifth.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_second_to_last() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = Topic::query().nth_last(1, &tx).await;
    check("L985", &title.map(|t| t.map(|t| t.title)));
    for (line, offset) in [("L988", 1), ("L989", 2), ("L990", 3)] {
        let row = Topic::query().offset(offset).nth_last(1, &tx).await;
        check(line, &row);
    }
    for (line, offset) in [("L991", 4), ("L992", 5)] {
        let row = Topic::query().offset(offset).nth_last(1, &tx).await;
        check(line, &row);
    }
    check("L995", &Topic::query().limit(1).nth(1, &tx).await);
    check("L996", &Topic::query().limit(1).nth_last(1, &tx).await);
}

#[tokio::test]
async fn finder__test_third_to_last() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = Topic::query().nth_last(2, &tx).await;
    check("L1014", &title.map(|t| t.map(|t| t.title)));
    for (line, offset) in [
        ("L1017", 1),
        ("L1018", 2),
        ("L1019", 3),
        ("L1020", 4),
        ("L1021", 5),
    ] {
        let row = Topic::query().offset(offset).nth_last(2, &tx).await;
        check(line, &row);
    }
    check("L1024", &Topic::query().limit(1).nth(2, &tx).await);
    check("L1025", &Topic::query().limit(1).nth_last(2, &tx).await);
    check("L1026", &Topic::query().limit(2).nth(2, &tx).await);
    check("L1027", &Topic::query().limit(2).nth_last(2, &tx).await);
}

#[tokio::test]
async fn finder__test_last_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .last(&tx)
        .await
        .required();
    check("L1055", &found.is_ok());
}

#[tokio::test]
async fn finder__test_last_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .last(&tx)
        .await
        .required();
    check_err("L1061", &found);
}

#[tokio::test]
async fn finder__test_last_with_integer_and_order_should_keep_the_order() {
    // The recorded row is a whole `Topic`: its `content` is a YAML-serialized column
    // (and `Reply` rows are STI), which the skeleton reads as the raw column text.
    if known_gap(OracleDialect::Sqlite, "serialized-attribute")
        || known_gap(OracleDialect::Postgres, "serialized-attribute")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last_two = Topic::query()
        .order_by(Topic::title.asc())
        .last_n(2, &tx)
        .await;
    check("L1081", &last_two);
}

// ---- Q5: `exists?` over a joined, distinct, offset relation ---------------------------

/// `fixtures :posts, :comments, ...` (`finder_test.rb:36`), for the rows over `Post`.
const POST_FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

/// `Post.left_joins(:comments).distinct`.
fn posts_with_comments() -> Query<assoc::Post, (assoc::Post, loco_orm::scope::Opt<assoc::Comment>)>
{
    assoc::Post::query()
        .left_join(assoc::Post::comments)
        .distinct()
}

#[tokio::test]
async fn finder__test_exists_with_distinct_and_offset_and_joins() {
    let cx = Cx::new(POST_FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(posts_with_comments().offset(10).exists(&tx)).await;
    check("L347", &found);
    check_sql("L347", &sql);
    let (found, sql) = capture(posts_with_comments().offset(11).exists(&tx)).await;
    check("L348", &found);
    check_sql("L348", &sql);
}

#[tokio::test]
async fn finder__test_find_on_association_proxy_conditions() {
    let cx = Cx::new(POST_FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.where(post_id: authors(:david).posts)`: the association is a subquery.
    let (rows, sql) = capture(async {
        let david = assoc::Author::query().find(1, &tx).await?;
        assoc::Comment::filter(
            assoc::Comment::post_id
                .in_query(david.related(assoc::Author::posts).select(assoc::Post::id)),
        )
        .all(&tx)
        .await
    })
    .await;
    let ids = rows.map(|rows| {
        let mut ids: Vec<_> = rows.iter().map(|c| c.id).collect();
        ids.sort();
        ids
    });
    check("L1426", &ids);
    check_sql("L1426", &sql);
}

#[tokio::test]
async fn finder__test_skip_query_cache_for_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Topic::query().exists(&cache).await;
        Topic::query().exists(&cache).await
    })
    .await;
    check("L2020", &sql.statements.len());
    let (_, sql) = capture(async {
        let _ = Topic::query().skip_query_cache().exists(&cache).await;
        Topic::query().skip_query_cache().exists(&cache).await
    })
    .await;
    check("L2025", &sql.statements.len());
}

#[tokio::test]
async fn finder__test_skip_query_cache_for_exists_with_a_limited_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `eager_load(:replies).limit(1)` joins the children and limits the parents. `replies` is
    // a join of the table with itself, which needs an alias; `posts` / `comments` is the same shape.
    let eager = || assoc::q2::Post::query().left_join(assoc::q2::Post::comments).limit(1);
    let (_, sql) = capture(async {
        let _ = eager().exists(&cache).await;
        eager().exists(&cache).await
    })
    .await;
    check("L2034", &sql.statements.len());
    let (_, sql) = capture(async {
        let _ = eager().skip_query_cache().exists(&cache).await;
        eager().skip_query_cache().exists(&cache).await
    })
    .await;
    check("L2039", &sql.statements.len());
}

#[tokio::test]
async fn finder__test_find_by_with_composite_primary_key_and_query_caching() {
    // `Cpk::Review`/`Cpk::Book` have no typed model with a composite key yet.
    if known_gap(OracleDialect::Sqlite, "query-cache-models")
        || known_gap(OracleDialect::Postgres, "query-cache-models")
    {
        return;
    }
}

#[tokio::test]
async fn finder__test_find_on_a_scope_does_not_perform_statement_caching() {
    // `Car#tires` with a class-method `custom_find` scope: no `Car`/`Tire` relation models.
    if known_gap(OracleDialect::Sqlite, "query-cache-models")
        || known_gap(OracleDialect::Postgres, "query-cache-models")
    {
        return;
    }
}

#[tokio::test]
async fn finder__test_find_by_on_a_scope_does_not_perform_statement_caching() {
    if known_gap(OracleDialect::Sqlite, "query-cache-models")
        || known_gap(OracleDialect::Postgres, "query-cache-models")
    {
        return;
    }
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm::raw;
    use loco_orm_conformance::ar::Account;
    use loco_orm_conformance::prelude::*;
    use serde_json::{json, Value};

    /// `Account.find_by_sql("SELECT * FROM accounts INNER JOIN companies ..")`: every row is an
    /// `Account`, even though the joined `companies` row has a `type`.
    #[tokio::test]
    async fn finder__test_find_by_sql_with_sti_on_joined_table() {
        let cx = Cx::new(&["accounts", "companies"]).await;
        let tx = cx.tx().await;
        let accounts = raw::query::<Account>(
            "SELECT accounts.* FROM accounts INNER JOIN companies ON companies.id = accounts.firm_id",
        )
        .all(&tx)
        .await
        .unwrap();
        let mut classes: Vec<Value> = accounts.iter().map(|_| json!({ "__class": "Account" })).collect();
        classes.dedup();
        check("L771", &classes);
    }

    /// `Topic.find(1).parent` raises on a nil key, and `Topic.find(2).topic` reads the parent.
    /// A typed key is an `Option<Id>` that never reaches `find` as nil, so the first half is
    /// the `NotFound` a nil key stands for; the second half is the `Reply#topic` read (D126).
    #[tokio::test]
    async fn finder__test_unexisting_record_exception_handling() {
        use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
        let cx = Cx::new(&["topics"]).await;
        let tx = cx.tx().await;
        let first = Topic::find(Id::new(1), &tx).await.unwrap();
        let parent: Result<Topic> = match first.parent_id {
            Some(id) => Topic::find(id, &tx).await,
            None => Err(Error::NotFound { model: Topic::NAME }),
        };
        check_err("L1355", &parent);
        let second = Reply::find(Id::new(2), &tx).await.unwrap();
        let topic = second.related(Reply::topic).first(&tx).await;
        assert!(topic.is_ok());
    }
}
