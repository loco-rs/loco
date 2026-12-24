//! Which value goes to which placeholder, in the statements that write many at once.
use loco_orm::raw;
use loco_orm::types::CompositeKey;

use super::keyed::{Face, Mood, Place};
use super::*;

/// The text of a big insert is kept for the next one of its shape. A value that needs a cast in the text, as a
/// native enum does, is written out each time.
#[tokio::test]
async fn a_big_insert_of_enums_can_be_repeated() {
    for options in targets("own_qb_faces").await.into_iter().skip(1) {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TYPE own_mood AS ENUM ('sad', 'ok')").await;
        run(
            &db,
            "CREATE TABLE faces (id bigserial PRIMARY KEY, mood own_mood DEFAULT 'sad')",
        )
        .await;
        let mood = |i: i64| match i % 3 {
            0 => Some(Mood::Okay),
            1 => None,
            _ => Some(Mood::Sad),
        };
        for round in 0..4 {
            let faces = (0..20).map(|i| Face::new().set(Face::mood, mood(i + round)));
            Face::insert_all(faces).run().on(&db).await.unwrap();
        }
        let read = Face::query().order(Face::id.asc()).all().on(&db).await;
        let read: Vec<_> = read.unwrap().into_iter().map(|f| f.mood).collect();
        let want: Vec<_> = (0..4)
            .flat_map(|r| (0..20).map(move |i| mood(i + r)))
            .collect();
        assert_eq!(read, want);
        db.close().await;
    }
}

/// Each value of a big insert lands in its own row and column, the first time and when the text is used again.
#[tokio::test]
async fn a_big_insert_keeps_rows_and_columns_apart() {
    for options in targets("own_qb_places").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE places (row_no bigint, col_no bigint, name text NOT NULL, PRIMARY KEY (row_no, col_no))").await;
        // Short ones too: below the size where the text is kept.
        let mut want = Vec::new();
        for (round, many) in (0_i64..).zip([20, 20, 5, 5, 20]) {
            let rows: Vec<_> = (0..many)
                .map(|i| (round, 100 * round + i, format!("{round}/{i}")))
                .collect();
            let places = rows.iter().map(|(row, col, name)| {
                Place::new()
                    .set(Place::row_no, *row)
                    .set(Place::col_no, *col)
                    .set(Place::name, name.clone())
            });
            Place::insert_all(places).run().on(&db).await.unwrap();
            want.extend(rows);
        }
        let sql = "SELECT row_no, col_no, name FROM places ORDER BY row_no, col_no";
        let read = raw::query::<(i64, i64, String)>(sql).all().on(&db).await;
        assert_eq!(read.unwrap(), want);
        db.close().await;
    }
}

/// A composite key given as one value is a row value, its parts in order.
#[tokio::test]
async fn a_composite_key_is_one_row_value() {
    for options in targets("own_qb_pair").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE places (row_no bigint, col_no bigint, name text NOT NULL, PRIMARY KEY (row_no, col_no))").await;
        run(&db, "INSERT INTO places VALUES (1, 2, 'a'), (2, 1, 'b')").await;
        let pair = raw::condition("(row_no, col_no)").expr::<Id<Place, CompositeKey<(i64, i64)>>>();
        let found = Place::filter(pair.eq(Id::new(CompositeKey((2, 1)))));
        let found = found.all().on(&db).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "b");
        db.close().await;
    }
}
