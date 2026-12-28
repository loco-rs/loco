//! `dup_test.rb` rows (D3612): `new_from` is Rails' `dup` of a stored record (D741): the managed
//! timestamps are not copied, and the copy gets its own on create; a record created inside a
//! transaction that rolls back is not stored afterwards.
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::bm_d::Topic as StampedTopic;
use loco_orm_conformance::oracle::{check_err, check_held};
use loco_orm_conformance::prelude::*;

/// `Movie` (`movie.rb`): `validates_presence_of :name`.
#[model(table_name = "movies")]
pub struct XqMovie {
    #[primary_key]
    pub movieid: i64,
    #[validate(presence)]
    pub name: Option<String>,
}

#[tokio::test]
async fn dup__test_dup_timestamps_are_cleared() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = StampedTopic::query()
        .order(StampedTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_held("L106", &["refute_nil"], topic.updated_at.is_some());
    check_held("L107", &["refute_nil"], topic.created_at.is_some());
    // `topic.updated_at -= 3.days`: a change to the value in hand.
    let mut topic = topic;
    topic.updated_at = topic.updated_at.map(|t| t - chrono::Duration::days(3));
    let new_topic = StampedTopic::new_from(&topic);
    check("L114", &new_topic.attribute(StampedTopic::updated_at));
    check("L115", &new_topic.attribute(StampedTopic::created_at));
    let saved = new_topic.create().on(&tx).await.unwrap();
    check_held("L118", &["refute_nil"], saved.updated_at.is_some());
    check_held("L119", &["refute_nil"], saved.created_at.is_some());
}

#[tokio::test]
async fn dup__test_dup_record_not_persisted_after_rollback_transaction() {
    // The record itself does not learn of the rollback (`differences.md`): the table is asked (D6282).
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let mut created = None;
    let outcome = tx
        .transaction::<_, _, Error>(async |sp| {
            let movie = XqMovie::new()
                .set(XqMovie::name, Some("test".to_owned()))
                .create()
                .on(sp)
                .await?;
            created = Some(movie.movieid);
            // `duped = movie.dup; duped.name = nil; duped.save!`
            XqMovie::new_from(&movie)
                .set(XqMovie::name, None)
                .create()
                .on(sp)
                .await?;
            Ok(())
        })
        .await;
    check_err("L192", &outcome);
    // `assert_not movie.persisted?`: the row the rolled-back transaction wrote is not stored.
    let stored = match created {
        Some(id) => XqMovie::query()
            .filter(XqMovie::movieid.eq(id))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
        None => false,
    };
    check("L201", &stored);
}

/// `parrots_pirates`: a join table with no primary key.
#[model(table_name = "parrots_pirates", primary_key = none)]
pub struct XqParrotsPirate {
    pub parrot_id: Option<i64>,
    pub pirate_id: Option<i64>,
}

/// `klass.create!` on a keyless table, then `record.dup` raises nothing (D3612): `new_from` copies a
/// keyless record (there is no key to leave out).
#[tokio::test]
async fn dup__test_dup_without_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let record = XqParrotsPirate::new().create().on(&tx).await;
    let duped = record.as_ref().map(XqParrotsPirate::new_from);
    loco_orm_conformance::oracle::check_holds(
        "L184",
        duped.is_ok_and(|d| {
            d.attribute(XqParrotsPirate::parrot_id).is_none()
                && d.attribute(XqParrotsPirate::pirate_id).is_none()
        }),
    );
}

/// `Topic.validates_presence_of :title` (`repair_validations(Topic)`).
#[model(table_name = "topics")]
pub struct XqValidTopic {
    #[primary_key]
    pub id: i64,
    #[validate(presence)]
    pub title: Option<String>,
}

/// `topic = Topic.new(title: "Literature"); duped = topic.dup`: a copy of an unsaved record validates on
/// its own; blanking one title leaves the other record's validity alone, in both directions.
#[tokio::test]
async fn dup__test_dup_validity_is_independent() {
    let _cx = Cx::new(&["topics"]).await;
    let topic = XqValidTopic::new().set(XqValidTopic::title, Some("Literature".to_owned()));
    let topic_valid_first = topic.validate().is_ok();
    let duped = topic.clone().set(XqValidTopic::title, None);
    check_held("L159", &["assert_predicate"], duped.validate().is_err());
    let topic = topic.set(XqValidTopic::title, None);
    let duped = duped.set(XqValidTopic::title, Some("Mathematics".to_owned()));
    check_held("L163", &["assert_predicate"], topic.validate().is_err());
    check_held(
        "L164",
        &["assert_predicate"],
        duped.validate().is_ok() && topic_valid_first,
    );
}
