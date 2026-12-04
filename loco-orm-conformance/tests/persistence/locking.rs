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
    // SQLite renders `for_update` as nothing, as Rails does (D85).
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
    // SQLite renders `for_update` as nothing, as Rails does (D85).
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

#[tokio::test]
async fn locking__test_lock_column_name_existing() {
    use loco_orm_conformance::ar::LockedLegacyThing;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::legacy_things::OBTUSE);
    let t1 = LockedLegacyThing::find(id, &tx).await.unwrap();
    let t2 = LockedLegacyThing::find(id, &tx).await.unwrap();
    check("L257", &t1.version);
    check("L258", &t2.version);
    let t1 = t1
        .change()
        .tps_report_number(700)
        .update(&tx)
        .await
        .unwrap();
    check("L262", &t1.version);
    check("L263", &t2.version);
    let stale = t2.change().tps_report_number(800).update(&tx).await;
    check_err("L266", &stale);
}

#[tokio::test]
async fn locking__test_touch_stale_object_with_lock_without_default() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id, &tx).await.unwrap();
    t1.change().title("title2").update(&tx).await.unwrap();
    let touched = stale.touch(&tx).await;
    check_err("L341", &touched);
    // L345 (`saved_changes?`) is dirty tracking; not ported.
}

/// `assert_queries_count(3)` counts `BEGIN` and `COMMIT` around one statement; a write
/// without hooks is one statement here, so only the values are checked.
#[tokio::test]
async fn locking__test_lock_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    check("L406", &t1.title);
    check("L407", &t1.lock_version.unwrap_or(0));
    let t1 = t1.change().title("title2").update(&tx).await.unwrap();
    let t1 = LockedWithoutDefault::find(t1.id, &tx).await.unwrap();
    check("L412", &t1.title);
    check("L413", &t1.lock_version.unwrap_or(0));
    let t2 = LockedWithoutDefault::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    let t2 = LockedWithoutDefault::find(t2.id, &tx).await.unwrap();
    check("L420", &t2.title);
    check("L421", &t2.lock_version.unwrap_or(0));
}

#[tokio::test]
async fn locking__test_lock_with_custom_column_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithCustomColumn;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithCustomColumn::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    check("L463", &t1.title);
    check("L464", &t1.custom_lock_version.unwrap_or(0));
    let t1 = t1.change().title("title2").update(&tx).await.unwrap();
    let t1 = LockedWithCustomColumn::find(t1.id, &tx).await.unwrap();
    check("L469", &t1.title);
    check("L470", &t1.custom_lock_version.unwrap_or(0));
    let t2 = LockedWithCustomColumn::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    let t2 = LockedWithCustomColumn::find(t2.id, &tx).await.unwrap();
    check("L477", &t2.title);
    check("L478", &t2.custom_lock_version.unwrap_or(0));
}

// ---- batch D ----------------------------------------------------------------------------

#[tokio::test]
async fn locking__test_explicit_update_lock_column_raise_error() {
    // `person.lock_version = 42`: the version has no setter on a changeset, so there is
    // no way to write a stale one on purpose (`GAPS-PP.md`, `lock-version-residual`).
    if known_gap(OracleDialect::Sqlite, "lock-version-residual")
        || known_gap(OracleDialect::Postgres, "lock-version-residual")
    {
        return;
    }
}

#[tokio::test]
async fn locking__test_update_without_attributes_does_not_only_update_lock_version() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new().first_name("anika").create(&tx).await.unwrap();
    let lock_version = p1.lock_version;
    // `p1.save` with nothing changed writes nothing, so the version stays.
    let saved = p1.change().update(&tx).await.unwrap();
    let reloaded = saved.reload(&tx).await.unwrap();
    check("L504", &(reloaded.lock_version == lock_version));
}

#[tokio::test]
async fn locking__test_destroy_stale_object() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .title("title1")
        .create(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id, &tx).await.unwrap();
    let stale_id = stale.id;
    t1.change().title("title2").update(&tx).await.unwrap();
    let destroyed = stale.delete(&tx).await;
    check_err("L665", &destroyed);
    // `assert_not_predicate stale_object, :destroyed?`: the row is still there.
    let still = LockedWithoutDefault::find(stale_id, &tx).await.is_ok();
    check("L669", &still);
}

async fn find_locked(tx: &Transaction<'_>) -> Result<People> {
    tx.transaction(async |sp| People::query().for_update().find(Id::new(1), sp).await)
        .await
}

#[tokio::test]
async fn locking__test_typical_find_with_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L714", &find_locked(&tx).await);
}

#[tokio::test]
async fn locking__test_eager_find_with_lock() {
    // PostgreSQL refuses `FOR UPDATE` on an outer join; Rails skips it there.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L725", &find_locked(&tx).await);
}

#[tokio::test]
async fn locking__test_lock_does_not_raise_when_the_object_is_not_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person.lock!`: the `FOR UPDATE` re-read of a row nothing has changed.
    check("L735", &find_locked(&tx).await);
}
