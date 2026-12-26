//! `locking_test.rb`.
//!
//! `person.with_lock { .. }` is `tx.with_lock(&person, options, block)`, `person.lock!` is `person.lock()`.
//! Optimistic locking is `#[lock_version]` on the hand-written `ar::Person` (D82): a stale `update`,
//! `delete` or `touch` is `Error::Stale`.

use loco_orm::{Base, Current, Registry, Scope, ShardKey, TxOptions};
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::models::People;
use loco_orm_conformance::oracle::{
    check_err, check_held, check_instants, known_gap, unchecked, use_test,
    Dialect as OracleDialect, Instants,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

const FIXTURES: &[&str] = &["people"];

/// `frozen?` of a destroyed record.
const NOT_FROZEN: &str = "`destroy` takes the record by value: there is no object left to freeze";

/// `saved_changes?` of a record whose touch failed.
const NO_SAVED_CHANGES: &str =
    "a record holds no saved changes: `touch_saved` answers them only when it succeeds";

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
    // SQLite renders `lock` as nothing, as Rails does (D85).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    // `person.with_lock { person.first_name = "fooman"; person.save! }`
    let written: Result<People> = tx
        .with_lock(&person, TxOptions::default(), async |sp, locked| {
            locked
                .change()
                .set(People::first_name, "fooman")
                .update()
                .on(sp)
                .await
        })
        .await;
    written.unwrap();
    let person = person.reload().on(&tx).await;
    check("L765", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_with_lock_rolls_back_transaction() {
    // SQLite renders `lock` as nothing, as Rails does (D85).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    let block: Result<(), Oops> = tx
        .with_lock(&person, TxOptions::default(), async |sp, locked| {
            locked
                .change()
                .set(People::first_name, "fooman")
                .update()
                .on(sp)
                .await?;
            Err(Oops::Raised)
        })
        .await;
    // `rescue nil`: the block ran to its own `raise`.
    if !matches!(block, Err(Oops::Raised)) {
        panic!("the block did not reach its raise: {block:?}");
    }
    let person = person.reload().on(&tx).await;
    check("L776", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_lock_existing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L80", &p1.lock_version);
    check("L81", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L85", &p1.lock_version);
    check("L86", &p2.lock_version);

    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L89", &saved);
}

/// `Person` with every column of `people`, for the record `destroy` hands back.
#[model(table_name = "people")]
struct WholePerson {
    id: Id<WholePerson>,
    first_name: String,
    primary_contact_id: Option<i64>,
    gender: Option<String>,
    number1_fan_id: Option<i64>,
    #[lock_version]
    lock_version: i32,
    comments: Option<String>,
    #[column(default)]
    followers_count: Option<i32>,
    #[column(default)]
    friends_too_count: Option<i32>,
    best_friend_id: Option<i64>,
    best_friend_of_id: Option<i64>,
    #[column(default)]
    insures: i32,
    born_at: Option<NaiveDateTime>,
    #[column(default)]
    cars_count: Option<i32>,
    #[timestamp(created)]
    created_at: NaiveDateTime,
    #[timestamp(updated)]
    updated_at: NaiveDateTime,
}
loco_orm_conformance::ser_model!(WholePerson);

#[tokio::test]
async fn locking__test_lock_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = WholePerson::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = WholePerson::find(Id::new(1)).on(&tx).await.unwrap();
    check("L96", &p1.lock_version);
    check("L97", &p2.lock_version);

    let p1 = p1
        .change()
        .set(WholePerson::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L101", &p1.lock_version);
    check("L102", &p2.lock_version);

    let destroyed = p2.destroy().on(&tx).await;
    check_err("L104", &destroyed);

    // `assert p1.destroy` answers the record; `destroy` takes it by value, so a copy is compared.
    let copy = p1.clone();
    check("L106", &p1.destroy().on(&tx).await.map(|()| copy));
    unchecked("L107", &["assert_predicate"], NOT_FROZEN);
    // `destroyed?` is the row being gone.
    let remaining = WholePerson::filter(WholePerson::id.eq(Id::new(1)))
        .count()
        .on(&tx)
        .await;
    check("L108", &remaining.map(|n| n == 0));
    let found = WholePerson::find(Id::new(1)).on(&tx).await;
    check_err("L109", &found);
}

#[tokio::test]
async fn locking__test_lock_repeating() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L115", &p1.lock_version);
    check("L116", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L120", &p1.lock_version);
    check("L121", &p2.lock_version);

    let first = p2
        .clone()
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L124", &first);
    // Still stale on the second try: failing does not refresh the copy in hand.
    let second = p2
        .change()
        .set(Person::first_name, "sue2")
        .update()
        .on(&tx)
        .await;
    check_err("L126", &second);
}

#[tokio::test]
async fn locking__test_lock_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new().set(Person::first_name, "anika");
    check("L131", &p1.attribute(Person::lock_version));
    let p1 = p1
        .set(Person::first_name, "anika2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p2 = Person::find(p1.id).on(&tx).await.unwrap();
    check("L136", &p1.lock_version);
    check("L137", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "anika3")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L141", &p1.lock_version);
    check("L142", &p2.lock_version);

    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L145", &saved);
}

#[tokio::test]
async fn locking__test_lock_exception_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new().set(Person::first_name, "mira");
    check("L150", &p1.attribute(Person::lock_version));
    let p1 = p1
        .set(Person::first_name, "mira2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p2 = Person::find(p1.id).on(&tx).await.unwrap();
    check("L155", &p1.lock_version);
    check("L156", &p2.lock_version);

    p1.change()
        .set(Person::first_name, "mira3")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L162", &saved);
    // `assert_same error.record, p2`: the error names the record by model and key.
    let id = format!("{:?}", p2.id);
    check_held(
        "L163",
        &["assert_same"],
        matches!(&saved, Err(Error::Stale { model: "Person", key, .. }) if *key == id),
    );
}

#[tokio::test]
async fn locking__test_lock_new_when_explicitly_passing_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new()
        .set(Person::first_name, "Douglas Adams")
        .set(Person::lock_version, 42)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L175", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_touch_existing_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L180", &p1.lock_version);

    let touched = p1.touch_saved().on(&tx).await.unwrap();
    check("L184", &touched.lock_version);
    unchecked(
        "L185",
        &["refute_predicate"],
        "a stored record holds no pending change",
    );
    check("L186", &touched.has_saved_changes());
    let mut keys: Vec<&str> = touched
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L187", &keys);
}

#[tokio::test]
async fn locking__test_touch_stale_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Mehmet Emin")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = Person::find(person.id).on(&tx).await.unwrap();
    // `person.update_attribute(:gender, "M")`
    person
        .change()
        .set(Person::gender, "M")
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();

    let touched = stale.touch().on(&tx).await;
    check_err("L195", &touched);
    unchecked("L199", &["refute_predicate"], NO_SAVED_CHANGES);
}

#[tokio::test]
async fn locking__test_lock_column_name_existing() {
    use loco_orm_conformance::ar::LockedLegacyThing;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::legacy_things::OBTUSE);
    let t1 = LockedLegacyThing::find(id).on(&tx).await.unwrap();
    let t2 = LockedLegacyThing::find(id).on(&tx).await.unwrap();
    check("L257", &t1.version);
    check("L258", &t2.version);
    let t1 = t1
        .change()
        .set(LockedLegacyThing::tps_report_number, 700)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L262", &t1.version);
    check("L263", &t2.version);
    let stale = t2
        .change()
        .set(LockedLegacyThing::tps_report_number, 800)
        .update()
        .on(&tx)
        .await;
    check_err("L266", &stale);
}

#[tokio::test]
async fn locking__test_touch_stale_object_with_lock_without_default() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    t1.change()
        .set(LockedWithoutDefault::title, "title2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let touched = stale.touch().on(&tx).await;
    check_err("L341", &touched);
    unchecked("L345", &["refute_predicate"], NO_SAVED_CHANGES);
}

/// `assert_queries_count(3)` counts the `SAVEPOINT` and `RELEASE` around one statement (the
/// test runs in a transaction); a write without hooks is that one statement here (`WRAP`, D170).
const WRAP: usize = 2;

#[tokio::test]
async fn locking__test_lock_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L406", &t1.title);
    check("L407", &t1.lock_version.unwrap_or(0));
    let (t1, sql, control) = capture_counted(
        t1.change()
            .set(LockedWithoutDefault::title, "title2")
            .update()
            .on(&tx),
    )
    .await;
    check("L409", &(sql.statements.len() + control + WRAP));
    let t1 = t1.unwrap().reload().on(&tx).await.unwrap();
    check("L412", &t1.title);
    check("L413", &t1.lock_version.unwrap_or(0));
    let (t2, sql, control) = capture_counted(
        LockedWithoutDefault::new()
            .set(LockedWithoutDefault::title, "title1")
            .create()
            .on(&tx),
    )
    .await;
    check("L417", &(sql.statements.len() + control + WRAP));
    let t2 = t2.unwrap().reload().on(&tx).await.unwrap();
    check("L420", &t2.title);
    check("L421", &t2.lock_version.unwrap_or(0));
}

#[tokio::test]
async fn locking__test_lock_with_custom_column_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithCustomColumn;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithCustomColumn::new()
        .set(LockedWithCustomColumn::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L463", &t1.title);
    check("L464", &t1.custom_lock_version.unwrap_or(0));
    let (t1, sql, control) = capture_counted(
        t1.change()
            .set(LockedWithCustomColumn::title, "title2")
            .update()
            .on(&tx),
    )
    .await;
    check("L466", &(sql.statements.len() + control + WRAP));
    let t1 = t1.unwrap().reload().on(&tx).await.unwrap();
    check("L469", &t1.title);
    check("L470", &t1.custom_lock_version.unwrap_or(0));
    let (t2, sql, control) = capture_counted(
        LockedWithCustomColumn::new()
            .set(LockedWithCustomColumn::title, "title1")
            .create()
            .on(&tx),
    )
    .await;
    check("L474", &(sql.statements.len() + control + WRAP));
    let t2 = t2.unwrap().reload().on(&tx).await.unwrap();
    check("L477", &t2.title);
    check("L478", &t2.custom_lock_version.unwrap_or(0));
}

// ---- batch D ----------------------------------------------------------------------------

#[tokio::test]
async fn locking__test_explicit_update_lock_column_raise_error() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::find(Id::new(1)).on(&tx).await.unwrap();
    // `person.lock_version = 42; person.save`: the assigned version is the one the row must
    // hold, and it holds 0, so the write is stale.
    let change = person
        .change()
        .set(Person::first_name, "Douglas Adams")
        .expect_lock_version(42);
    // `assert_predicate person, :lock_version_changed?` runs inside the `assert_raises` block and
    // has no record of its own.
    check_held(
        "L244#0",
        &["assert_raises"],
        change.will_save_change_to(Person::lock_version),
    );
    check_err("L244#0", &change.update().on(&tx).await);
}

#[tokio::test]
async fn locking__test_update_without_attributes_does_not_only_update_lock_version() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let block: Result<(i32, i32)> = async {
        let p1 = Person::new()
            .set(Person::first_name, "anika")
            .create()
            .on(&tx)
            .await?;
        let lock_version = p1.lock_version;
        // `p1.save` with nothing changed writes nothing, so the version stays.
        let saved = p1.change().update().on(&tx).await?;
        Ok((lock_version, saved.reload().on(&tx).await?.lock_version))
    }
    .await;
    // `assert_nothing_raised { .. assert_equal lock_version, p1.lock_version }`
    check("L504", &block.is_ok());
    let (created, reloaded) = block.unwrap();
    check("L504/0:assert_equal", &created);
    check("L504/0:assert_equal", &reloaded);
}

#[tokio::test]
async fn locking__test_destroy_stale_object() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    let stale_id = stale.id;
    t1.change()
        .set(LockedWithoutDefault::title, "title2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let destroyed = stale.destroy().on(&tx).await;
    check_err("L665", &destroyed);
    // `assert_not_predicate stale_object, :destroyed?`: the row is still there.
    let still = LockedWithoutDefault::find(stale_id).on(&tx).await;
    check("L669", &still.map(|_| true));
}

/// `Person.transaction { Person.lock.find(1) }`
async fn find_locked(tx: &Transaction<'_>) -> Result<People> {
    tx.transaction(async |sp| People::query().lock().find(Id::new(1)).on(sp).await)
        .await
}

#[tokio::test]
async fn locking__test_typical_find_with_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L714", &find_locked(&tx).await);
}

/// `Person` with its `readers`.
#[model(table_name = "people")]
#[has_many(readers: EagerReader, foreign_key = person_id)]
pub struct EagerPerson {
    pub id: Id<EagerPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
loco_orm_conformance::ser_model!(EagerPerson);

#[model(table_name = "readers")]
#[belongs_to(person: EagerPerson)]
pub struct EagerReader {
    pub id: Id<EagerReader>,
    pub person_id: Id<EagerPerson>,
}

#[tokio::test]
async fn locking__test_eager_find_with_lock() {
    // PostgreSQL refuses `FOR UPDATE` on an outer join; Rails skips it there.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people", "readers"]).await;
    let tx = cx.tx().await;
    // `Person.transaction { Person.includes(:readers).lock.find(1) }`
    let (found, sql) = capture(tx.transaction(async |sp| {
        EagerPerson::query()
            .includes(EagerPerson::readers)
            .lock()
            .find(Id::new(1))
            .on(sp)
            .await
    }))
    .await;
    let found: Result<_> = found;
    let person = found.unwrap();
    check("L725#0", &*person);
    // The statements are recorded volatile (the fixture load is among them): the include reads `readers`.
    check_held(
        "L725#0",
        &["assert_nothing_raised"],
        sql.statements
            .iter()
            .any(|s| s.contains(r#"FROM "readers""#))
            && person.readers().iter().all(|r| r.person_id == person.id),
    );
}

#[tokio::test]
async fn locking__test_lock_does_not_raise_when_the_object_is_not_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    // `person.lock!`
    check("L735", &person.lock().on(&tx).await);
}

// ---- unit LT (D189) ---------------------------------------------------------------------------

use loco_orm::raw;
use loco_orm_conformance::ar::lt::{
    LtCar, LtCountedPerson, LtCtCar, LtCtWheel, LtCtWheelable, LtDependentPerson, LtLegacyThing,
    LtReference, LtStringKey, LtWheel, LtWheelWheelable,
};
use loco_orm_conformance::fixtures::{references, string_key_objects};

#[tokio::test]
async fn locking__test_quote_value_passed_lock_col() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L36", &p1.lock_version);
    let p1 = p1
        .change()
        .set(Person::first_name, "anika2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L41", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_non_integer_lock_existing() {
    let cx = Cx::new(&["string_key_objects"]).await;
    let tx = cx.tx().await;
    let key = string_key_objects::FIRST.to_owned();
    let s1 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    let s2 = LtStringKey::find(key).on(&tx).await.unwrap();
    check("L47", &s1.lock_version);
    check("L48", &s2.lock_version);

    let s1 = s1
        .change()
        .set(LtStringKey::name, "updated record")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L52", &s1.lock_version);
    check("L53", &s2.lock_version);

    let stale = s2
        .change()
        .set(LtStringKey::name, "doubly updated record")
        .update()
        .on(&tx)
        .await;
    check_err("L56", &stale);
}

#[tokio::test]
async fn locking__test_non_integer_lock_destroy() {
    let cx = Cx::new(&["string_key_objects"]).await;
    let tx = cx.tx().await;
    let key = string_key_objects::FIRST.to_owned();
    let s1 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    let s2 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    check("L62", &s1.lock_version);
    check("L63", &s2.lock_version);

    let s1 = s1
        .change()
        .set(LtStringKey::name, "updated record")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L67", &s1.lock_version);
    check("L68", &s2.lock_version);
    let stale = s2.destroy().on(&tx).await;
    check_err("L69", &stale);

    // `assert s1.destroy` answers the record; `destroy` takes it by value, so a copy is compared.
    let copy = s1.clone();
    check("L71", &s1.destroy().on(&tx).await.map(|()| copy));
    unchecked("L72", &["assert_predicate"], NOT_FROZEN);
    // `assert_predicate s1, :destroyed?`: the row is gone.
    let remaining = LtStringKey::filter(LtStringKey::id.eq(key.clone()))
        .count()
        .on(&tx)
        .await;
    check("L73", &remaining.map(|n| n == 0));
    let found = LtStringKey::find(key).on(&tx).await;
    check_err("L74", &found);
}

#[tokio::test]
async fn locking__test_quote_table_name_reserved_word_references() {
    let cx = Cx::new(&["references"]).await;
    let tx = cx.tx().await;
    let reference = LtReference::find(Id::new(references::MICHAEL_MAGICIAN))
        .on(&tx)
        .await
        .unwrap();
    // `ref.favorite = !ref.favorite`
    let flipped = !reference.favorite.unwrap_or(false);
    let saved = reference
        .change()
        .set(LtReference::favorite, Some(flipped))
        .update()
        .on(&tx)
        .await
        .map(|_| true);
    check("L498", &saved);
}

#[tokio::test]
async fn locking__test_polymorphic_destroy_with_dependencies_and_lock_version() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LtCar::new().create().on(&tx).await.unwrap();
    let copy = car.clone();
    let wheels = async || copy.related(LtCar::wheels).count().on(&tx).await.unwrap();
    // `assert_difference "car.wheels.count" { car.wheels.create }`
    let none = wheels().await;
    car.assoc(LtCar::wheels)
        .create(LtWheel::new())
        .on(&tx)
        .await
        .unwrap();
    let one = wheels().await;
    check("L562/1:assert_equal", &one);
    check("L562", &(one - none));

    // `assert_difference "car.wheels.count", -1 { car.reload.destroy }`
    let car = car.reload().on(&tx).await.unwrap();
    car.destroy().on(&tx).await.unwrap();
    let left = wheels().await;
    check("L565/1:assert_equal", &left);
    check("L565", &(left - one));
    // `assert_predicate car, :destroyed?`: the row is gone.
    let found = LtCar::find(copy.id).on(&tx).await;
    check("L568", &matches!(found, Err(Error::NotFound { .. })));
}

/// `LegacyThing` after `add_column :legacy_things, :test_count`; the lock column is `version`.
#[model(table_name = "legacy_things")]
struct CountedThing {
    id: Id<CountedThing>,
    #[column(default)]
    test_count: i32,
    #[lock_version]
    version: i32,
}

/// `counter_test(model, expected) { |id| .. }`, for the two models Rails defines each test over.
macro_rules! counter_test {
    ($test:literal, $by:literal) => {{
        let cx = Cx::new(&["people", "legacy_things"]).await;
        let tx = cx.tx().await;
        counter_test!(@run &tx, concat!("test_", $test, "_updates_lock_version"), LtCountedPerson, lock_version, "people", $by);
        counter_test!(@run &tx, concat!("test_", $test, "_updates_custom_lock_version"), CountedThing, version, "legacy_things", $by);
    }};
    (@run $tx:expr, $name:expr, $model:ident, $lock:ident, $table:literal, $by:literal) => {{
        use_test($name);
        raw::execute(concat!(
            "alter table ",
            $table,
            " add column test_count integer not null default 0"
        ))
        .run()
        .on($tx)
        .await
        .unwrap();
        let object = $model::first().on($tx).await.unwrap().unwrap();
        check("L686", &object.test_count);
        check("L687", &object.$lock);
        $model::counters([object.id])
            .add($model::test_count, $by)
            .update()
            .on($tx)
            .await
            .unwrap();
        let object = object.reload().on($tx).await.unwrap();
        check("L690", &object.test_count);
        check("L691", &object.$lock);
    }};
}

/// `model.increment_counter :test_count, id`
#[tokio::test]
async fn locking__test_increment_counter_updates_name() {
    counter_test!("increment_counter", 1);
}

/// `model.decrement_counter :test_count, id`
#[tokio::test]
async fn locking__test_decrement_counter_updates_name() {
    counter_test!("decrement_counter", -1);
}

/// `model.update_counters id, test_count: 1`
#[tokio::test]
async fn locking__test_update_counters_updates_name() {
    counter_test!("update_counters", 1);
}

#[tokio::test]
async fn locking__test_destroy_dependents() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    raw::execute(
        "alter table people add column personal_legacy_things_count integer not null default 0",
    )
    .run()
    .on(&tx)
    .await
    .unwrap();
    let p1 = LtDependentPerson::new()
        .set(LtDependentPerson::first_name, "fjord")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let thing = LtLegacyThing::new()
        .set(LtLegacyThing::person_id, Some(p1.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p1 = p1.reload().on(&tx).await.unwrap();
    check("L637", &p1.personal_legacy_things_count);
    let (person_id, thing_id) = (p1.id, thing.id);
    // `assert p1.destroy` answers the record; `destroy` takes it by value, so a copy is compared.
    let copy = p1.clone();
    check("L638", &p1.destroy().on(&tx).await.map(|()| copy));
    unchecked("L639", &["assert_equal"], NOT_FROZEN);
    check_err("L640", &LtDependentPerson::find(person_id).on(&tx).await);
    check_err("L641", &LtLegacyThing::find(thing_id).on(&tx).await);
}

/// `Person.last!`, the row the `PessimisticLockingWhilePreventingWritesTest` rows lock.
async fn last_person(tx: &Transaction<'_>) -> People {
    People::last().on(tx).await.unwrap().unwrap()
}

/// `person.lock!`
async fn lock_person(tx: &Transaction<'_>, person: &People) -> Result<People> {
    person.lock().on(tx).await
}

/// `person.with_lock { }`: an empty block (`nil`).
async fn with_lock_person(tx: &Transaction<'_>, person: &People) -> Result<Option<i64>> {
    tx.with_lock(person, TxOptions::default(), async |_, _| Ok(None))
        .await
}

// `ActiveRecord::Base.while_preventing_writes { .. }` is `tx.preventing_writes()`, a guard value
// over the executor (D2154): a lock read through it is `Error::ReadOnly`, on SQLite too, where the
// lock writes no SQL. A nested `while_preventing_writes(false)` is `guard.allowing_writes()`.

/// `person.lock!` (or `lock!(CUSTOM_LOCK)`) through the guard; `share` is the custom lock.
async fn lock_guarded(tx: &Transaction<'_>, person: &People, share: bool) -> Result<People> {
    let guard = tx.preventing_writes();
    if share {
        People::query().for_share().find(person.id).on(&guard).await
    } else {
        person.lock().on(&guard).await
    }
}

#[tokio::test]
async fn locking__test_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check_err("L879", &lock_guarded(&tx, &person, false).await);
}

#[tokio::test]
async fn locking__test_custom_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check_err("L899", &lock_guarded(&tx, &person, true).await);
}

/// Rails `while_preventing_writes { person.with_lock { } }`: a scope that prevents writes, and the
/// `with_lock` of the block it is in.
async fn with_lock_prevented(cx: &Cx, person: &People, options: TxOptions) -> Result<()> {
    let base = Base("primary");
    Registry::new()
        .connect(base, ShardKey::DEFAULT, cx.db().clone())
        .route(base, &Scope::new().preventing_writes(true))?
        .transaction(async |_| {
            Current::get()?
                .with_lock(person, options, async |_, _| Ok(()))
                .await
        })
        .await
}

#[tokio::test]
async fn locking__test_with_lock_when_preventing_writes() {
    if known_gap(OracleDialect::Sqlite, "with-lock-write-guard")
        || known_gap(OracleDialect::Postgres, "with-lock-write-guard")
    {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let person = People::last().on(cx.db()).await.unwrap().unwrap();
    check_err(
        "L916",
        &with_lock_prevented(&cx, &person, TxOptions::new()).await,
    );
}

/// `CUSTOM_LOCK`: `FOR SHARE` on PostgreSQL, the plain lock on SQLite.
fn custom_lock() -> TxOptions {
    match OracleDialect::current() {
        OracleDialect::Postgres => TxOptions::new().lock_for_share(),
        OracleDialect::Sqlite => TxOptions::new(),
    }
}

#[tokio::test]
async fn locking__test_custom_with_lock_when_preventing_writes() {
    let cx = Cx::isolated(FIXTURES).await;
    let person = People::last().on(cx.db()).await.unwrap().unwrap();
    // `person.with_lock(CUSTOM_LOCK) { }`, where writes are allowed, sends the lock it was given.
    let (sent, sql) = capture(
        cx.db()
            .with_lock(&person, custom_lock(), async |_, _| Ok::<_, Error>(())),
    )
    .await;
    sent.unwrap();
    let share = sql.only().ends_with("FOR SHARE");
    check_held(
        "L938#0",
        &["assert_raises"],
        share == (OracleDialect::current() == OracleDialect::Postgres),
    );
    // `while_preventing_writes { person.with_lock(CUSTOM_LOCK) { } }`
    check_err(
        "L938#0",
        &with_lock_prevented(&cx, &person, custom_lock()).await,
    );
}

#[tokio::test]
async fn locking__test_relation_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.lock.find_by id: 1`
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(&tx.preventing_writes())
        .await;
    check_err("L953", &found);
}

#[tokio::test]
async fn locking__test_custom_relation_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.lock(CUSTOM_LOCK).find_by id: 1`
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .for_share()
        .first()
        .on(&tx.preventing_writes())
        .await;
    check_err("L971", &found);
}

#[tokio::test]
async fn locking__test_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check("L871", &lock_person(&tx, &person).await);
}

#[tokio::test]
async fn locking__test_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    // `while_preventing_writes { while_preventing_writes(false) { person.lock! } }`
    let guard = tx.preventing_writes();
    check("L889", &lock_person(guard.allowing_writes(), &person).await);
}

#[tokio::test]
async fn locking__test_with_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check("L907", &with_lock_person(&tx, &person).await);
}

#[tokio::test]
async fn locking__test_with_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    let guard = tx.preventing_writes();
    check(
        "L927",
        &with_lock_person(guard.allowing_writes(), &person).await,
    );
}

#[tokio::test]
async fn locking__test_relation_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.lock.find_by id: 1`
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(&tx)
        .await;
    check("L946", &found);
}

#[tokio::test]
async fn locking__test_relation_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let guard = tx.preventing_writes();
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(guard.allowing_writes())
        .await;
    check("L962", &found);
}

// PostgreSQL only: SQLite has no `FOR UPDATE` and Rails skips both.

#[tokio::test]
async fn locking__test_with_lock_configures_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    let inner: Result<(bool, bool), Error> = tx
        .transaction(async |outer| {
            // `Person.transaction { current_transaction.joinable? }`.
            check("L783", &outer.is_joinable());
            outer
                .with_lock(
                    &person,
                    TxOptions::new().joinable(false),
                    async |inner, _locked| {
                        let own = inner.savepoint_name() != outer.savepoint_name();
                        Ok((own, inner.is_joinable()))
                    },
                )
                .await
        })
        .await;
    let (own, joinable) = inner.unwrap();
    // `refute_equal outer_transaction, current_transaction`: the block has a savepoint of its own.
    check_held("L786", &["refute_equal"], own);
    check("L787", &joinable);
}

#[tokio::test]
async fn locking__test_lock_sending_custom_lock_statement() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person.lock!("FOR SHARE NOWAIT")`
    let (locked, sql) = capture(tx.transaction(async |sp| {
        People::query()
            .for_share()
            .nowait()
            .find(Id::new(1))
            .on(sp)
            .await
    }))
    .await;
    locked.unwrap();
    // Rails' window also holds the fixture load, so its statements are volatile; what the
    // assertion says is that one statement matches `/LIMIT \$?\d FOR SHARE NOWAIT/`.
    check_match(
        "L796",
        &sql.statements.join("\n"),
        r"LIMIT \$?\d+ FOR SHARE NOWAIT",
    );
}

#[tokio::test]
async fn locking__test_with_lock_locks_with_no_args() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    let (locked, sql) = capture(with_lock_person(&tx, &person)).await;
    locked.unwrap();
    check_match(
        "L812",
        &sql.statements.join("\n"),
        r"(?i)LIMIT \$?\d+ FOR UPDATE",
    );
}

/// `Frog`'s `after_save { with_lock { } }`: `Callbacks::after_write_in` hands the hook a
/// `Lockable` executor, so it re-reads the stored row `FOR UPDATE` (`assert_nothing_raised`).
#[tokio::test]
async fn locking__test_locking_in_after_save_callback() {
    use loco_orm_conformance::ar::be::BeFrog;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let frog = BeFrog::new()
        .set(BeFrog::name, Some("Old Frog".into()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = frog
        .change()
        .set(BeFrog::name, Some("New Frog".into()))
        .update()
        .on(&tx)
        .await;
    // `assert_nothing_raised`: neither save raised.
    check("L750", &saved.is_ok());
}

/// PostgreSQL only (Rails skips an in-memory database): one transaction reads a row and waits
/// while a second reads it without a lock; the second finishes first, and the waits are timed
/// on the clock (`std::time::Instant`) with the same four orderings Rails asserts.
#[tokio::test]
async fn locking__test_no_locks_no_wait() {
    if rails_skipped() {
        return;
    }
    // SQLite: a file database with two connections, and deferred transactions (Rails' default;
    // loco-orm's are `BEGIN IMMEDIATE`), so the two overlap.
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.db();
    let a_wakeup = tokio::sync::Notify::new();
    let b_wakeup = tokio::sync::Notify::new();
    let a = async {
        let t0 = std::time::Instant::now();
        db.transaction_with(
            loco_orm::TxOptions::new().deferred(),
            async |tx| -> Result<()> {
                People::find(Id::new(1)).on(tx).await?;
                b_wakeup.notify_one();
                a_wakeup.notified().await;
                Ok(())
            },
        )
        .await
        .unwrap();
        (t0, std::time::Instant::now())
    };
    let b = async {
        b_wakeup.notified().await;
        let t2 = std::time::Instant::now();
        db.transaction_with(
            loco_orm::TxOptions::new().deferred(),
            async |tx| -> Result<()> {
                People::find(Id::new(1)).on(tx).await?;
                Ok(())
            },
        )
        .await
        .unwrap();
        a_wakeup.notify_one();
        (t2, std::time::Instant::now())
    };
    let ((t0, t1), (t2, t3)) = tokio::join!(a, b);
    check("L852", &(t1 > t0));
    check("L853", &(t2 > t0));
    check("L854", &(t3 > t2));
    check("L821", &(t1 > t3));
}

/// `Wheel`'s `belongs_to :wheelable, polymorphic: true, counter_cache: true, touch:
/// :wheels_owned_at` keeps the car's `wheels_count`, lock and a named touch column in step:
/// a relation with `touch` and `counter_cache` sends ONE `UPDATE` for counter, stamps and lock
/// (`counter-touch-merge`, D262); an update that moves no counter touches alone.
/// The recorded statements hold instants, which `check_sql` skips: count, stamps and lock are one `UPDATE` of the car.
fn one_car_update(key: &str, sql: &Sql) {
    let updates = sql
        .statements
        .iter()
        .filter(|s| s.starts_with("UPDATE \"cars\""))
        .count();
    check_held(key, &["assert_equal"], updates == 1);
}

#[tokio::test]
async fn locking__test_counter_cache_with_touch_and_lock_version() {
    let cx = Cx::travelling(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LtCtCar::new().create().on(&tx).await.unwrap();
    check("L516", &car.wheels_count);
    check("L517", &car.lock_version);

    // The `assert_operator` rows compare instants Rails read from its clock (volatile in the
    // trace): `check_instants` holds them to Rails' relation (each stamp is later than the earlier
    // one) and reverses it under `ORACLE_PERTURB`.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(1));
    let (car, sql) = Box::pin(capture(async {
        LtCtWheel::new()
            .set(LtCtWheel::wheelable, Some(LtCtWheelable::from(car.id)))
            .create()
            .on(&tx)
            .await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    one_car_update("L525#0", &sql);
    check("L525#0", &car.wheels_count);
    check("L526", &car.lock_version);
    check_instants("L527", Instants::Before, updated, car.updated_at);
    check_instants(
        "L528",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels.first.update(size: 42)`: the key does not move, so the touch runs alone.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(2));
    let (car, sql) = Box::pin(capture(async {
        let wheel = car
            .assoc(LtCtCar::wheels)
            .load()
            .on(&tx)
            .await?
            .into_vec()
            .remove(0);
        wheel
            .change()
            .set(LtCtWheel::size, Some(42))
            .update()
            .on(&tx)
            .await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    one_car_update("L536#0", &sql);
    check("L536#0", &car.wheels_count);
    check("L537", &car.lock_version);
    check_instants("L538", Instants::Before, updated, car.updated_at);
    check_instants(
        "L539",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels.first.destroy!`: counter, stamps and lock in one `UPDATE`.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(3));
    let (car, sql) = Box::pin(capture(async {
        let wheel = car
            .assoc(LtCtCar::wheels)
            .load()
            .on(&tx)
            .await?
            .into_vec()
            .remove(0);
        wheel.destroy().on(&tx).await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    one_car_update("L547#0", &sql);
    check("L547#0", &car.wheels_count);
    check("L548", &car.lock_version);
    check_instants("L549", Instants::Before, updated, car.updated_at);
    check_instants(
        "L550",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels << Wheel.create!`: the key changes from NULL, so a counter moves. `push` borrows the
    // car, so its count and lock are read again where Rails has moved them in memory.
    let spare = LtCtWheel::new().create().on(&tx).await.unwrap();
    let (car, sql) = Box::pin(capture(async {
        car.assoc(LtCtCar::wheels).push(&spare).on(&tx).await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    one_car_update("L553#0", &sql);
    check("L553#0", &car.wheels_count);
    check("L554", &car.lock_version);
    unchecked(
        "L555",
        &["refute"],
        "a stored record holds no pending change",
    );
    // `assert_nothing_raised { car.update(name: "herbie") }`: the lock the car holds is current.
    let renamed = car
        .change()
        .set(LtCtCar::name, Some("herbie".into()))
        .update()
        .on(&tx)
        .await;
    check("L556", &renamed.is_ok());
}

/// `person.with_lock(isolation: :read_uncommitted) { .. }`: `Db::with_lock` begins the
/// transaction at that level and re-reads the row `FOR UPDATE` inside it.
#[tokio::test]
async fn locking__test_with_lock_sets_isolation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let person = People::find(Id::new(1)).on(cx.db()).await.unwrap();
    cx.db()
        .with_lock(
            &person,
            loco_orm::TxOptions::new().isolation(loco_orm::Isolation::ReadUncommitted),
            async |tx, _locked| {
                check("L806", &tx.isolation());
                Ok::<_, Error>(())
            },
        )
        .await
        .unwrap();
}
