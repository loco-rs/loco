//! `locking_test.rb`.
//!
//! Worked examples for row locks and optimistic locking. `person.with_lock { .. }` is a
//! transaction block that first re-reads the row `FOR UPDATE` (`Locked::find`), then
//! writes through the row it got back.
//!
//! Optimistic locking is `#[lock_version]` on the hand-written `ar::Person` (D82): a stale
//! `update`, `delete` or `touch` is `Error::Stale`. Rails assertions on dirty tracking,
//! `StaleObjectError#record` or an unsaved record's lock are left out, with a comment.

use loco_orm_conformance::ar::Person;
use loco_orm_conformance::models::People;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["people"];

/// Rails' `raise "oops"`: the block's own error next to the ORM's.
#[derive(Debug)]
enum Oops {
    Orm(#[allow(dead_code)] Error),
    Raised,
}

impl From<Error> for Oops {
    fn from(e: Error) -> Self {
        Self::Orm(e)
    }
}

#[tokio::test]
async fn locking__test_with_lock_commits_transaction() {
    // SQLite has no row locks and loco-orm refuses `for_update` there; Rails drops the
    // clause. PostgreSQL runs the port.
    if known_gap(OracleDialect::Sqlite, "sqlite-for-update") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written = tx
        .transaction(async |sp| {
            // `with_lock` is `lock!` (a `FOR UPDATE` re-read) and the block.
            let person = People::query().for_update().find(Id::new(1), sp).await?;
            person.change().first_name("fooman").update(sp).await
        })
        .await;
    written.unwrap();
    let person = People::find(Id::new(1), &tx).await;
    check("L765", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_with_lock_rolls_back_transaction() {
    // SQLite has no row locks and loco-orm refuses `for_update` there; Rails drops the
    // clause. PostgreSQL runs the port.
    if known_gap(OracleDialect::Sqlite, "sqlite-for-update") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let block: Result<(), Oops> = tx
        .transaction_as(async |sp| {
            let person = People::query().for_update().find(Id::new(1), sp).await?;
            person.change().first_name("fooman").update(sp).await?;
            Err(Oops::Raised)
        })
        .await;
    // `rescue nil`: the error is expected, and what is checked is what was kept.
    let _ = block;
    let person = People::find(Id::new(1), &tx).await;
    check("L776", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_lock_existing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1), &tx).await.unwrap();
    let p2 = Person::find(Id::new(1), &tx).await.unwrap();
    check("L80", &p1.lock_version);
    check("L81", &p2.lock_version);

    let p1 = p1.change().first_name("stu").update(&tx).await.unwrap();
    check("L85", &p1.lock_version);
    check("L86", &p2.lock_version);

    let saved = p2.change().first_name("sue").update(&tx).await;
    check_err("L89", &saved);
}

#[tokio::test]
async fn locking__test_lock_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1), &tx).await.unwrap();
    let p2 = Person::find(Id::new(1), &tx).await.unwrap();
    check("L96", &p1.lock_version);
    check("L97", &p2.lock_version);

    let p1 = p1.change().first_name("stu").update(&tx).await.unwrap();
    check("L101", &p1.lock_version);
    check("L102", &p2.lock_version);

    let destroyed = p2.delete(&tx).await;
    check_err("L104", &destroyed);

    // `assert p1.destroy`; `frozen?` and `destroyed?` hold by construction, since `delete`
    // consumes the record. L106 compares a record and is left out.
    let gone = p1.delete(&tx).await.is_ok();
    check("L107", &gone);
    check("L108", &gone);
    let found = Person::find(Id::new(1), &tx).await;
    check_err("L109", &found);
}

#[tokio::test]
async fn locking__test_lock_repeating() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1), &tx).await.unwrap();
    let p2 = Person::find(Id::new(1), &tx).await.unwrap();
    check("L115", &p1.lock_version);
    check("L116", &p2.lock_version);

    let p1 = p1.change().first_name("stu").update(&tx).await.unwrap();
    check("L120", &p1.lock_version);
    check("L121", &p2.lock_version);

    let first = p2.clone().change().first_name("sue").update(&tx).await;
    check_err("L124", &first);
    // Still stale on the second try: failing does not refresh the copy in hand.
    let second = p2.change().first_name("sue2").update(&tx).await;
    check_err("L126", &second);
}

#[tokio::test]
async fn locking__test_lock_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // L131 reads the lock of an unsaved `Person.new`, which has no counterpart.
    let p1 = Person::new()
        .first_name("anika2")
        .create(&tx)
        .await
        .unwrap();
    let p2 = Person::find(p1.id, &tx).await.unwrap();
    check("L136", &p1.lock_version);
    check("L137", &p2.lock_version);

    let p1 = p1.change().first_name("anika3").update(&tx).await.unwrap();
    check("L141", &p1.lock_version);
    check("L142", &p2.lock_version);

    let saved = p2.change().first_name("sue").update(&tx).await;
    check_err("L145", &saved);
}

#[tokio::test]
async fn locking__test_lock_exception_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // L150 reads the lock of an unsaved `Person.new`, which has no counterpart.
    let p1 = Person::new().first_name("mira2").create(&tx).await.unwrap();
    let p2 = Person::find(p1.id, &tx).await.unwrap();
    check("L155", &p1.lock_version);
    check("L156", &p2.lock_version);

    p1.change().first_name("mira3").update(&tx).await.unwrap();
    // `assert_same error.record, p2` (L163) has no counterpart: `Error::Stale` names the
    // model and key, not the record.
    let saved = p2.change().first_name("sue").update(&tx).await;
    check_err("L162", &saved);
}

#[tokio::test]
async fn locking__test_lock_new_when_explicitly_passing_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new()
        .first_name("Douglas Adams")
        .lock_version(42)
        .create(&tx)
        .await
        .unwrap();
    check("L175", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_touch_existing_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1), &tx).await.unwrap();
    check("L180", &p1.lock_version);

    // L185-187 ask Rails' dirty tracking (`changed?`, `saved_changes`); not ported.
    let p1 = p1.touch(&tx).await.unwrap();
    check("L184", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_touch_stale_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .first_name("Mehmet Emin")
        .create(&tx)
        .await
        .unwrap();
    let stale = Person::find(person.id, &tx).await.unwrap();
    person.change().gender("M").update(&tx).await.unwrap();

    // L199 (`saved_changes?`) is dirty tracking; not ported.
    let touched = stale.touch(&tx).await;
    check_err("L195", &touched);
}
