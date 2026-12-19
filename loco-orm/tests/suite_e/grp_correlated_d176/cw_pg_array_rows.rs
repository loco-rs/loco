//! D1506: the Rails `pg/array` rows `multi_dimensional` (strings, integers, empty strings,
//! flatten) and `contains_nils`, on the typed forms `Vec<Vec<T>>` (D781) and
//! `Vec<Option<T>>` (D780). PostgreSQL only; SQLite has no arrays.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cw_arr_rows")]
pub struct Rows {
    pub id: Id<Rows>,
    pub grid: Vec<Vec<String>>,
    pub nums: Vec<Vec<i32>>,
    pub holes: Vec<Option<String>>,
}

fn s(v: &str) -> String {
    v.to_owned()
}

#[tokio::test]
async fn postgres_array_rows() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS cw_arr_rows",
        "CREATE TABLE cw_arr_rows (id bigserial PRIMARY KEY, grid text[][] NOT NULL, \
         nums integer[][] NOT NULL, holes text[] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }

    // test_multi_dimensional_with_strings / _with_integers
    let row = Rows::new()
        .set(Rows::grid, vec![vec![s("a"), s("b")], vec![s("c"), s("d")]])
        .set(Rows::nums, vec![vec![1, 2], vec![3, 4]])
        .set(Rows::holes, vec![])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Rows::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.grid, vec![vec![s("a"), s("b")], vec![s("c"), s("d")]]);
    assert_eq!(found.nums, vec![vec![1, 2], vec![3, 4]]);

    // test_with_multi_dimensional_empty_strings: "" is a value, not a NULL
    let row = Rows::new()
        .set(Rows::grid, vec![vec![s(""), s("")], vec![s(""), s("x")]])
        .set(Rows::nums, vec![])
        .set(Rows::holes, vec![])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Rows::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.grid, vec![vec![s(""), s("")], vec![s(""), s("x")]]);

    // multi_dimensional flatten: the server's flattened view equals the typed rows' concat
    let flat: Vec<String> = found.grid.concat();
    assert_eq!(flat, vec![s(""), s(""), s(""), s("x")]);
    let (joined,) = raw::query::<(String,)>(
        "SELECT array_to_string(grid, '|') FROM cw_arr_rows ORDER BY id DESC LIMIT 1",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(joined, "|||x");

    // test_contains_nils: NULL elements survive, and "" stays distinct from NULL
    let row = Rows::new()
        .set(Rows::grid, vec![])
        .set(Rows::nums, vec![])
        .set(Rows::holes, vec![Some(s("a")), None, Some(s("")), None])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Rows::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.holes, vec![Some(s("a")), None, Some(s("")), None]);
    raw::execute("DROP TABLE cw_arr_rows")
        .run()
        .on(&db)
        .await
        .unwrap();
}
