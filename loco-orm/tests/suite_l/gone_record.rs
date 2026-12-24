//! A reload of, or a write to, a record whose row is gone names the model and the key, as
//! Rails' `RecordNotFound` does.

use loco_orm::prelude::*;

use super::common::sqlite;

#[model(table_name = "gone_marks")]
pub struct GoneMark {
    pub id: Id<GoneMark>,
    pub n: i64,
}

#[model(table_name = "gone_seats", primary_key = (row, seat))]
pub struct GoneSeat {
    pub row: i64,
    pub seat: i64,
    pub n: i64,
}

#[tokio::test]
async fn a_gone_record_is_named() {
    let db = sqlite().await;
    for sql in [
        "CREATE TABLE gone_marks (id INTEGER PRIMARY KEY, n integer NOT NULL DEFAULT 0)",
        "CREATE TABLE gone_seats (\"row\" integer, seat integer, n integer NOT NULL DEFAULT 0, \
         PRIMARY KEY (\"row\", seat))",
        "INSERT INTO gone_marks (id) VALUES (7)",
        "INSERT INTO gone_seats (\"row\", seat) VALUES (3, 4)",
    ] {
        loco_orm::raw::execute(sql).run().on(&db).await.unwrap();
    }
    let mark = GoneMark::find(7).on(&db).await.unwrap();
    let seat = GoneSeat::find((3, 4)).on(&db).await.unwrap();
    GoneMark::query()
        .all_rows()
        .delete_all()
        .on(&db)
        .await
        .unwrap();
    GoneSeat::query()
        .all_rows()
        .delete_all()
        .on(&db)
        .await
        .unwrap();

    let errors = [
        mark.reload().on(&db).await.unwrap_err(),
        mark.reload_unscoped().on(&db).await.unwrap_err(),
        mark.clone().destroy().on(&db).await.unwrap_err(),
        mark.change()
            .set(GoneMark::n, 1)
            .update()
            .on(&db)
            .await
            .unwrap_err(),
        mark.change()
            .set(GoneMark::n, 1)
            .update_columns()
            .on(&db)
            .await
            .unwrap_err(),
    ];
    for error in errors {
        assert!(error.is_not_found());
        assert_eq!(error.to_string(), "Couldn't find GoneMark with 'id'=7");
    }
    assert_eq!(
        seat.reload().on(&db).await.unwrap_err().to_string(),
        "Couldn't find GoneSeat with '[\"row\", \"seat\"]'=[3, 4]"
    );
}
