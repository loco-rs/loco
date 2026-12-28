//! Unit EA (D575 re-triage): the `locking_test.rb` rows over a NULL lock column, once ruled
//! `na(R04)` ("a coercion with no single expression") before `#[lock_version]` took an
//! `Option` (D88): a NULL counts as 0, the check is `IS NULL`, the bump is `COALESCE(.., 0) + 1`.
//! A NULL lock is read as `None`; `lock_version_before_type_cast` of an unsaved record has no reader.

use loco_orm::cast;
use loco_orm::raw;
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm_conformance::ar::{LockedWithCustomColumn, LockedWithoutDefault};
use loco_orm_conformance::oracle::{check_sequence_ids, known_gap, unchecked, Dialect};
use loco_orm_conformance::prelude::*;

/// Why the raw nil of an unsaved lock column is not compared.
const BEFORE_CAST: &str =
    "a draft gives an unset lock column its value 0; it has no reader for the nil behind it";

#[tokio::test]
async fn locking__test_lock_without_default_sets_version_to_zero() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new().create().on(&tx).await.unwrap();
    let t1 = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    check("L289", &t1.lock_version.unwrap_or_default());
    check("L290", &t1.lock_version);
    // `LockWithoutDefault.new`: an unset lock column reads as version 0.
    let unsaved = LockedWithoutDefault::new();
    let held = unsaved.attribute(LockedWithoutDefault::lock_version);
    check("L283", &held);
    unchecked("L284", &["assert_nil"], BEFORE_CAST);
}

#[tokio::test]
async fn locking__test_lock_with_custom_column_without_default_sets_version_to_zero() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithCustomColumn::new()
        .create()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithCustomColumn::find(t1.id).on(&tx).await.unwrap();
    check("L433", &t1.custom_lock_version.unwrap_or_default());
    check("L434", &t1.custom_lock_version);
    // The same of an unsaved record with the renamed column.
    let unsaved = LockedWithCustomColumn::new();
    let held = unsaved.attribute(LockedWithCustomColumn::custom_lock_version);
    check("L427", &held);
    unchecked("L428", &["assert_nil"], BEFORE_CAST);
}

#[tokio::test]
async fn locking__test_lock_without_default_should_work_with_null_in_the_database() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithoutDefault::last().on(&tx).await.unwrap().unwrap();
    let t2 = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    // The stored NULL reads as `None` (`.._before_type_cast` is nil) and counts as version 0.
    check("L353", &t1.lock_version.unwrap_or_default());
    check("L354", &t1.lock_version);
    check("L355", &t2.lock_version.unwrap_or_default());
    check("L356", &t2.lock_version);

    let saved = t1
        .change()
        .set(LockedWithoutDefault::title, "new title1")
        .update()
        .on(&tx)
        .await;
    check("L361", &saved.is_ok());
    let saved = saved.unwrap();
    check("L362", &saved.lock_version);
    check("L363", &saved.title);

    let pending = t2.change().set(LockedWithoutDefault::title, "new title2");
    check_err("L365", &pending.clone().update().on(&tx).await);
    // The refused record keeps its version and its pending title.
    let version = pending.attribute(LockedWithoutDefault::lock_version);
    check("L366", &version.unwrap_or_default());
    check("L367", &pending.attribute(LockedWithoutDefault::title));
}

#[tokio::test]
async fn locking__test_lock_with_custom_column_without_default_should_work_with_null_in_the_database(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults_cust(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithCustomColumn::last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let t2 = LockedWithCustomColumn::find(t1.id).on(&tx).await.unwrap();
    // The stored NULL reads as `None` (`.._before_type_cast` is nil) and counts as version 0.
    check("L443", &t1.custom_lock_version.unwrap_or_default());
    check("L444", &t1.custom_lock_version);
    check("L445", &t2.custom_lock_version.unwrap_or_default());
    check("L446", &t2.custom_lock_version);

    let saved = t1
        .change()
        .set(LockedWithCustomColumn::title, "new title1")
        .update()
        .on(&tx)
        .await;
    check("L451", &saved.is_ok());
    let saved = saved.unwrap();
    check("L452", &saved.custom_lock_version);
    check("L453", &saved.title);

    let pending = t2.change().set(LockedWithCustomColumn::title, "new title2");
    check_err("L455", &pending.clone().update().on(&tx).await);
    // The refused record keeps its version and its pending title.
    let version = pending.attribute(LockedWithCustomColumn::custom_lock_version);
    check("L456", &version.unwrap_or_default());
    check("L457", &pending.attribute(LockedWithCustomColumn::title));
}

#[tokio::test]
async fn locking__test_update_with_lock_version_without_default_should_work_on_dirty_value_before_type_cast(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithoutDefault::last().on(&tx).await.unwrap().unwrap();
    check("L374", &t1.lock_version.unwrap_or_default());
    check("L375", &t1.lock_version);
    // `t1.lock_version = t1.lock_version; t1.update!(title: "new title1")`
    let assigned = t1.change().expect_lock_version(0);
    let saved = assigned
        .clone()
        .set(LockedWithoutDefault::title, "new title1")
        .update()
        .on(&tx)
        .await;
    check("L382", &saved.is_ok());
    check(
        "L379",
        &assigned.attribute(LockedWithoutDefault::lock_version),
    );
    check(
        "L380",
        &assigned.attribute(LockedWithoutDefault::lock_version),
    );
    let saved = saved.unwrap();
    check("L383", &saved.lock_version);
    check("L384", &saved.title);
}

#[tokio::test]
async fn locking__test_destroy_with_lock_version_without_default_should_work_on_dirty_value_before_type_cast(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithoutDefault::last().on(&tx).await.unwrap().unwrap();
    check("L391", &t1.lock_version.unwrap_or_default());
    check("L392", &t1.lock_version);
    // `t1.lock_version = t1.lock_version`
    let assigned = t1.change().expect_lock_version(0);
    check(
        "L396",
        &assigned.attribute(LockedWithoutDefault::lock_version),
    );
    check(
        "L397",
        &assigned.attribute(LockedWithoutDefault::lock_version),
    );
    // The id depends on the rows earlier tests left in Rails' table.
    // Rails' record holds the assigned version.
    let copy = LockedWithoutDefault {
        lock_version: assigned.attribute(LockedWithoutDefault::lock_version),
        ..t1.clone()
    };
    check_sequence_ids(
        "L399",
        &t1.destroy().on(&tx).await.map(|()| copy.clone()),
        "id",
    );
    check(
        "L400",
        &LockedWithoutDefault::find(copy.id).on(&tx).await.is_err(),
    );
}

#[tokio::test]
async fn locking__test_destroy_existing_object_with_locking_column_value_null_in_the_database() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithoutDefault::last().on(&tx).await.unwrap().unwrap();
    // The stored NULL reads as `None` and counts as version 0: the destroy matches the row.
    check("L651", &t1.lock_version.unwrap_or_default());
    check("L652", &t1.lock_version);
    let id = t1.id;
    t1.destroy().on(&tx).await.unwrap();
    check(
        "L656",
        &LockedWithoutDefault::find(id).on(&tx).await.is_err(),
    );
}

// `dirty_test.rb` blank-to-NULL rows (D575). Rails assigns `""` and `nil` and both leave a NULL
// column unchanged; the typed setter takes the NULL (`None`), so the `""` half has no counterpart
// and the loop runs once per Rails iteration over the same NULL write.
use loco_orm_conformance::models::{NumericData, Pirate, Topic};

#[tokio::test]
async fn dirty__test_nullable_number_not_marked_as_changed_if_new_value_is_blank() {
    let _cx = Cx::new(&[]).await;
    for value in [cast::integer(""), None] {
        let value = value.map(|id| i32::try_from(id).unwrap());
        let row = Pirate::new().set(Pirate::parrot_id, value);
        check("L188", &!row.will_save_change_to(Pirate::parrot_id));
        check("L189", &row.attribute_change(Pirate::parrot_id));
    }
}

#[tokio::test]
async fn dirty__test_nullable_decimal_not_marked_as_changed_if_new_value_is_blank() {
    let _cx = Cx::new(&[]).await;
    for value in [cast::decimal(""), None] {
        let row = NumericData::new().set(NumericData::bank_balance, value);
        check("L198", &!row.will_save_change_to(NumericData::bank_balance));
        check("L199", &row.attribute_change(NumericData::bank_balance));
    }
}

#[tokio::test]
async fn dirty__test_nullable_float_not_marked_as_changed_if_new_value_is_blank() {
    let _cx = Cx::new(&[]).await;
    for value in [cast::float(""), None] {
        let row = NumericData::new().set(NumericData::temperature, value);
        check("L208", &!row.will_save_change_to(NumericData::temperature));
        check("L209", &row.attribute_change(NumericData::temperature));
    }
}

/// `topics` with a zone-aware `written_on`.
#[model(table_name = "topics")]
struct EdinburghTopic {
    id: Id<EdinburghTopic>,
    written_on: Option<Attr<ZonedAttr>>,
}

#[tokio::test]
async fn dirty__test_nullable_datetime_not_marked_as_changed_if_new_value_is_blank() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    with_zone(TimeZone::named("Edinburgh").unwrap(), async {
        let topic = EdinburghTopic::new().create().on(&tx).await.unwrap();
        check("L219", &topic.written_on.map(|w| w.0.utc()));
        // `["", nil]`: a blank string casts to nil.
        for blank in [Some(""), None] {
            let blank = blank.and_then(|b| Attr::<ZonedAttr>::cast(b).unwrap());
            let topic = EdinburghTopic::find(topic.id).on(&tx).await.unwrap();
            let change = topic.change().set(EdinburghTopic::written_on, blank);
            let written = change.attribute(EdinburghTopic::written_on);
            check("L223", &written.map(|w| w.0.utc()));
            check(
                "L224",
                &!change.will_save_change_to(EdinburghTopic::written_on),
            );
        }
    })
    .await;
}

/// Whether a topic of this title is stored (`persisted?`).
async fn topic_stored(title: &str, tx: &Transaction<'_>) -> bool {
    Topic::filter(Topic::title.eq(title))
        .exists()
        .on(tx)
        .await
        .unwrap()
}

/// `Topic.build(title: ..)` (D93): a value of `Topic::new()`, nothing written.
#[tokio::test]
async fn persistence__test_build() {
    // `persisted?`: a draft does not say so itself (D6282), so the table is asked.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new().set(Topic::title, "New Topic");
    check("L638", &topic.attribute(Topic::title));
    check("L639", &!topic_stored("New Topic", &tx).await);
}

#[tokio::test]
async fn persistence__test_build_many() {
    // `persisted?`: a draft does not say so itself (D6282), so the table is asked.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topics: Vec<_> = ["first", "second"]
        .into_iter()
        .map(|title| Topic::new().set(Topic::title, title))
        .collect();
    let titles: Vec<_> = topics.iter().map(|t| t.attribute(Topic::title)).collect();
    check("L644", &titles);
    check("L645", &!topic_stored("first", &tx).await);
    check("L645#1", &!topic_stored("second", &tx).await);
}
