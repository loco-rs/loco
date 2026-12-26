//! Values of a query with `includes`, as Rails 8.1.4.1 answers them: `pluck` and `pick` read the include through a
//! `LEFT JOIN`, `select` and `preload` do not.
use super::*;

#[model(table_name = "own_inc_posts")]
#[has_many(comments: IncComment, foreign_key = post_id)]
pub struct IncPost {
    pub id: Id<IncPost>,
    pub title: String,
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
        "CREATE TABLE own_inc_posts (id bigint PRIMARY KEY, title text NOT NULL)",
        "CREATE TABLE own_inc_comments (id bigint PRIMARY KEY, post_id bigint NOT NULL, body text NOT NULL)",
        "CREATE TABLE own_inc_likes (id bigint PRIMARY KEY, comment_id bigint NOT NULL)",
        "CREATE TABLE own_inc_pictures (id bigint PRIMARY KEY, name text NOT NULL, imageable_type text NOT NULL, imageable_id bigint NOT NULL)",
        "INSERT INTO own_inc_posts VALUES (1, 'a'), (2, 'b'), (3, 'c')",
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
