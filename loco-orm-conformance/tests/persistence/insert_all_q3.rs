//! `insert_all_test.rb`: the rows D61 had deferred (unit Q3, D162).
//!
//! `returning: [:id, :name]` is `returning_with((Book::id, Book::name))`, and
//! `unique_by: :index` is the index's columns, `on_conflict((author_id, name))`.

use crate::insert_all::returned_columns;
use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::check_pair_equal;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

#[tokio::test]
async fn insert_all__test_insert_all_returns_nothing_if_returning_is_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `returning: []`: `run` lists no column.
    let (inserted, sql) = capture(
        Book::insert_all([Book::new()
            .set(Book::name, "Rework")
            .set(Book::author_id, 1)])
        .run()
        .on(&tx),
    )
    .await;
    inserted.unwrap();
    check("L112", &returned_columns(&sql));
}

#[tokio::test]
async fn insert_all__test_insert_all_returns_requested_fields() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `returning: [:id, :name]`, then `result.pluck("name")`
    let rows = Book::insert_all([Book::new()
        .set(Book::name, "Rework")
        .set(Book::author_id, 1)])
    .returning_with((Book::id, Book::name))
    .on(&tx)
    .await;
    check(
        "L126",
        &rows.map(|rows| rows.into_iter().map(|(_, name)| name).collect::<Vec<_>>()),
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
    // `1.days.ago`, `2.days.ago`, `3.days.ago`: the recorded days are volatile.
    let today = chrono::Utc::now().date_naive();
    let ago = |days| today - chrono::Duration::days(days);
    let row = |city: &str, logdate, t, s| {
        Measurement::new()
            .set(Measurement::city_id, city)
            .set(Measurement::logdate, logdate)
            .set(Measurement::peaktemp, t)
            .set(Measurement::unitsales, s)
    };
    Measurement::upsert_all([
        row("1", ago(1), 1, 1),
        row("2", ago(2), 2, 2),
        row("2", ago(3), 0, 0),
    ])
    .on_conflict((Measurement::logdate, Measurement::city_id))
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let by_city = async |city: &'static str| {
        Measurement::query()
            .filter(Measurement::city_id.eq(city))
            .select((
                Measurement::logdate,
                Measurement::peaktemp,
                Measurement::unitsales,
            ))
            .all()
            .on(&tx)
            .await
            .unwrap()
    };
    check_pair_equal(
        "L775",
        &vec![(ago(1), Some(1), Some(1))],
        &by_city("1").await,
    );
    check_pair_equal(
        "L777",
        &vec![(ago(2), Some(2), Some(2)), (ago(3), Some(0), Some(0))],
        &by_city("2").await,
    );
}
