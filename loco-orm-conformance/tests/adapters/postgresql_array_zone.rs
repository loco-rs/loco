//! `adapters/postgresql/array_test.rb` `test_datetime_with_timezone_awareness` (D2933): a `timestamp[]` column that is
//! time-zone-aware reads every element as an `ActiveSupport::TimeWithZone` in `Time.zone`.
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput};
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm_conformance::oracle::{check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;

#[model(table_name = "pg_arrays")]
pub struct ZonedArray {
    pub id: Id<ZonedArray>,
    pub datetimes: Option<Vec<Attr<ZonedAttr>>>,
}

#[tokio::test]
async fn adapters__postgresql__array__test_datetime_with_timezone_awareness() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE pg_arrays (id bigserial PRIMARY KEY, datetimes timestamptz[])")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        // `time_string = Time.current.to_s`: the instant Rails recorded, as Pacific wall time.
        let time_string = "2026-12-10 11:42:48 -0800";
        let element = Attr::<ZonedAttr>::cast(AttributeInput::from(time_string))
            .unwrap()
            .unwrap();
        let record = ZonedArray::new().set(ZonedArray::datetimes, Some(vec![element.clone()]));
        let assigned = vec![element.0.utc()];
        check("L309", &assigned);
        check_passes("L310", element.0.time_zone() == pacific);
        let saved = record.create().on(cx.db()).await.unwrap();
        let reloaded = ZonedArray::find(saved.id).on(cx.db()).await.unwrap();
        let back = reloaded.datetimes.unwrap();
        check("L315", &back.iter().map(|t| t.0.utc()).collect::<Vec<_>>());
        check_passes("L316", back[0].0.time_zone() == pacific);
    })
    .await;
}
