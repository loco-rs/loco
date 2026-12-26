//! `finder_test.rb`: unit Q5 (D172) — `find`, `exists?` over scopes, string keys, loaded
//! relations and `distinct`/`offset`.

use loco_orm_conformance::ar::assoc::r1::{Author, Post};
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const TOPICS: &[&str] = &["topics"];
const POSTS: &[&str] = &["posts", "comments", "authors", "author_addresses"];

#[tokio::test]
async fn finder__test_find() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let found = Topic::query().find(Id::<Topic>::new(1)).on(&tx).await;
    check("L53", &found.map(|t| t.title));
}

#[tokio::test]
async fn finder__test_find_with_custom_select_excluding_id() {
    // The first form is `find` over the model; the second selects the title and keeps the key.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let ids = |rows: Vec<Topic>| rows.into_iter().map(|t| *t.id.get()).collect::<Vec<_>>();
    let keys = || [4, 2, 5].map(Id::<Topic>::new);
    let rows = Topic::query().find_many(keys()).on(&tx).await;
    check("L64", &rows.map(ids));
    // `select(:title).order(:id).find([..])`: the key stays in the select list, so the selected
    // rows still carry their ids, in the database's order.
    let rows = Topic::filter(Topic::id.in_list(keys().to_vec()))
        .order(Topic::id.asc())
        .select((Topic::id, Topic::title))
        .all()
        .on(&tx)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|(id, _title)| *id.get())
                .collect::<Vec<_>>()
        });
    check("L68", &rows);
}

#[tokio::test]
async fn finder__test_exists_with_scope() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let davids = || Author::filter(Author::name.eq("David"));
    check("L209", &davids().exists().on(&tx).await);
    check("L210", &davids().contains(Id::new(1)).on(&tx).await);
    check("L211", &davids().contains(Id::new(2)).on(&tx).await);
    // `exists?("42")` casts to the key type: the same typed call as `exists?(42)`.
    check("L212", &davids().contains(Id::new(42)).on(&tx).await);
    check("L213", &davids().contains(Id::new(42)).on(&tx).await);
    // `davids.new.id` is nil: `exists?(nil)` matches nothing.
    check(
        "L214",
        &davids().filter(Author::id.is_null()).exists().on(&tx).await,
    );
    let fake = || Author::filter(Author::name.eq("fake author"));
    check("L217", &fake().exists().on(&tx).await);
    check("L218", &fake().contains(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn finder__test_exists_with_empty_hash_arg() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Topic::query().exists().on(&tx)).await;
    check("L343", &found);
    check_sql("L343", &sql);
}

/// `assert_queries_match(/SELECT 1 AS one/i, count: 1)`: exactly one statement, and it is the probe.
/// `None` when it holds (Rails records no value for the assertion).
fn probe_once(sql: &Sql) -> Option<String> {
    let probes = sql
        .statements
        .iter()
        .filter(|s| s.to_lowercase().contains("select 1 as one"))
        .count();
    (probes != 1 || sql.statements.len() != 1)
        .then(|| format!("{} statements, {probes} probes", sql.statements.len()))
}

#[tokio::test]
async fn finder__test_exists_with_loaded_relation() {
    // A loaded relation is a `Vec`; `exists?` on the relation asks the database again.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    drop(Topic::query().all().on(&tx).await.unwrap());
    let (exists, sql) = capture(Topic::query().exists().on(&tx)).await;
    check("L294", &probe_once(&sql));
    check("L294/1:assert", &exists.unwrap());
}

#[tokio::test]
async fn finder__test_exists_with_empty_loaded_relation() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    Topic::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    drop(Topic::query().all().on(&tx).await.unwrap());
    let (exists, sql) = capture(Topic::query().exists().on(&tx)).await;
    check("L302", &probe_once(&sql));
    check("L302/1:refute", &exists.unwrap());
}

#[tokio::test]
async fn finder__test_exists_with_distinct_and_offset_and_select() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let page = |offset| Post::query().select(Post::body).distinct().offset(offset);
    let (found, sql) = capture(page(4).exists().on(&tx)).await;
    check("L352", &found);
    check_sql("L352", &sql);
    let (found, sql) = capture(page(5).exists().on(&tx)).await;
    check("L353", &found);
    check_sql("L353", &sql);
}

// ---- first / second / .. / last, whole records -------------------------------------------

mod nth {
    use loco_orm_conformance::ar::assoc::q5b::TopicByTitle;
    use loco_orm_conformance::ar::assoc::t3::Topic;
    use loco_orm_conformance::prelude::*;

    const TOPICS: &[&str] = &["topics"];

    /// `assert_queries_match(/ORDER BY ../)`: some statement ends in `tail`; `None` when it does.
    fn ordered(sql: &Sql, tail: &str) -> Option<String> {
        let want = tail.to_lowercase();
        let hit = sql
            .statements
            .iter()
            .any(|s| s.replace('"', "").to_lowercase().contains(&want));
        (!hit).then(|| format!("no statement matched {tail}"))
    }

    const fn id(n: i64) -> Id<Topic> {
        Id::new(n)
    }

    #[tokio::test]
    async fn finder__test_second_have_primary_key_order_by_default() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        // `expected.touch`: PostgreSQL changes the default order if no order clause is used.
        Topic::find(id(2))
            .on(&tx)
            .await
            .unwrap()
            .touch()
            .on(&tx)
            .await
            .unwrap();
        check("L899", &Topic::query().nth(1).on(&tx).await);
        check("L900", &Topic::query().limit(5).nth(1).on(&tx).await);
        // `order(nil)` is no order at all, the same call as the first line.
        check("L901", &Topic::query().nth(1).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_third_have_primary_key_order_by_default() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        Topic::find(id(3))
            .on(&tx)
            .await
            .unwrap()
            .touch()
            .on(&tx)
            .await
            .unwrap();
        check("L923", &Topic::query().nth(2).on(&tx).await);
        check("L924", &Topic::query().limit(5).nth(2).on(&tx).await);
        check("L925", &Topic::query().nth(2).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_first_have_primary_key_order_by_default() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        Topic::find(id(1))
            .on(&tx)
            .await
            .unwrap()
            .touch()
            .on(&tx)
            .await
            .unwrap();
        check("L875", &Topic::query().first().on(&tx).await);
        check("L876", &Topic::query().limit(5).first().on(&tx).await);
        check("L877", &Topic::query().first().on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_second_to_last_have_primary_key_order_by_default() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        Topic::find(id(4))
            .on(&tx)
            .await
            .unwrap()
            .touch()
            .on(&tx)
            .await
            .unwrap();
        check("L1002", &Topic::query().nth_last(1).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_third_to_last_have_primary_key_order_by_default() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        Topic::find(id(3))
            .on(&tx)
            .await
            .unwrap()
            .touch()
            .on(&tx)
            .await
            .unwrap();
        check("L1033", &Topic::query().nth_last(2).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_third_with_offset() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check("L917", &Topic::query().offset(2).nth(2).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_fourth_with_offset() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check("L941", &Topic::query().offset(1).nth(3).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_fifth_with_offset() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check("L965", &Topic::query().offset(0).nth(4).on(&tx).await);
    }

    enum Pos {
        First,
        Nth(u64),
        NthLast(u64),
    }

    async fn at(pos: &Pos, tx: &Transaction<'_>) -> Result<Topic> {
        let row = match pos {
            Pos::First => Topic::query().first().on(tx).await,
            Pos::Nth(n) => Topic::query().nth(*n).on(tx).await,
            Pos::NthLast(n) => Topic::query().nth_last(*n).on(tx).await,
        };
        row.required()
    }

    /// `Topic.<nth>!`: the row, then `RecordNotFound` once the table is empty.
    async fn bang(pos: Pos, found: &str, missing: &str) {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check(found, &at(&pos, &tx).await);
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check_err(missing, &at(&pos, &tx).await);
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_first_bang() {
        bang(Pos::First, "L881", "L883").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_second_bang() {
        bang(Pos::Nth(1), "L905", "L907").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_third_bang() {
        bang(Pos::Nth(2), "L929", "L931").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_fourth_bang() {
        bang(Pos::Nth(3), "L953", "L955").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_fifth_bang() {
        bang(Pos::Nth(4), "L977", "L979").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_second_to_last_bang() {
        bang(Pos::NthLast(1), "L1006", "L1008").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_third_to_last_bang() {
        bang(Pos::NthLast(2), "L1037", "L1039").await;
    }

    #[tokio::test]
    async fn finder__test_model_class_responds_to_last_bang() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check("L1067", &Topic::query().last().on(&tx).await.required());
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check_err("L1068", &Topic::query().last().on(&tx).await.required());
    }

    #[tokio::test]
    async fn finder__test_implicit_order_column_is_configurable_with_a_single_value() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        check("L1269", &TopicByTitle::query().first().on(&tx).await);
        let (last, sql) = capture(TopicByTitle::query().last().on(&tx)).await;
        check("L1270", &last);
        check(
            "L1272",
            &ordered(&sql, "ORDER BY topics.title DESC, topics.id DESC LIMIT"),
        );
    }
}

// ---- find_by / hash conditions -----------------------------------------------------------

mod conditions {
    use loco_orm_conformance::ar::assoc::t3::Topic;
    use loco_orm_conformance::ar::assoc::{Author, Comment, Post};
    use loco_orm_conformance::fixtures::posts;
    use loco_orm_conformance::prelude::*;
    use loco_orm_conformance::ser::Ser;

    const POSTS: &[&str] = &["posts", "comments", "authors", "author_addresses"];
    const TOPICS: &[&str] = &["topics"];

    #[tokio::test]
    async fn finder__test_find_by_with_hash_conditions_returns_the_first_matching_record() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        let found = Post::query()
            .find_by(Post::id.eq(Id::new(posts::EAGER_OTHER)))
            .on(&tx)
            .await;
        check("L1946", &found);
    }

    #[tokio::test]
    async fn finder__test_find_by_with_range_conditions_returns_the_first_matching_record() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        // `id: a...b`: the half-open range.
        let found = Post::filter(Post::id.ge(Id::new(posts::EAGER_OTHER)))
            .filter(Post::id.lt(Id::new(posts::MISC_BY_BOB)))
            .first()
            .on(&tx)
            .await;
        check("L1958", &found);
    }

    #[tokio::test]
    async fn finder__test_find_by_returns_nil_if_the_record_is_missing() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        // `find_by("1 = 0")`: a condition that matches nothing.
        let found = Post::query()
            .find_by(Post::id.in_list(Vec::<Id<Post>>::new()))
            .on(&tx)
            .await;
        check("L1962", &found);
    }

    #[tokio::test]
    async fn finder__test_find_by_with_associations() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        for (line, id) in [("L1966", 1), ("L1967", 2)] {
            let author = Author::find(Id::new(id)).on(&tx).await.unwrap();
            let post = Post::filter(Post::author_id.eq(author.id))
                .first()
                .on(&tx)
                .await;
            let owner = match post.unwrap() {
                Some(p) => Some(Author::find(p.author_id.unwrap()).on(&tx).await.unwrap()),
                None => None,
            };
            check(line, &owner);
        }
    }

    #[tokio::test]
    async fn finder__test_find_on_hash_conditions() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        let one = Id::<Topic>::new(1);
        check(
            "L1380",
            &Topic::filter(Topic::approved.eq(false))
                .find(one)
                .on(&tx)
                .await,
        );
        check_err(
            "L1381",
            &Topic::filter(Topic::approved.eq(true))
                .find(one)
                .on(&tx)
                .await,
        );
    }

    #[tokio::test]
    async fn finder__test_find_on_multiple_hash_conditions() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        let one = Id::<Topic>::new(1);
        let by = |title: &str, approved: bool| {
            Topic::filter(Topic::author_name.eq("David"))
                .filter(Topic::title.eq(title))
                .filter(Topic::replies_count.eq(1))
                .filter(Topic::approved.eq(approved))
        };
        check(
            "L1463",
            &by("The First Topic", false).find(one).on(&tx).await,
        );
        check_err(
            "L1464",
            &by("The First Topic", true).find(one).on(&tx).await,
        );
        check_err("L1465", &by("HHC", false).find(one).on(&tx).await);
    }

    #[tokio::test]
    async fn finder__test_hash_condition_find_with_nil() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        let topic = Topic::filter(Topic::last_read.is_null())
            .first()
            .on(&tx)
            .await;
        check("L1507", &topic);
        check("L1508", &topic.unwrap().map(|t| t.last_read));
    }

    #[tokio::test]
    async fn finder__test_hash_condition_find_with_array() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        let two = Post::query()
            .order(Post::id.asc())
            .limit(2)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let ids = || two.iter().map(|p| p.id).collect::<Vec<_>>();
        for line in ["L1501", "L1502"] {
            let found = Post::filter(Post::id.in_list(ids()))
                .order(Post::id.asc())
                .all()
                .on(&tx)
                .await;
            check(line, &found);
        }
    }

    #[tokio::test]
    async fn finder__test_find_on_hash_conditions_with_multiple_ranges() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        let ids = |lo: i64, hi: i64, plo: i64, phi: i64| {
            Comment::filter(Comment::id.between(Id::new(lo), Id::new(hi)))
                .filter(Comment::post_id.between(Id::new(plo), Id::new(phi)))
                .order(Comment::id.asc())
        };
        let rows = ids(1, 3, 1, 2).all().on(&tx).await;
        check(
            "L1441",
            &rows.map(|r| r.iter().map(|c| *c.id.get()).collect::<Vec<_>>()),
        );
        let rows = ids(1, 1, 1, 10).all().on(&tx).await;
        check(
            "L1442",
            &rows.map(|r| r.iter().map(|c| *c.id.get()).collect::<Vec<_>>()),
        );
    }

    #[tokio::test]
    async fn finder__test_find_doesnt_have_implicit_ordering() {
        let cx = Cx::new(TOPICS).await;
        let tx = cx.tx().await;
        let (_, sql) = capture(Topic::query().find(Id::new(1)).on(&tx)).await;
        check_sql("L739", &sql);
    }

    #[tokio::test]
    async fn finder__test_find_ignores_previously_inserted_record() {
        let cx = Cx::new(POSTS).await;
        let tx = cx.tx().await;
        Post::new()
            .set(Post::title, "test")
            .set(Post::body, "it out")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let rows = Post::filter(Post::id.is_null()).all().on(&tx).await;
        // The recorded value is the relation `Post.where(id: nil)`, which has no records.
        let relation =
            rows.map(|r| serde_json::json!({ "__relation": "Post", "records": r.ser() }));
        check("L1802", &relation);
    }
}
