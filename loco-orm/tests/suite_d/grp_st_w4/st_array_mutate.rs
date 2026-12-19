//! `array_test#test_mutate_array`, `test_mutate_value_in_array` (ST, D1420): the typed form is
//! copy, edit, set; the changeset sees the difference and `update` persists it. Rails'
//! `x.tags << "three"` has no form because a record never changes in place (SPEC §12.8).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{Hstore, HstoreArray};
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_arr_mut")]
pub struct ArrMut {
    pub id: Id<ArrMut>,
    pub tags: Vec<String>,
    pub hstores: HstoreArray,
}

#[tokio::test]
async fn copy_edit_set_marks_dirty_and_persists() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS st_arr_mut",
        "CREATE EXTENSION IF NOT EXISTS hstore",
        "CREATE TABLE st_arr_mut (id bigserial PRIMARY KEY, tags text[] NOT NULL, hstores hstore[] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let x = ArrMut::new()
        .set(ArrMut::tags, vec!["one".to_string(), "two".to_string()])
        .set(
            ArrMut::hstores,
            HstoreArray::of([
                Hstore::from_iter([("a", "a")]),
                Hstore::from_iter([("b", "b")]),
            ]),
        )
        .create()
        .on(&db)
        .await
        .unwrap();

    // push
    let mut tags = x.tags.clone();
    tags.push("three".into());
    let change = x.clone().change().set(ArrMut::tags, tags);
    assert!(change.has_changes_to_save());
    assert!(change.will_save_change_to(ArrMut::tags));
    let x = change.update().on(&db).await.unwrap();
    let x = ArrMut::find(x.id).on(&db).await.unwrap();
    assert_eq!(x.tags, ["one", "two", "three"]);
    assert!(!x.clone().change().has_changes_to_save());

    // set one element in place of the copy
    let mut tags = x.tags.clone();
    tags[0] = "uno".into();
    let x = x
        .change()
        .set(ArrMut::tags, tags)
        .update()
        .on(&db)
        .await
        .unwrap();
    let x = ArrMut::find(x.id).on(&db).await.unwrap();
    assert_eq!(x.tags, ["uno", "two", "three"]);
    assert!(!x.clone().change().has_changes_to_save());

    // test_mutate_value_in_array: change one key of the first store on a copy
    let mut stores = x.hstores.clone();
    stores.0[0] = stores.0[0].clone().map(|h| h.with("a", "c"));
    let change = x.change().set(ArrMut::hstores, stores);
    assert!(change.has_changes_to_save());
    let x = change.update().on(&db).await.unwrap();
    let x = ArrMut::find(x.id).on(&db).await.unwrap();
    assert_eq!(x.hstores.0[0].as_ref().unwrap().get("a"), Some("c"));
    assert_eq!(x.hstores.0[1].as_ref().unwrap().get("b"), Some("b"));
    assert!(!x.change().has_changes_to_save());

    // Leave the shared database as found (D1401): a leftover hstore[] column
    // blocks `DROP EXTENSION hstore` in the extension tests of later runs.
    for sql in [
        "DROP TABLE IF EXISTS st_arr_mut",
        "DROP EXTENSION IF EXISTS hstore",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}
