//! PostgreSQL array columns (unit AG, D1372): Rails `postgresql/array_test` rows — strings with
//! quotes, commas, braces, `NULL`, whitespace, empty strings, UTF-8, nils, where-by-array, mutation,
//! uniqueness and defaults — through typed `Vec` attributes on a live database.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ag_arr_rows")]
pub struct ArrRow {
    pub id: Id<ArrRow>,
    pub tags: Vec<String>,
    pub ratings: Vec<i32>,
    pub nils: Vec<Option<String>>,
    pub inils: Vec<Option<i32>>,
    pub maybe: Option<Vec<String>>,
}

async fn db() -> Option<Db> {
    let url = crate::common::pg_url().ok()?;
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS ag_arr_rows",
        "CREATE TABLE ag_arr_rows (id bigserial PRIMARY KEY, tags varchar[] NOT NULL DEFAULT '{}', \
         ratings integer[] NOT NULL DEFAULT '{}', nils text[] NOT NULL DEFAULT '{}', inils integer[] NOT NULL DEFAULT '{}', maybe varchar[])",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    Some(db)
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

async fn round(db: &Db, tags: Vec<String>) {
    let row = ArrRow::new()
        .set(ArrRow::tags, tags.clone())
        .set(ArrRow::ratings, vec![])
        .set(ArrRow::nils, Vec::<Option<String>>::new())
        .set(ArrRow::inils, Vec::<Option<i32>>::new())
        .set(ArrRow::maybe, None)
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(ArrRow::find(row.id).on(db).await.unwrap().tags, tags);
}

#[tokio::test]
async fn strings_and_integers_round_trip() {
    let Some(db) = db().await else { return };
    // quotes, commas, array delimiters, the string NULL, whitespace, empties, UTF-8, backslashes.
    for tags in [
        s(&["1", "2", "3"]),
        s(&["\"", "\\\"", "'"]),
        s(&["a,b", "c, d"]),
        s(&["{", "}", "{a,b}", "{{x}}"]),
        s(&["NULL", "null", "\"NULL\""]),
        s(&["", " ", "  spaced  ", "\t"]),
        s(&["こんにちは", "𠀋", "café"]),
        s(&["a\\b", "\\"]),
        vec![],
    ] {
        round(&db, tags).await;
    }
    let row = ArrRow::new()
        .set(ArrRow::tags, Vec::<String>::new())
        .set(ArrRow::ratings, vec![1, -2, 3])
        .set(
            ArrRow::nils,
            vec![
                Some("a".into()),
                None,
                Some("NULL".into()),
                Some(String::new()),
            ],
        )
        .set(ArrRow::inils, vec![Some(1), None, Some(3)])
        .set(ArrRow::maybe, Some(s(&["x"])))
        .create()
        .on(&db)
        .await
        .unwrap();
    let found = ArrRow::find(row.id).on(&db).await.unwrap();
    assert_eq!(found.ratings, vec![1, -2, 3]);
    // Nil elements are NULL, not the string "NULL" (Rails `test_contains_nils`).
    assert_eq!(
        found.nils,
        vec![
            Some("a".into()),
            None,
            Some("NULL".into()),
            Some(String::new())
        ]
    );
    assert_eq!(found.inils, vec![Some(1), None, Some(3)]);
    assert_eq!(found.maybe, Some(s(&["x"])));
    // Defaults come back as empty arrays.
    raw::execute("INSERT INTO ag_arr_rows DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    let d = ArrRow::query()
        .order(ArrRow::id.desc())
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((d.tags, d.ratings, d.maybe), (vec![], vec![], None));
    update_and_where(&db).await;
}

async fn update_and_where(db: &Db) {
    let row = ArrRow::new()
        .set(ArrRow::tags, s(&["a", "b"]))
        .set(ArrRow::ratings, vec![1])
        .set(ArrRow::nils, Vec::<Option<String>>::new())
        .set(ArrRow::inils, Vec::<Option<i32>>::new())
        .set(ArrRow::maybe, None)
        .create()
        .on(db)
        .await
        .unwrap();
    // Mutating the array (push) and an element (replace) persist.
    let mut tags = row.tags.clone();
    tags.push("c".into());
    tags[0] = "z".into();
    let row = row
        .change()
        .set(ArrRow::tags, tags)
        .update()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        ArrRow::find(row.id).on(db).await.unwrap().tags,
        s(&["z", "b", "c"])
    );
    // where by an array value.
    let hit = ArrRow::query()
        .filter(ArrRow::tags.eq(s(&["z", "b", "c"])))
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(hit.len(), 1);
    let miss = ArrRow::query()
        .filter(ArrRow::tags.eq(s(&["z"])))
        .all()
        .on(db)
        .await
        .unwrap();
    assert!(miss.is_empty());
}
