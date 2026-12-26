//! The cache key of a query that selects or loads more than its rows.
use super::*;

#[model(table_name = "posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}

#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}

async fn posts(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE posts (id bigint PRIMARY KEY, title text NOT NULL, updated_at timestamp NOT NULL)",
            "CREATE TABLE comments (id bigint PRIMARY KEY, post_id bigint NOT NULL, updated_at timestamp NOT NULL)",
            "INSERT INTO posts VALUES (1, 'a', '2020-01-01 00:00:00'), (2, 'b', '2020-01-02 00:00:00')",
            "INSERT INTO comments VALUES (1, 1, '2021-01-01 00:00:00'), (2, 1, '2021-01-03 00:00:00'), (3, 2, '2022-01-01 00:00:00')",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

#[tokio::test]
async fn an_order_by_a_selected_name_has_a_key() {
    for db in posts("own_qca_alias").await {
        let named = Post::query()
            .select(loco_orm::sql::raw_expr::<String>("title AS label"))
            .order(loco_orm::sql::raw_expr::<String>("label DESC"));
        let key = named.clone().limit(1).cache_key().on(&db).await.unwrap();
        assert!(key.ends_with("-1-20200102000000000000"), "{key}");
        let key = named.limit(5).cache_key().on(&db).await.unwrap();
        assert!(key.ends_with("-2-20200102000000000000"), "{key}");
    }
}

#[tokio::test]
async fn rows_with_what_they_loaded_have_the_key_of_the_query() {
    for db in posts("own_qca_loaded").await {
        let comments = Comment::query()
            .eager_load(Comment::post)
            .filter(Post::title.eq("a"));
        let loaded = comments.clone().load_keyed().on(&db).await.unwrap();
        assert_eq!(loaded.rows().len(), 2);
        assert_eq!(loaded.rows()[0].post().title, "a");
        let key = loaded.cache_key();
        assert!(key.ends_with("-2-20210103000000000000"), "{key}");
        assert_eq!(key, comments.cache_key().on(&db).await.unwrap());
    }
}

#[tokio::test]
async fn a_preloaded_association_has_the_key_of_its_query() {
    for db in posts("own_qca_preloaded").await {
        let all = Post::query().includes(Post::comments).order(Post::id);
        for post in all.all().on(&db).await.unwrap() {
            let query = post.related(Post::comments);
            let sent = query.cache_key().on(&db).await.unwrap();
            let log = support::statements(&db);
            let key = query.keyed(post.comments(), db.dialect()).unwrap();
            assert_eq!(key.cache_key(), sent);
            let none = query.keyed([], db.dialect()).unwrap().cache_key();
            assert!(none.ends_with("-0"), "{none}");
            assert_eq!(log.all().len(), 0);
        }
    }
}
