//! `insert_all_test.rb`: the rows D61 had deferred (unit Q3, D162).
//!
//! `returning: [:id, :name]` is `returning` (whole rows; the names are read from them), and
//! `unique_by: :index` is the index's columns, `on_conflict((author_id, name))`.

use loco_orm_conformance::models::Book;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

#[tokio::test]
async fn insert_all__test_insert_all_returns_nothing_if_returning_is_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let inserted = Book::insert_all([Book::new()
        .set(Book::name, "Rework")
        .set(Book::author_id, 1)])
    .run()
    .on(&tx)
    .await;
    // One row went in and nothing came back: no column is listed.
    let columns = inserted.map(|count| vec![String::from("unexpected"); usize::from(count != 1)]);
    check("L112", &columns);
}

#[tokio::test]
async fn insert_all__test_insert_all_returns_requested_fields() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Value only: loco-orm's `RETURNING` lists every column, Rails' lists `id, name`.
    let rows = Book::insert_all([Book::new()
        .set(Book::name, "Rework")
        .set(Book::author_id, 1)])
    .returning()
    .on(&tx)
    .await;
    check(
        "L126",
        &rows.map(|rows| rows.into_iter().map(|b| b.name).collect::<Vec<_>>()),
    );
}

#[tokio::test]
async fn insert_all__test_insert_all_will_raise_if_duplicates_are_skipped_only_for_a_certain_conflict_target(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `unique_by: :index_books_on_author_id_and_name`: only a clash on that index is skipped;
    // the row's id 1 clashes on the key, which raises.
    let row = Book::new()
        .set(Book::id, Id::new(1))
        .set(Book::name, "Agile Web Development with Rails");
    let inserted = Book::upsert(row)
        .on_conflict((Book::author_id, Book::name))
        .ignore()
        .run()
        .on(&tx)
        .await;
    check_err("L213", &inserted);
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_perform_an_upsert_if_a_partial_index_doesnt_apply() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let date = loco_orm::Date::from_ymd_opt(1938, 4, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    Book::upsert(
        Book::new()
            .set(Book::name, "Out of the Silent Planet")
            .set(Book::author_id, 7)
            .set(Book::isbn, "1974522598")
            .set(Book::published_on, date),
    )
    .on_conflict(Book::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    // `unique_by: :index_books_on_isbn` is the partial index `WHERE published_on IS NOT NULL`:
    // the second row has no `published_on`, so the index does not apply and a row is added.
    Book::upsert(
        Book::new()
            .set(Book::name, "Perelandra")
            .set(Book::author_id, 7)
            .set(Book::isbn, "1974522598"),
    )
    .on_conflict(Book::isbn)
    .target_where(Book::published_on.is_not_null())
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let names = Book::query()
        .filter(Book::isbn.eq("1974522598"))
        .order(Book::name.asc())
        .select(Book::name)
        .all()
        .on(&tx)
        .await;
    check("L549", &names);
}

#[tokio::test]
async fn insert_all__test_upsert_all_works_with_partitioned_indexes() {
    // PostgreSQL only: SQLite has no partitioned tables, and Rails skips the row there.
    if rails_skipped() {
        return;
    }
    use loco_orm_conformance::ar::assoc::q3::Measurement;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let day = |d: u32, m: u32| loco_orm::Date::from_ymd_opt(2026, m, d).unwrap();
    // The recorded days are `1.days.ago`, `2.days.ago`, `3.days.ago` of the recording date.
    let row = |city: &str, logdate, t, s| {
        Measurement::new()
            .set(Measurement::city_id, city)
            .set(Measurement::logdate, logdate)
            .set(Measurement::peaktemp, t)
            .set(Measurement::unitsales, s)
    };
    Measurement::upsert_all([
        row("1", day(1, 12), 1, 1),
        row("2", day(30, 11), 2, 2),
        row("2", day(29, 11), 0, 0),
    ])
    .on_conflict((Measurement::logdate, Measurement::city_id))
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let by_city = |city: &'static str| {
        Measurement::query()
            .filter(Measurement::city_id.eq(city))
            .select((
                Measurement::logdate,
                Measurement::peaktemp,
                Measurement::unitsales,
            ))
            .all()
            .on(&tx)
    };
    check("L775", &by_city("1").await);
    check("L777", &by_city("2").await);
}
