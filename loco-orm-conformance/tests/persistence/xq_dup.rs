//! `dup_test.rb` rows (D3612): `new_from` is Rails' `dup` of a stored record (D741): the managed
//! timestamps are not copied, and the copy gets its own on create; a record created inside a
//! transaction that rolls back is not stored afterwards.
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::bm_d::Topic as StampedTopic;
use loco_orm_conformance::oracle::{check_err, check_held};
use loco_orm_conformance::prelude::*;

/// `Movie` (`movie.rb`): `validates_presence_of :name`.
#[model(table = "movies")]
pub struct XqMovie {
    #[key]
    pub movieid: i64,
    #[validate(presence)]
    pub name: Option<String>,
}

#[tokio::test]
async fn dup__test_dup_timestamps_are_cleared() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = StampedTopic::query()
        .order_by(StampedTopic::id)
        .first(&tx)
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
    let saved = new_topic.create(&tx).await.unwrap();
    check_held("L118", &["refute_nil"], saved.updated_at.is_some());
    check_held("L119", &["refute_nil"], saved.created_at.is_some());
}

#[tokio::test]
async fn dup__test_dup_record_not_persisted_after_rollback_transaction() {
    let cx = Cx::new(&["movies"]).await;
    let tx = cx.tx().await;
    let mut created = None;
    let outcome = tx
        .transaction::<_, _, Error>(async |sp| {
            let movie = XqMovie::new()
                .name(Some("test".to_owned()))
                .create(sp)
                .await?;
            created = Some(movie.movieid);
            // `duped = movie.dup; duped.name = nil; duped.save!`
            XqMovie::new_from(&movie).name(None).create(sp).await?;
            Ok(())
        })
        .await;
    check_err("L192", &outcome);
    // `assert_not movie.persisted?`: the row the rolled-back transaction wrote is not stored.
    let stored = match created {
        Some(id) => XqMovie::query()
            .filter(XqMovie::movieid.eq(id))
            .exists(&tx)
            .await
            .unwrap(),
        None => false,
    };
    check("L201", &stored);
}

/// `parrots_pirates`: a join table with no primary key.
#[model(table = "parrots_pirates", key = none)]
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
    let record = XqParrotsPirate::new().create(&tx).await;
    let duped = record.as_ref().map(XqParrotsPirate::new_from);
    loco_orm_conformance::oracle::check_holds(
        "L184",
        duped.is_ok_and(|d| {
            d.attribute(XqParrotsPirate::parrot_id).is_none()
                && d.attribute(XqParrotsPirate::pirate_id).is_none()
        }),
    );
}
