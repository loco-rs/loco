//! `adapter_test.rb`: `AdapterForeignKeyTest#test_disable_referential_integrity` and the
//! `AdapterTestWithoutTransaction` truncate / key-reset rows (D3201).
//!
//! `truncate` and `truncate_tables` are `DatabaseTasks::truncate_model` / `truncate_tables`
//! (one `TRUNCATE .. RESTART IDENTITY CASCADE` on PostgreSQL, `DELETE` with the key counter
//! reset on SQLite). The two key-reset rows are PostgreSQL only: Rails skips them where the
//! adapter has no `reset_pk_sequence!`.
use loco_orm::integrity::disable_referential_integrity;
use loco_orm::migrate::DatabaseTasks;
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::t4::Subscriber;
use loco_orm_conformance::models::{Author, AuthorAddress, Movy, Post};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :author_addresses` (`adapter_test.rb:447`).
const FIXTURES: &[&str] = &["posts", "authors", "author_addresses"];

#[tokio::test]
async fn adapter__test_disable_referential_integrity() {
    // `fixtures :fk_test_has_pk` (`adapter_test.rb:383`).
    let cx = Cx::isolated(&["fk_test_has_pk"]).await;
    let db = cx.db();
    // `insert_into_fk_test_has_fk` (fk_id 0), then `DELETE FROM fk_test_has_fk`, all in the block.
    let outcome: Result<Vec<i64>, loco_orm::Error> =
        disable_referential_integrity(db, async || {
            raw::execute("INSERT INTO fk_test_has_fk (fk_id) VALUES (0)")
                .run()
                .on(db)
                .await?;
            raw::execute("DELETE FROM fk_test_has_fk")
                .run()
                .on(db)
                .await?;
            Ok(Vec::new())
        })
        .await;
    // `assert_nothing_raised { disable_referential_integrity { .. } }`: the block ran to its end.
    check_held("L422", &["assert_nothing_raised"], outcome.is_ok());
}

#[tokio::test]
async fn adapter__test_truncate() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    check("L467", &Post::query().count().on(db).await.unwrap());
    DatabaseTasks::truncate_model::<Post>(db).await.unwrap();
    check("L471", &Post::query().count().on(db).await.unwrap());
}

#[tokio::test]
async fn adapter__test_truncate_tables() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    check("L490", &Post::query().count().on(db).await.unwrap());
    check("L491", &Author::query().count().on(db).await.unwrap());
    check(
        "L492",
        &AuthorAddress::query().count().on(db).await.unwrap(),
    );
    DatabaseTasks::truncate_tables(db, &[AuthorAddress::TABLE, Author::TABLE, Post::TABLE])
        .await
        .unwrap();
    check("L496", &Post::query().count().on(db).await.unwrap());
    check("L497", &Author::query().count().on(db).await.unwrap());
    check(
        "L498",
        &AuthorAddress::query().count().on(db).await.unwrap(),
    );
}

#[tokio::test]
async fn adapter__test_reset_empty_table_with_custom_pk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    // A row first, so that the sequence has moved and only the reset takes it back.
    Movy::new()
        .set(Movy::name, "terminator")
        .create()
        .on(db)
        .await
        .unwrap();
    // `Movie.delete_all`, then `reset_pk_sequence! "movies"`.
    Movy::query().all_rows().delete_all().on(db).await.unwrap();
    db.schema().reset_pk_sequence("movies").await.unwrap();
    let movie = Movy::new()
        .set(Movy::name, "fight club")
        .create()
        .on(db)
        .await
        .unwrap();
    check("L528", &movie.movieid);
}

#[tokio::test]
async fn adapter__test_reset_table_with_non_integer_pk() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    Subscriber::query()
        .all_rows()
        .delete_all()
        .on(db)
        .await
        .unwrap();
    db.schema().reset_pk_sequence("subscribers").await.unwrap();
    // `sub.id = "bob drake"; assert_nothing_raised { sub.save! }`: the key is the text `nick`.
    let saved = Subscriber::new()
        .set(Subscriber::nick, "bob drake")
        .set(Subscriber::name, "robert drake")
        .create()
        .on(db)
        .await;
    check("L536", &saved.is_ok());
}

// ---- with the query cache on (`na(R13)` re-triaged to `port`) ---------------------------------

use loco_orm::Cached;

#[tokio::test]
async fn adapter__test_truncate_with_query_cache() {
    let cx = Cx::isolated(FIXTURES).await;
    // `@connection.enable_query_cache!`
    let cache = Cached::new(cx.db());
    check("L479", &Post::query().count().on(&cache).await.unwrap());
    cache.truncate(Post::TABLE).await.unwrap();
    check("L483", &Post::query().count().on(&cache).await.unwrap());
}

#[tokio::test]
async fn adapter__test_truncate_tables_with_query_cache() {
    let cx = Cx::isolated(FIXTURES).await;
    let cache = Cached::new(cx.db());
    check("L506", &Post::query().count().on(&cache).await.unwrap());
    check("L507", &Author::query().count().on(&cache).await.unwrap());
    check(
        "L508",
        &AuthorAddress::query().count().on(&cache).await.unwrap(),
    );
    cache
        .truncate_tables(&[AuthorAddress::TABLE, Author::TABLE, Post::TABLE])
        .await
        .unwrap();
    check("L512", &Post::query().count().on(&cache).await.unwrap());
    check("L513", &Author::query().count().on(&cache).await.unwrap());
    check(
        "L514",
        &AuthorAddress::query().count().on(&cache).await.unwrap(),
    );
}
