//! PostgreSQL array columns, second pass (unit AG, D1372): multi-dimensional values, uniqueness
//! over an array column, and a fixture row with an array (Rails `postgresql/array_test`).
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ag_arr_more")]
pub struct ArrMore {
    pub id: Id<ArrMore>,
    #[validate(uniqueness)]
    pub tags: Vec<String>,
    pub grid: Vec<Vec<String>>,
    pub nums: Vec<Vec<i32>>,
}

#[tokio::test]
async fn multi_dimensional_and_uniqueness() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS ag_arr_more",
        "CREATE TABLE ag_arr_more (id bigserial PRIMARY KEY, tags varchar[] NOT NULL DEFAULT '{}', grid varchar[][] NOT NULL DEFAULT '{}', nums integer[][] NOT NULL DEFAULT '{}')",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    // Uniqueness validation over an array value.
    ArrMore::new()
        .set(ArrMore::tags, vec!["a".to_owned(), "b".to_owned()])
        .set(ArrMore::grid, Vec::<Vec<String>>::new())
        .set(ArrMore::nums, Vec::<Vec<i32>>::new())
        .create()
        .on(&db)
        .await
        .unwrap();
    let dup = ArrMore::new()
        .set(ArrMore::tags, vec!["a".to_owned(), "b".to_owned()])
        .set(ArrMore::grid, Vec::<Vec<String>>::new())
        .set(ArrMore::nums, Vec::<Vec<i32>>::new())
        .create()
        .on(&db)
        .await;
    println!("dup: {dup:?}");
    assert!(dup.is_err(), "duplicate array must fail validation");
    // Two-dimensional values, with the characters that need quoting, round-trip.
    let grid = vec![
        vec!["a b".to_owned(), "c,d".to_owned()],
        vec!["\"q\"".to_owned(), "NULL".to_owned()],
        vec!["{x}".to_owned(), String::new()],
    ];
    let nums = vec![vec![1, -2], vec![3, 4]];
    let row = ArrMore::new()
        .set(ArrMore::tags, vec!["z".to_owned()])
        .set(ArrMore::grid, grid.clone())
        .set(ArrMore::nums, nums.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = ArrMore::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.grid, grid);
    assert_eq!(found.nums, nums);
    // Written by SQL, a ragged or deeper array is refused, not flattened.
    raw::execute("INSERT INTO ag_arr_more (tags, grid) VALUES ('{q}', '{{{a}}}')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows = ArrMore::query().all().on(&db).await;
    assert!(rows.is_err(), "{rows:?}");
    raw::execute("DROP TABLE ag_arr_more")
        .run()
        .on(&db)
        .await
        .unwrap();
}
