//! Unit DT (D235): polymorphic and inverse remainders of the associations area.
use crate::common::gap;
use loco_orm_conformance::ar::dt::{DtCar, DtWheel};
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::prelude::*;

/// `travel_to(1.day.ago.round)`: the clock of the touch row.
fn touch_time() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

/// `wheel.update!(wheelable: nil)` moves the old parent's `wheels_owned_at` (`touch: :col`).
#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_name_touch_old_belongs_to_model(
) {
    let cx = Cx::at(&[], touch_time()).await;
    let tx = cx.tx().await;
    let car = DtCar::new().create(&tx).await.unwrap();
    let wheel = DtWheel::new().wheelable(car.id).create(&tx).await.unwrap();
    // The create touched the car at the clock's instant; put the stamp back so the update's touch
    // is what moves it.
    let stale = touch_time().naive_utc() - chrono::Duration::days(3);
    DtCar::filter(DtCar::id.eq(car.id))
        .change()
        .wheels_owned_at(Some(stale))
        .update_all(&tx)
        .await
        .unwrap();
    wheel.change().wheelable(None).update(&tx).await.unwrap();
    let car = car.reload(&tx).await.unwrap();
    check_instants(
        "L1468",
        Instants::Equal,
        touch_time().naive_utc(),
        car.wheels_owned_at.unwrap_or_default(),
    );
}

/// `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type, foreign_key: :sponsorable_id`
/// next to `belongs_to :sponsorable, polymorphic: true`: two association names over the same two columns.
#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_foreign_type() {
    // Rails L1411: `sponsor.thing = other` moves what `sponsor.sponsorable` reads (GAPS-PP polymorphic-alias)
    if gap("polymorphic-alias") {
        return;
    }
    unreachable!("known gap: polymorphic-alias");
}
