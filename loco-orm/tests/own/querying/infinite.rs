//! `infinity` in time-zone-aware columns (PostgreSQL).
use loco_orm::pg::Infinitable;
use loco_orm::types::cast::DateAttr;
use loco_orm::types::{Attr, AttributeInput, DateTimeAttr};
use loco_orm::zone::{with_zone, InfinitableZoned, TimeZone, Zoned};
use loco_orm::{Dialect, Error};

use super::*;

#[model(table_name = "passes")]
pub struct Pass {
    pub id: Id<Pass>,
    #[column(precision = 0)]
    pub until: Option<InfinitableZoned>,
}

#[model(table_name = "passes")]
pub struct Dated {
    pub id: Id<Dated>,
    pub until: Option<Zoned>,
}

fn cast(input: impl Into<AttributeInput>) -> Option<InfinitableZoned> {
    InfinitableZoned::cast(input).unwrap()
}

/// `infinity` and `-infinity` are stored, found, compared and read back; a finite time is as before.
#[tokio::test]
async fn a_zoned_column_holds_infinity() {
    for options in targets("own_in_zoned").await {
        let db = Db::connect_with(options).await.unwrap();
        if db.dialect() == Dialect::Sqlite {
            continue;
        }
        for kind in ["timestamp", "timestamptz"] {
            run(&db, "DROP TABLE IF EXISTS passes").await;
            run(
                &db,
                &format!("CREATE TABLE passes (id bigserial PRIMARY KEY, until {kind})"),
            )
            .await;
            let zone = TimeZone::named("Pacific Time (US & Canada)").unwrap();
            with_zone(zone, async {
                let inputs: [AttributeInput; 6] = [
                    "infinity".to_owned().into(),
                    "-infinity".to_owned().into(),
                    f64::INFINITY.into(),
                    f64::NEG_INFINITY.into(),
                    "2012-02-20 10:00:00.75".to_owned().into(),
                    "Infinity".to_owned().into(),
                ];
                for input in inputs {
                    Pass::new()
                        .set(Pass::until, cast(input))
                        .create()
                        .on(&db)
                        .await
                        .unwrap();
                }
                let rows = Pass::query()
                    .order(Pass::id.asc())
                    .pluck(Pass::until)
                    .on(&db)
                    .await
                    .unwrap();
                let rows: Vec<_> = rows.into_iter().map(|r| r.map(|a| a.0)).collect();
                assert_eq!(rows[0], Some(Infinitable::Infinity));
                assert_eq!(rows[1], Some(Infinitable::NegInfinity));
                assert_eq!(rows[2], Some(Infinitable::Infinity));
                assert_eq!(rows[3], Some(Infinitable::NegInfinity));
                let finite = rows[4].unwrap();
                let shown = finite.finite().unwrap();
                assert_eq!(shown.to_rails_string(), "2012-02-20 10:00:00 -0800");
                assert_eq!(shown.utc().to_rfc3339(), "2012-02-20T18:00:00+00:00");
                // Any other spelling is no time, as in Rails.
                assert_eq!(rows[5], None);

                let found = |at: &str| Pass::filter(Pass::until.eq(cast(at.to_owned()).unwrap()));
                assert_eq!(found("infinity").count().on(&db).await.unwrap(), 2);
                assert_eq!(found("-infinity").count().on(&db).await.unwrap(), 2);
                let pass = found("infinity").first().on(&db).await.unwrap().unwrap();
                let same = pass.change().set(Pass::until, cast(f64::INFINITY));
                assert!(!same.has_changes_to_save());

                Pass::query()
                    .filter(Pass::id.ne(Id::new(0)))
                    .change()
                    .set(Pass::until, cast(Infinitable::NegInfinity))
                    .update_all()
                    .on(&db)
                    .await
                    .unwrap();
                assert_eq!(found("-infinity").count().on(&db).await.unwrap(), 6);

                // The type without an infinity says so instead of reading NULL.
                let read = Dated::first().on(&db).await;
                assert!(matches!(read, Err(Error::Decode { .. })), "{read:?}");
            })
            .await;
        }
        db.close().await;
    }
}

/// A type that cannot hold an infinity refuses it; it does not become NULL.
#[test]
fn an_infinity_is_never_cast_to_null() {
    let inputs: [AttributeInput; 4] = [
        "infinity".to_owned().into(),
        "-infinity".to_owned().into(),
        f64::INFINITY.into(),
        f64::NEG_INFINITY.into(),
    ];
    for input in inputs {
        for failed in [
            Zoned::cast(input.clone()).err(),
            Attr::<DateAttr>::cast(input.clone()).err(),
            Attr::<DateTimeAttr<6>>::cast(input.clone()).err(),
        ] {
            assert!(
                matches!(failed, Some(Error::ValueOutOfRange { .. })),
                "{input:?}: {failed:?}"
            );
        }
    }
    assert!(Zoned::cast("garbage".to_owned()).unwrap().is_none());
    assert!(Zoned::cast(f64::NAN).unwrap().is_none());
}
