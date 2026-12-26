//! Values of a query with `includes`, as Rails 8.1.4.1 answers them: `pluck` and `pick` read the include through a
//! `LEFT JOIN`, `select` and `preload` do not.
use loco_orm::raw;

use super::*;

#[model(table_name = "own_inc_posts")]
#[has_many(comments: IncComment, foreign_key = post_id)]
pub struct IncPost {
    pub id: Id<IncPost>,
    pub title: String,
    pub rank: i64,
}

#[model(table_name = "own_inc_comments")]
#[belongs_to(post: IncPost)]
#[has_many(likes: IncLike, foreign_key = comment_id)]
pub struct IncComment {
    pub id: Id<IncComment>,
    pub post_id: Id<IncPost>,
    pub body: String,
}

#[model(table_name = "own_inc_likes")]
pub struct IncLike {
    pub id: Id<IncLike>,
    pub comment_id: Id<IncComment>,
}

#[model(table_name = "own_inc_pictures")]
pub struct IncPicture {
    pub id: Id<IncPicture>,
    pub name: String,
    #[polymorphic(IncPost)]
    pub imageable: IncImageable,
}

/// Posts `a` (two comments, the first with two likes), `b` (one comment) and `c` (none).
async fn seeded(options: loco_orm::ConnectOptions) -> Db {
    let db = Db::connect_with(options).await.unwrap();
    for sql in [
        "CREATE TABLE own_inc_posts (id bigint PRIMARY KEY, title text NOT NULL, rank bigint NOT NULL)",
        "CREATE TABLE own_inc_comments (id bigint PRIMARY KEY, post_id bigint NOT NULL, body text NOT NULL)",
        "CREATE TABLE own_inc_likes (id bigint PRIMARY KEY, comment_id bigint NOT NULL)",
        "CREATE TABLE own_inc_pictures (id bigint PRIMARY KEY, name text NOT NULL, imageable_type text NOT NULL, imageable_id bigint NOT NULL)",
        "INSERT INTO own_inc_posts VALUES (1, 'a', 1), (2, 'b', 2), (3, 'c', 3)",
        "INSERT INTO own_inc_comments VALUES (1, 1, 'a1'), (2, 1, 'a2'), (3, 2, 'b1')",
        "INSERT INTO own_inc_likes VALUES (1, 1), (2, 1)",
        "INSERT INTO own_inc_pictures VALUES (1, 'p', 'IncPost', 1)",
    ] {
        run(&db, sql).await;
    }
    db
}

#[tokio::test]
async fn a_pluck_joins_what_the_query_includes() {
    for options in targets("own_qb_included").await {
        let db = seeded(options).await;
        let posts = || IncPost::query().order(IncPost::id.asc());
        let with = || posts().includes(IncPost::comments);

        assert_eq!(
            with().pluck(IncPost::title).on(&db).await.unwrap(),
            ["a", "a", "b", "c"]
        );
        let nested = posts().includes(IncPost::comments.includes(IncComment::likes));
        assert_eq!(
            nested.pluck(IncPost::title).on(&db).await.unwrap(),
            ["a", "a", "a", "b", "c"]
        );
        assert_eq!(
            with()
                .distinct()
                .pluck((IncPost::title, IncPost::id))
                .on(&db)
                .await
                .unwrap()
                .len(),
            3
        );
        // One row for each comment: a `belongs_to` repeats nothing, and its limit counts the rows.
        assert_eq!(
            IncComment::query()
                .order(IncComment::id.asc())
                .includes(IncComment::post)
                .limit(2)
                .pluck(IncComment::body)
                .on(&db)
                .await
                .unwrap(),
            ["a1", "a2"]
        );

        // `select` answers one row for each post, as Rails' `includes(:comments).select(:title)` does.
        assert_eq!(
            with().select(IncPost::title).all().on(&db).await.unwrap(),
            ["a", "b", "c"]
        );
        db.close().await;
    }
}

#[tokio::test]
async fn a_limit_of_a_joined_pluck_counts_the_parents() {
    for options in targets("own_qb_included_limit").await {
        let db = seeded(options).await;
        let posts = || IncPost::query().order(IncPost::id.asc());
        let with = || posts().includes(IncPost::comments);
        let titles = |query: Vec<String>| query.join(" ");

        assert_eq!(
            titles(with().limit(1).pluck(IncPost::title).on(&db).await.unwrap()),
            "a a"
        );
        assert_eq!(
            titles(
                with()
                    .limit(2)
                    .offset(1)
                    .pluck(IncPost::title)
                    .on(&db)
                    .await
                    .unwrap()
            ),
            "b c"
        );
        assert_eq!(
            titles(with().limit(0).pluck(IncPost::title).on(&db).await.unwrap()),
            ""
        );
        let eager = posts().eager_load(IncPost::comments).limit(1);
        assert_eq!(
            titles(eager.pluck(IncPost::title).on(&db).await.unwrap()),
            "a a"
        );
        // `joins` alone limits the joined rows.
        let joined = posts().joins(IncPost::comments).limit(1);
        assert_eq!(
            titles(joined.pluck(IncPost::title).on(&db).await.unwrap()),
            "a"
        );
        assert_eq!(
            with()
                .offset(1)
                .pick(IncPost::title)
                .on(&db)
                .await
                .unwrap()
                .as_deref(),
            Some("b")
        );
        db.close().await;
    }
}

#[tokio::test]
async fn a_preload_is_never_joined() {
    for options in targets("own_qb_included_preload").await {
        let db = seeded(options).await;
        let posts = IncPost::query()
            .order(IncPost::id.asc())
            .preload(IncPost::comments);
        assert_eq!(
            posts.clone().pluck(IncPost::title).on(&db).await.unwrap(),
            ["a", "b", "c"]
        );
        let referring = posts.references(IncPost::comments);
        assert!(!referring.eager_loading());
        assert!(!referring
            .to_sql(db.dialect())
            .unwrap()
            .contains("own_inc_comments"));
        assert_eq!(referring.all().on(&db).await.unwrap().len(), 3);

        assert_eq!(
            IncPicture::query()
                .preload(IncPicture::imageable)
                .pluck(IncPicture::name)
                .on(&db)
                .await
                .unwrap(),
            ["p"]
        );
        db.close().await;
    }
}

/// What no join can read is an error, not the rows of another query.
#[tokio::test]
async fn a_pluck_refuses_an_include_that_cannot_be_joined() {
    for options in targets("own_qb_included_refused").await {
        let db = seeded(options).await;
        let error = IncPicture::query()
            .includes(IncPicture::imageable)
            .pluck(IncPicture::name)
            .on(&db)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("Cannot eagerly load the polymorphic association :imageable"),
            "{error}"
        );
        let error = IncPost::query()
            .includes(IncPost::comments.filter(IncComment::body.eq("a1")))
            .pluck(IncPost::title)
            .on(&db)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("`pluck` reads `includes(comments)`"),
            "{error}"
        );
        db.close().await;
    }
}

/// Every terminal of a query with a condition on the included table reads it through the join (Rails
/// `eager_loading?`). The answers are those of Rails 8.1.4.1 for the same rows.
#[tokio::test]
async fn every_terminal_joins_a_referenced_include() {
    for options in targets("own_qb_included_every").await {
        let db = seeded(options).await;
        let unordered = || {
            IncPost::query()
                .includes(IncPost::comments)
                .references(IncPost::comments)
                .filter(raw::condition("own_inc_comments.id > 0"))
        };
        let q = || unordered().order(IncPost::id.asc());
        let one = Some("a".to_owned());
        let title = |post: &IncPost| post.title.clone();

        let first = q().first().on(&db).await.unwrap().unwrap();
        assert_eq!((title(&first), first.comments().len()), ("a".into(), 2));
        assert_eq!(title(&q().last().on(&db).await.unwrap().unwrap()), "b");
        assert_eq!(title(&q().find(1).on(&db).await.unwrap()), "a");
        assert!(q().find(3).on(&db).await.is_err());
        assert_eq!(q().take().on(&db).await.unwrap().map(|p| title(&p)), one);
        assert_eq!(q().count().on(&db).await.unwrap(), 2);
        assert_eq!(q().size().on(&db).await.unwrap(), 2);
        assert_eq!(q().limit(1).size().on(&db).await.unwrap(), 1);
        assert_eq!(q().limit(5).offset(1).count().on(&db).await.unwrap(), 1);
        assert!(q().exists().on(&db).await.unwrap());
        assert!(!q().is_empty().on(&db).await.unwrap());
        assert!(q().contains(2).on(&db).await.unwrap());
        assert!(!q().contains(3).on(&db).await.unwrap());
        assert!(q().many().on(&db).await.unwrap());
        assert!(!q()
            .filter(IncPost::title.eq("a"))
            .many()
            .on(&db)
            .await
            .unwrap());
        assert!(q().limit(1).exactly_one().on(&db).await.unwrap());
        assert_eq!(q().ids().on(&db).await.unwrap(), [Id::new(1), Id::new(2)]);
        assert_eq!(q().limit(2).ids().on(&db).await.unwrap().len(), 2);
        assert_eq!(
            q().pluck(IncPost::title).on(&db).await.unwrap(),
            ["a", "a", "b"]
        );
        let page = q().paginate(1, 1).on(&db).await.unwrap();
        assert_eq!((page.items.len(), page.total_items), (1, 2));

        let rank = IncPost::rank;
        assert_eq!(q().sum(rank).on(&db).await.unwrap(), Some(4));
        assert_eq!(q().limit(1).sum(rank).on(&db).await.unwrap(), Some(2));
        assert_eq!(q().maximum(rank).on(&db).await.unwrap(), Some(2));
        let average = q().average(rank).on(&db).await.unwrap().unwrap();
        assert!((average - 4.0 / 3.0).abs() < 1e-9);

        let mut seen = Vec::new();
        unordered()
            .batch_size(1)
            .find_each(|post| {
                seen.push((title(&post), post.comments().len()));
                async { Ok(()) }
            })
            .on(&db)
            .await
            .unwrap();
        assert_eq!(seen, [("a".to_owned(), 2), ("b".to_owned(), 1)]);
        let batches = unordered()
            .batch_size(1)
            .in_batches()
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(batches.len(), 2);
        for batch in batches {
            assert_eq!(batch.relation().all().on(&db).await.unwrap().len(), 1);
        }

        let walk = || unordered().batch_size(1).in_batches();
        assert_eq!(walk().record_count().on(&db).await.unwrap(), 2);
        assert_eq!(walk().batch_count().on(&db).await.unwrap(), 2);

        // The comment with two likes is one comment.
        let liked = IncComment::query()
            .includes(IncComment::likes)
            .references(IncComment::likes)
            .filter(raw::condition("own_inc_likes.id > 0"))
            .group_by_relation(IncComment::post);
        let liked = liked.on(&db).await.unwrap();
        assert_eq!(liked.len(), 1);
        assert_eq!(liked[0].0.as_ref().map(title), one);
        assert_eq!(liked[0].1, 1);

        let grouped = || unordered().group(IncPost::title);
        let counts = grouped().count().on(&db).await.unwrap();
        assert_eq!((counts["a"], counts["b"], counts.len()), (1, 1, 2));
        let sums = grouped().sum(rank).on(&db).await.unwrap();
        assert_eq!((sums["a"], sums["b"]), (Some(2), Some(2)));

        let nested = || {
            IncPost::query()
                .includes(IncPost::comments.includes(IncComment::likes))
                .filter(raw::condition("own_inc_likes.id > 0"))
                .references(IncComment::likes)
        };
        assert_eq!(nested().count().on(&db).await.unwrap(), 1);
        assert_eq!(nested().sum(rank).on(&db).await.unwrap(), Some(2));
        let post = nested().first().on(&db).await.unwrap().unwrap();
        assert_eq!(post.comments().len(), 1);
        assert_eq!(post.comments()[0].likes().len(), 2);

        let changed = unordered().change().set(IncPost::title, "u").update_all();
        assert_eq!(changed.on(&db).await.unwrap(), 2);
        let gone = q().destroy_all().on(&db).await.unwrap();
        assert_eq!(gone.len(), 2);
        assert_eq!(IncPost::query().count().on(&db).await.unwrap(), 1);
        db.close().await;
    }
}

/// A calculation on a column joins what the query includes, referenced or not (Rails `has_include?`); `count` does not.
#[tokio::test]
async fn a_calculation_joins_what_the_query_includes() {
    for options in targets("own_qb_included_sum").await {
        let db = seeded(options).await;
        let with = || IncPost::query().includes(IncPost::comments);
        let rank = IncPost::rank;
        assert_eq!(with().sum(rank).on(&db).await.unwrap(), Some(7));
        let limited = with().order(IncPost::id.asc()).limit(1);
        assert_eq!(limited.sum(rank).on(&db).await.unwrap(), Some(2));
        assert_eq!(with().count().on(&db).await.unwrap(), 3);
        let sums = with().group(IncPost::title).sum(rank).on(&db).await;
        let sums = sums.unwrap();
        assert_eq!(
            (sums["a"], sums["b"], sums["c"]),
            (Some(2), Some(2), Some(3))
        );
        let counts = with().group(IncPost::title).count().on(&db).await.unwrap();
        assert_eq!((counts["a"], counts["b"], counts["c"]), (1, 1, 1));
        let separate = IncPost::query().preload(IncPost::comments);
        assert_eq!(separate.sum(rank).on(&db).await.unwrap(), Some(6));

        let gone = with()
            .references(IncPost::comments)
            .filter(raw::condition("own_inc_comments.id > 0"))
            .delete_all();
        assert_eq!(gone.on(&db).await.unwrap(), 2);
        db.close().await;
    }
}
