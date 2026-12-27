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

#[model(table_name = "own_visits", timestamps)]
pub struct Visit {
    pub id: Id<Visit>,
    pub place: String,
    #[column(default)]
    pub note: Option<String>,
    pub at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

async fn visits(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, at) = if db.dialect() == Dialect::Postgres {
            ("bigserial PRIMARY KEY", "timestamptz")
        } else {
            ("INTEGER PRIMARY KEY", "datetime(6)")
        };
        run(
            &db,
            &format!(
                "CREATE TABLE own_visits (id {key}, place text NOT NULL, note text, at {at} NOT NULL, \
                 created_at {at} NOT NULL, updated_at {at} NOT NULL)"
            ),
        )
        .await;
        out.push(db);
    }
    out
}

/// The rows of a bulk insert may name their columns in another order, or set a timestamp themselves,
/// from one row to the next: each value is stored in its own column.
#[tokio::test]
async fn the_rows_of_a_bulk_insert_may_differ_in_order() {
    let at = |s: i64| Timestamp::from_timestamp(s, 0).unwrap();
    for db in visits("own_qb_visits").await {
        let rows = (0..40_i64).map(|i| {
            let new = Visit::new();
            let place = format!("place {i}");
            let note = Some(format!("note {i}"));
            match (i / 3) % 3 {
                0 => new
                    .set(Visit::place, place)
                    .set(Visit::note, note)
                    .set(Visit::at, at(i)),
                1 => new
                    .set(Visit::at, at(i))
                    .set(Visit::note, note)
                    .set(Visit::place, place),
                _ => new
                    .set(Visit::note, note)
                    .set(Visit::place, place)
                    .set(Visit::at, at(i)),
            }
        });
        Visit::insert_all(rows).run().on(&db).await.unwrap();
        let own = (40..44_i64).map(|i| {
            Visit::new()
                .set(Visit::created_at, at(1000 + i))
                .set(Visit::place, format!("place {i}"))
                .set(Visit::note, Some(format!("note {i}")))
                .set(Visit::at, at(i))
        });
        Visit::insert_all(own).run().on(&db).await.unwrap();
        let read = Visit::query()
            .order(Visit::id.asc())
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(read.len(), 44);
        for (i, visit) in (0..).zip(&read) {
            assert_eq!(visit.place, format!("place {i}"));
            assert_eq!(visit.note, Some(format!("note {i}")));
            assert_eq!(visit.at, at(i));
            assert_eq!(visit.created_at == at(1000 + i), i >= 40);
            assert_ne!(visit.updated_at, visit.at);
        }
        db.close().await;
    }
}

/// A moment is stored as the server itself reads its text, before 2000 and before 1970 too, and with a
/// part finer than the database keeps.
#[tokio::test]
async fn a_moment_is_stored_as_the_server_reads_its_text() {
    for db in visits("own_qb_moments").await {
        if db.dialect() != Dialect::Postgres {
            continue;
        }
        for text in [
            "2026-02-03T04:05:06.123456Z",
            "2000-01-01T00:00:00Z",
            "1999-12-31T23:59:59.999999Z",
            "1970-01-01T00:00:00Z",
            "1969-12-31T23:59:59.000001Z",
            "0044-03-15T12:00:00.5Z",
            "9999-12-31T23:59:59.999999Z",
        ] {
            let at: Timestamp = text.parse().unwrap();
            let visit = Visit::new()
                .set(Visit::place, text.to_owned())
                .set(Visit::at, at);
            let id = visit.create().on(&db).await.unwrap().id;
            assert_eq!(Visit::find(id).on(&db).await.unwrap().at, at, "{text}");
        }
        let wrong = Visit::filter(raw::condition("at <> place::timestamptz"));
        assert_eq!(wrong.count().on(&db).await.unwrap(), 0);
        // Finer than a microsecond: the part below is dropped, as it was.
        let fine: Timestamp = "2026-02-03T04:05:06.123456789Z".parse().unwrap();
        let visit = Visit::new()
            .set(Visit::place, "fine".to_owned())
            .set(Visit::at, fine);
        let id = visit.create().on(&db).await.unwrap().id;
        let kept: Timestamp = "2026-02-03T04:05:06.123456Z".parse().unwrap();
        assert_eq!(Visit::find(id).on(&db).await.unwrap().at, kept);
        db.close().await;
    }
}

/// A NULL given to a raw condition fits a column of any type.
#[tokio::test]
async fn a_null_in_a_raw_condition_has_no_type() {
    for db in shops("own_qb_raw_null").await {
        for column in ["id", "name", "rank"] {
            let same = format!("{column} = ? OR rank = ?");
            let found = Shop::filter(raw::condition(&same).bind_null().bind(1_i64));
            assert_eq!(found.all().on(&db).await.unwrap().len(), 1, "{column}");
            let named = format!("COALESCE(:none, {column}) = {column}");
            let found = Shop::filter(raw::condition(&named).bind_named_null("none"));
            assert_eq!(found.all().on(&db).await.unwrap().len(), 2, "{column}");
        }
        db.close().await;
    }
}

/// A polymorphic field answers `is_null` as a column does, optional or not.
#[tokio::test]
async fn a_polymorphic_field_is_null_when_it_refers_to_nothing() {
    #[allow(dead_code)]
    fn sql<M: loco_orm::Model<QueryScope = M>>(cond: Cond<M>) -> String {
        M::filter(cond).to_sql(Dialect::Sqlite).unwrap()
    }
    let none = sql(super::morphs::Loose::subject.is_null());
    assert!(
        none.ends_with(r#"WHERE "loose_notes"."subject_id" IS NULL"#),
        "{none}"
    );
    let some = sql(super::morphs::Loose::subject.is_not_null());
    assert!(some.ends_with(r#""subject_id" IS NOT NULL"#), "{some}");
    let bound = sql(super::morphs::Bound::about.is_null());
    assert!(bound.ends_with(r#""about_id" IS NULL"#), "{bound}");
}
