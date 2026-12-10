//! `array_test#test_mutate_array`, `test_mutate_value_in_array` (ST, D1420): the typed form is
//! copy, edit, set; the changeset sees the difference and `update` persists it. Rails'
//! `x.tags << "three"` has no form because a record never changes in place (SPEC §12.8).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "st_arr_mut")]
pub struct ArrMut {
    pub id: Id<ArrMut>,
    pub tags: Vec<String>,
}

#[tokio::test]
async fn copy_edit_set_marks_dirty_and_persists() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS st_arr_mut",
        "CREATE TABLE st_arr_mut (id bigserial PRIMARY KEY, tags text[] NOT NULL)",
    ] {
        raw::execute(sql).run(&db).await.unwrap();
    }
    let x = ArrMut::new()
        .tags(vec!["one".to_string(), "two".to_string()])
        .create(&db)
        .await
        .unwrap();

    // push
    let mut tags = x.tags.clone();
    tags.push("three".into());
    let change = x.clone().change().tags(tags);
    assert!(change.is_changed());
    assert!(change.will_save_change_to(ArrMut::tags));
    let x = change.update(&db).await.unwrap();
    let x = ArrMut::find(x.id, &db).await.unwrap();
    assert_eq!(x.tags, ["one", "two", "three"]);
    assert!(!x.clone().change().is_changed());

    // set one element in place of the copy
    let mut tags = x.tags.clone();
    tags[0] = "uno".into();
    let x = x.change().tags(tags).update(&db).await.unwrap();
    let x = ArrMut::find(x.id, &db).await.unwrap();
    assert_eq!(x.tags, ["uno", "two", "three"]);
    assert!(!x.change().is_changed());
}
