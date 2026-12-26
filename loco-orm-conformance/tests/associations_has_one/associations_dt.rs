//! Unit DT (D235): polymorphic and inverse remainders of the associations area.
use loco_orm_conformance::ar::dt::{DtCar, DtWheel};
use loco_orm_conformance::fixtures::{members, sponsors};
use loco_orm_conformance::ser::record;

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
    let car = DtCar::new().create().on(&tx).await.unwrap();
    let wheel = DtWheel::new()
        .set(DtWheel::wheelable, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The create touched the car at the clock's instant; put the stamp back so the update's touch
    // is what moves it.
    let stale = touch_time().naive_utc() - chrono::Duration::days(3);
    DtCar::filter(DtCar::id.eq(car.id))
        .change()
        .set(DtCar::wheels_owned_at, Some(stale))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    wheel
        .change()
        .set(DtWheel::wheelable, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let car = car.reload().on(&tx).await.unwrap();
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
    use loco_orm_conformance::ar::assoc::ag::{
        AgSponsor, AgSponsorable, AgSponsorableRecord, AgThing, AgThingRecord,
    };
    use loco_orm_conformance::ar::assoc::ah::AhMember;
    let cx = Cx::new(&["sponsors", "members"]).await;
    let tx = cx.tx().await;
    let load = |tx| async move {
        AgSponsor::query()
            .includes(AgSponsor::sponsorable)
            .includes(AgSponsor::thing)
            .filter(AgSponsor::id.eq(Id::new(sponsors::MOUSTACHE_CLUB_SPONSOR_FOR_GROUCHO)))
            .first()
            .on(tx)
            .await
            .unwrap()
            .unwrap()
    };
    let sponsor = load(&tx).await;
    macro_rules! read {
        ($sponsor:expr) => {{
            let sponsorable = match $sponsor.sponsorable() {
                Some(AgSponsorableRecord::AhMember(m)) => record(m),
                None => unreachable!("sponsorable is set"),
            };
            let thing = match $sponsor.thing() {
                Some(AgThingRecord::AhMember(m)) => record(m),
                None => unreachable!("thing is set"),
            };
            (sponsorable, thing)
        }};
    }
    let (sponsorable, thing) = read!(sponsor);
    check("L1416", &sponsorable);
    check("L1417", &thing);
    // `sponsor.thing = other`: the alias writes the pair `sponsorable` reads
    let other = AhMember::find(members::SOME_OTHER_GUY)
        .on(&tx)
        .await
        .unwrap();
    AgSponsor::filter(AgSponsor::id.eq(sponsor.id))
        .change()
        .set(AgSponsor::thing, AgThing::AhMember(other.id))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let sponsor = load(&tx).await;
    let (sponsorable, thing) = read!(sponsor);
    check("L1421", &sponsorable);
    check("L1422", &thing);
    // `sponsor.sponsorable = groucho`: and the other way round
    AgSponsor::filter(AgSponsor::id.eq(sponsor.id))
        .change()
        .set(
            AgSponsor::sponsorable,
            AgSponsorable::AhMember(Id::new(members::GROUCHO)),
        )
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let sponsor = load(&tx).await;
    let (sponsorable, thing) = read!(sponsor);
    check("L1426", &sponsorable);
    check("L1427", &thing);
}
