//! D781: two-dimensional array columns (`Vec<Vec<T>>`) on PostgreSQL; SQLite has no arrays.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "in_arr_grid")]
pub struct Grid {
    pub id: Id<Grid>,
    pub cells: Vec<Vec<i32>>,
    pub names: Vec<Vec<String>>,
    pub flags: Vec<Vec<bool>>,
}

#[tokio::test]
async fn postgres_two_dimensional() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS in_arr_grid",
        "CREATE TABLE in_arr_grid (id bigserial PRIMARY KEY, cells integer[][] NOT NULL, \
         names text[][] NOT NULL, flags boolean[][] NOT NULL)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let row = Grid::new()
        .set(Grid::cells, vec![vec![1, 2, 3], vec![4, 5, 6]])
        .set(
            Grid::names,
            vec![
                vec!["a".into(), "b,c".into()],
                vec!["d".into(), "e\"f".into()],
            ],
        )
        .set(Grid::flags, vec![vec![true, false], vec![false, true]])
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = Grid::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.cells, vec![vec![1, 2, 3], vec![4, 5, 6]]);
    assert_eq!(
        found.names,
        vec![
            vec!["a".to_owned(), "b,c".into()],
            vec!["d".into(), "e\"f".into()]
        ]
    );
    assert_eq!(found.flags, vec![vec![true, false], vec![false, true]]);

    let empty = Grid::new()
        .set(Grid::cells, vec![])
        .set(Grid::names, vec![])
        .set(Grid::flags, vec![])
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(Grid::find(empty.id).on(&db).await.unwrap().cells.is_empty());
    raw::execute("DROP TABLE in_arr_grid")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite_has_no_arrays() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE in_arr_grid (id integer PRIMARY KEY, cells text, names text, flags text)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let made = Grid::new()
        .set(Grid::cells, vec![vec![1]])
        .set(Grid::names, vec![vec!["a".into()]])
        .set(Grid::flags, vec![vec![true]])
        .create()
        .on(&db)
        .await;
    assert!(made.is_err());
}
