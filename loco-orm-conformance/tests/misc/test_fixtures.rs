//! `test_fixtures_test.rb`: transactional tests. Rails rolls a test's writes back at its end when
//! `use_transactional_tests` is on for a database, and leaves them when it is off. In this harness
//! the same is a choice of executor: the writes of a `Cx::tx()` transaction are rolled back when it
//! is dropped (Rails' transactional test), the writes through `cx.db()` stay.
use loco_orm::raw;
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::prelude::*;

/// The title of the one `zines` row.
async fn title<E: loco_orm::Executor>(db: &E) -> String {
    let (title,) = raw::query::<(String,)>("SELECT title FROM zines")
        .one()
        .on(db)
        .await
        .unwrap();
    title
}

/// A `zines` row titled `Hello` (the fixture `going_out`), then `Zine.first.update!(title: "Goodbye")`
/// in a test that is transactional or not; checks the two reads before the update, that the test
/// passed, and the title afterwards (`keys`: the two reads, the verdict, the title).
async fn run(transactional: bool, keys: [&str; 4]) {
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE IF NOT EXISTS zines (id integer PRIMARY KEY, title varchar(255))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    raw::execute("INSERT INTO zines (id, title) VALUES (1, 'Hello')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check(keys[0], &title(cx.db()).await);
    check(keys[1], &title(cx.db()).await);
    let update = "UPDATE zines SET title = 'Goodbye' WHERE id = 1";
    let updated = if transactional {
        let tx = cx.tx().await;
        raw::execute(update).run().on(&tx).await
        // dropped here: rolled back
    } else {
        raw::execute(update).run().on(cx.db()).await
    };
    check_passes(keys[2], updated.is_ok_and(|rows| rows == 1));
    check(keys[3], &title(cx.db()).await);
}

#[tokio::test]
async fn test_fixtures__test_transactional_tests_per_db_explicitly_disabled() {
    // `skip_transactional_tests_for_database :primary`: the write stays.
    run(false, ["L117", "L118", "L125", "L127"]).await;
}

#[tokio::test]
async fn test_fixtures__test_transactional_tests_per_db_explicitly_enabled() {
    // `use_transactional_tests_for_database :primary` over `use_transactional_tests = false`.
    run(true, ["L149", "L150", "L157", "L159"]).await;
}

#[tokio::test]
async fn test_fixtures__test_transactional_tests_per_db_default_enabled() {
    // `use_transactional_tests = true`, skipping an unrelated database only.
    run(true, ["L181", "L182", "L189", "L191"]).await;
}

#[tokio::test]
async fn test_fixtures__test_transactional_tests_per_db_default_disabled() {
    // `use_transactional_tests = false`, enabling an unrelated database only.
    run(false, ["L213", "L214", "L221", "L223"]).await;
}

#[tokio::test]
async fn test_fixtures__test_use_transactional_tests_defaults_to_true() {
    let cx = Cx::isolated(&[]).await;
    // `ActiveRecord::TestFixtures` defaults to transactional tests: a `Cx::tx()` write is not kept.
    raw::execute("CREATE TABLE IF NOT EXISTS zines (id integer PRIMARY KEY, title varchar(255))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    {
        let tx = cx.tx().await;
        raw::execute("INSERT INTO zines (id, title) VALUES (1, 'kept?')")
            .run()
            .on(&tx)
            .await
            .unwrap();
    }
    let (rows,) = raw::query::<(i64,)>("SELECT count(*) FROM zines")
        .one()
        .on(cx.db())
        .await
        .unwrap();
    check("L17", &(rows == 0));
}

#[tokio::test]
async fn test_fixtures__test_doesnt_rely_on_active_support_test_case_specific_methods() {
    use loco_orm_conformance::schema::z::Zine;
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE IF NOT EXISTS zines (id integer PRIMARY KEY, title varchar(255))")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    // `fixtures :all` from a directory holding `zines.yml`, in a transactional test.
    let fixtures = loco_orm::fixtures::Fixtures::new()
        .table::<Zine>("going_out:\n  title: Hello\n")
        .unwrap();
    let tx = cx.tx().await;
    let loaded = fixtures.load().on(&tx).await;
    let first = Zine::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .map(|z| z.title);
    check("L54", &first.flatten());
    let by_label = fixtures.get::<Zine>("going_out").on(&tx).await.unwrap();
    check("L55", &by_label.title);
    check_passes("L67", loaded.is_ok());
}
