//! `insert_all_test.rb`, unit I3 (D186): the rows left after Q3.
//!
//! - `Model.record_timestamps = false` is `#[model(record_timestamps = false)]` and
//!   `record_timestamps: bool` is `.record_timestamps(bool)` on `insert_all` / `upsert`.
//! - `author.books.insert_all!(rows)` is `author.assoc(Author::books).insert_all(rows)`; the
//!   owner's key wins over a key a row names. `Book.create_with(..).insert_all!` is
//!   `Book::query().create_with(..).insert_all(rows)`.
//! - `on_duplicate: Arel.sql("status = MAX(books.status, 1)")` is a typed `.set(Book::status,
//!   greatest(Book::status, 1))`; `unique_by: [:a, :b]` is the column set `(Book::a, Book::b)`.

use chrono::Datelike;
use loco_orm::sql::greatest;
use loco_orm::warnings::{WarningAction, WarningPolicy};
use loco_orm::{AsText, Json};
use loco_orm_conformance::ar::assoc::h1::select_all;
use loco_orm_conformance::ar::assoc::i3::{
    AuthorI3, BookI3, JsonBook, ReadonlyNameBook, ShipOff, StampedDeveloper,
};
use loco_orm_conformance::ar::assoc::p1::StampedShip;
use loco_orm_conformance::models::Book;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["books"];

/// `Book` with `alias_attribute :title, :name` (`book.rb`).
#[model(table_name = "books", alias_attribute(title = "name"))]
pub struct TitledBook {
    pub id: Id<TitledBook>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub isbn: Option<String>,
}

/// `Book.count`.
async fn book_count(tx: &Transaction<'_>) -> Result<i64> {
    Book::query().count().on(tx).await
}

/// The enum name of `status` (`enum :status, [:proposed, :written, :published]`).
const fn status_name(status: Option<i32>) -> Option<&'static str> {
    match status {
        Some(0) => Some("proposed"),
        Some(1) => Some("written"),
        Some(2) => Some("published"),
        _ => None,
    }
}

/// The rows of a bulk write as the oracle's `ActiveRecord::Result`: no column when there is no row.
fn result_of(rows: &[Book]) -> serde_json::Value {
    let columns: Vec<&str> = if rows.is_empty() { vec![] } else { vec!["id"] };
    let cells: Vec<Vec<String>> = rows.iter().map(|b| vec![format!("{:?}", b.id)]).collect();
    select_all(&columns, &cells)
}

/// `Book` whose `name` takes a list, stored as its JSON text.
#[model(table_name = "books")]
struct ListBook {
    id: Id<ListBook, i32>,
    name: Option<AsText<Json<Vec<String>>>>,
}

#[tokio::test]
async fn insert_all__test_insert_with_type_casting_and_serialize_is_consistent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let name = || AsText(Json(vec!["Array".to_owned()]));
    let created = ListBook::new()
        .set(ListBook::name, name())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let inserted = ListBook::insert_all([ListBook::new().set(ListBook::name, name())])
        .returning_keys()
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal created.name, inserted.name`: the text each path stored is the recorded one.
    for id in [created.id, inserted[0]] {
        let stored = JsonBook::find(Id::<JsonBook, i32>::new(id.into_inner()))
            .on(&tx)
            .await;
        check("L58#0", &stored.map(|b| b.name));
    }
}

#[tokio::test]
async fn insert_all__test_insert_all_should_handle_empty_arrays() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let skipped = Book::insert_all(Vec::<Book>::new())
        .on_conflict_ignore()
        .returning()
        .on(&tx)
        .await
        .unwrap();
    check("L81", &result_of(&skipped));
    let strict = Book::insert_all(Vec::<Book>::new())
        .returning()
        .on(&tx)
        .await
        .unwrap();
    check("L82", &result_of(&strict));
    let upserted = Book::upsert_all(Vec::<Book>::new())
        .on_conflict(Book::id)
        .update_all_columns()
        .returning()
        .on(&tx)
        .await
        .unwrap();
    check("L83", &result_of(&upserted));
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_with_index_finding_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `unique_by: :isbn` and `:index_books_on_isbn` are the partial index on `isbn`;
    // `%i(author_id name)` its two columns; `:id` the key.
    let skip_isbn = |name: &str| {
        Book::upsert(Book::new().set(Book::name, name).set(Book::author_id, 1))
            .on_conflict(Book::isbn)
            .target_where(Book::published_on.is_not_null())
            .ignore()
    };
    skip_isbn("Rework").run().on(&tx).await.unwrap();
    Book::upsert(
        Book::new()
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
    )
    .on_conflict((Book::author_id, Book::name))
    .ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    skip_isbn("Renote").run().on(&tx).await.unwrap();
    Book::upsert(
        Book::new()
            .set(Book::name, "Recoat")
            .set(Book::author_id, 1),
    )
    .on_conflict(Book::id)
    .ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L222", &(after - before));
    // The `isbn` index does not apply to this row: the clash on (author_id, name) raises.
    let clash = Book::upsert(
        Book::new()
            .set(Book::name, "Rework")
            .set(Book::author_id, 1),
    )
    .on_conflict(Book::isbn)
    .target_where(Book::published_on.is_not_null())
    .update_all_columns()
    .run()
    .on(&tx)
    .await;
    check_err("L229", &clash);
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_finds_index_with_inverted_unique_by_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let exists = tx
        .schema()
        .index_exists("books", &["author_id", "name"])
        .await;
    check("L268", &exists);
    let before = book_count(&tx).await.unwrap();
    // `unique_by: [:name, :author_id]` (the index's columns reversed): the set has no order.
    Book::upsert(
        Book::new()
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
    )
    .on_conflict((Book::name, Book::author_id))
    .ignore()
    .run()
    .on(&tx)
    .await
    .unwrap();
    Book::upsert(
        Book::new()
            .set(Book::name, "Rework")
            .set(Book::author_id, 1),
    )
    .on_conflict((Book::name, Book::author_id))
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L270", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_with_aliased_attributes() {
    // `result.columns`: the answer is typed by the column asked for and has no names, so its value is
    // looked at.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `returning: :title`: the alias is the value that comes back.
    let returned = TitledBook::insert_all([TitledBook::new()
        .set(TitledBook::title, "Remote")
        .set(TitledBook::author_id, 1)])
    .returning_with(TitledBook::title)
    .on(&tx)
    .await
    .unwrap();
    check_held(
        "L357/0:assert_operator",
        &["assert_operator"],
        returned == [Some("Remote".to_owned())],
    );
    let after = book_count(&tx).await.unwrap();
    check("L357", &(after - before));
    TitledBook::upsert(
        TitledBook::new()
            .set(TitledBook::id, Id::new(101))
            .set(TitledBook::title, "Perelandra")
            .set(TitledBook::author_id, 7)
            .set(TitledBook::isbn, "1974522598"),
    )
    .on_conflict(TitledBook::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    TitledBook::upsert(
        TitledBook::new()
            .set(TitledBook::id, Id::new(101))
            .set(TitledBook::title, "Perelandra 2")
            .set(TitledBook::author_id, 6)
            .set(TitledBook::isbn, "111111"),
    )
    .on_conflict(TitledBook::id)
    .update((TitledBook::title, TitledBook::isbn))
    .run()
    .on(&tx)
    .await
    .unwrap();
    let book = Book::find(Id::new(101)).on(&tx).await.unwrap();
    check("L367", &book.name);
    check("L368", &book.isbn);
    check("L369", &book.author_id);
}

#[tokio::test]
async fn insert_all__test_upsert_and_db_warnings() {
    let cx = Cx::new(FIXTURES).await;
    // `with_db_warnings_action(:raise)`: a warning of the upsert would be its error.
    let db = cx.db();
    let old = db.warnings(WarningPolicy::new(WarningAction::Raise));
    let tx = cx.tx().await;
    let stored = Book::upsert(
        Book::new()
            .set(Book::id, Id::new(1001))
            .set(Book::name, "Remote")
            .set(Book::author_id, 1),
    )
    .on_conflict(Book::id)
    .update_all_columns()
    .returning()
    .on(&tx)
    .await
    .unwrap();
    let rows: Vec<Book> = stored.into_iter().collect();
    check(
        "L407",
        &serde_json::json!({ "__result": { "columns": ["id"], "rows": [rows.iter().map(|b| b.id.ser()).collect::<Vec<_>>()] } }),
    );
    drop(tx);
    db.warnings(old);
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_primary_keys_when_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = book_count(&tx).await.unwrap();
    // `{ id: nil, .. }` rows have no key: the database numbers them.
    Book::upsert_all([
        Book::new()
            .set(Book::id, Id::new(1))
            .set(Book::name, "New edition"),
        Book::new().set(Book::name, "New edition 2"),
        Book::new().set(Book::name, "New edition 3"),
    ])
    .on_conflict(Book::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let after = book_count(&tx).await.unwrap();
    check("L445", &(after - before));
    check(
        "L453",
        &Book::find(Id::new(1)).on(&tx).await.map(|b| b.name),
    );
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_update_readonly_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let new_name = "Agile Web Development with Rails, 4th Edition";
    // `attr_readonly :name`: nothing is left to update, so the conflict does nothing.
    ReadonlyNameBook::upsert(
        ReadonlyNameBook::new()
            .set(ReadonlyNameBook::id, Id::new(1))
            .set(ReadonlyNameBook::name, new_name),
    )
    .on_conflict(ReadonlyNameBook::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L498",
        &Book::find(Id::new(1)).on(&tx).await.map(|b| b.name),
    );
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_using_provided_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `on_duplicate: Arel.sql("status = MAX(books.status, 1)")`.
    Book::upsert_all([
        Book::new().set(Book::id, Id::new(1)).set(Book::status, 1),
        Book::new().set(Book::id, Id::new(2)).set(Book::status, 1),
    ])
    .on_conflict(Book::id)
    .set(Book::status, greatest(Book::status, 1))
    .run()
    .on(&tx)
    .await
    .unwrap();
    let status = |b: Result<Book>| b.map(|b| status_name(b.status));
    check("L878", &status(Book::find(Id::new(1)).on(&tx).await));
    check("L879", &status(Book::find(Id::new(2)).on(&tx).await));
}

#[tokio::test]
async fn insert_all__test_upsert_all_updates_using_provided_sql_and_unique_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = Book::find(Id::new(2)).on(&tx).await.unwrap();
    check("L906", &status_name(book.status));
    // `unique_by: [:name, :author_id], on_duplicate: Arel.sql("status = 2")`.
    Book::upsert(
        Book::new()
            .set(Book::name, book.name.clone().unwrap())
            .set(Book::author_id, book.author_id.unwrap()),
    )
    .on_conflict((Book::name, Book::author_id))
    .set(Book::status, 2)
    .run()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L913",
        &book.reload().on(&tx).await.map(|b| status_name(b.status)),
    );
}

// ---- record_timestamps ------------------------------------------------------------------

/// The instant of the Rails run (2026) and of `travel_to(Date.new(2016, 4, 17))`.
fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_790_000_000, 0).unwrap_or_default()
}

const fn in_2016() -> loco_orm::NaiveDateTime {
    loco_orm::Date::from_ymd_opt(2016, 4, 17)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

/// The year of an instant, `nil` for a missing one.
fn year(at: Option<loco_orm::NaiveDateTime>) -> Option<i32> {
    at.map(|t| t.year())
}

/// The four stamps of a `ships` row as years, in `created_at`, `created_on`, `updated_at`,
/// `updated_on` order.
fn ship_years<S: Stamps>(ship: &S) -> [Option<i32>; 4] {
    ship.stamps().map(year)
}

trait Stamps {
    fn stamps(&self) -> [Option<loco_orm::NaiveDateTime>; 4];
}
impl Stamps for StampedShip {
    fn stamps(&self) -> [Option<loco_orm::NaiveDateTime>; 4] {
        [
            self.created_at,
            self.created_on,
            self.updated_at,
            self.updated_on,
        ]
    }
}
impl Stamps for ShipOff {
    fn stamps(&self) -> [Option<loco_orm::NaiveDateTime>; 4] {
        [
            self.created_at,
            self.created_on,
            self.updated_at,
            self.updated_on,
        ]
    }
}

fn check_years(first_line: u32, years: [Option<i32>; 4]) {
    for (i, y) in years.iter().enumerate() {
        check(&format!("L{}", first_line + u32::try_from(i).unwrap()), y);
    }
}

/// `assert_equal Time.now.utc.year, ship.created_at.year`, which the trace masks; `nil` is compared.
fn check_this_year(first_line: u32, years: [Option<i32>; 4]) {
    for (line, y) in (first_line..).zip(years) {
        let key = format!("L{line}");
        match y {
            Some(y) => check_held(
                &key,
                &["assert_equal"],
                Some(y) == year(Some(now().naive_utc())),
            ),
            None => check(&key, &y),
        }
    }
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_create_when_model_record_timestamps_is_true_but_overridden(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    StampedShip::upsert(
        StampedShip::new()
            .set(StampedShip::id, Id::new(101))
            .set(StampedShip::name, "RSS Boaty McBoatface"),
    )
    .record_timestamps(false)
    .on_conflict(StampedShip::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = StampedShip::find(Id::new(101)).on(&tx).await.unwrap();
    check_years(627, ship_years(&ship));
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_create_when_model_record_timestamps_is_false(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    ShipOff::upsert(
        ShipOff::new()
            .set(ShipOff::id, Id::new(101))
            .set(ShipOff::name, "RSS Boaty McBoatface"),
    )
    .on_conflict(ShipOff::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = ShipOff::find(Id::new(101)).on(&tx).await.unwrap();
    check_years(641, ship_years(&ship));
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_create_when_model_record_timestamps_is_false_but_overridden(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    ShipOff::upsert(
        ShipOff::new()
            .set(ShipOff::id, Id::new(101))
            .set(ShipOff::name, "RSS Boaty McBoatface"),
    )
    .record_timestamps(true)
    .on_conflict(ShipOff::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = ShipOff::find(Id::new(101)).on(&tx).await.unwrap();
    check_this_year(655, ship_years(&ship));
}

/// `travel_to(Date.new(2016, 4, 17)) { Ship.create! id: 101, name: "RSS Boaty McBoatface" }`.
async fn ship_of_2016(tx: &Transaction<'_>) {
    let at = in_2016();
    StampedShip::new()
        .set(StampedShip::id, Id::new(101))
        .set(StampedShip::name, "RSS Boaty McBoatface")
        .set(StampedShip::created_at, at)
        .set(StampedShip::created_on, at)
        .set(StampedShip::updated_at, at)
        .set(StampedShip::updated_on, at)
        .create()
        .on(tx)
        .await
        .unwrap();
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_update_when_model_record_timestamps_is_true_but_overridden(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    ship_of_2016(&tx).await;
    StampedShip::upsert(
        StampedShip::new()
            .set(StampedShip::id, Id::new(101))
            .set(StampedShip::name, "RSS Sir David Attenborough"),
    )
    .record_timestamps(false)
    .on_conflict(StampedShip::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = StampedShip::find(Id::new(101)).on(&tx).await.unwrap();
    check_years(699, ship_years(&ship));
}

#[tokio::test]
async fn insert_all__test_upsert_all_does_not_implicitly_set_timestamps_on_update_when_model_record_timestamps_is_false(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    // `Ship.create!` records no timestamp either.
    ShipOff::new()
        .set(ShipOff::id, Id::new(101))
        .set(ShipOff::name, "RSS Boaty McBoatface")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ShipOff::upsert(
        ShipOff::new()
            .set(ShipOff::id, Id::new(101))
            .set(ShipOff::name, "RSS Sir David Attenborough"),
    )
    .on_conflict(ShipOff::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = ShipOff::find(Id::new(101)).on(&tx).await.unwrap();
    check_years(715, ship_years(&ship));
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_on_update_when_model_record_timestamps_is_false_but_overridden(
) {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    ShipOff::new()
        .set(ShipOff::id, Id::new(101))
        .set(ShipOff::name, "RSS Boaty McBoatface")
        .create()
        .on(&tx)
        .await
        .unwrap();
    ShipOff::upsert(
        ShipOff::new()
            .set(ShipOff::id, Id::new(101))
            .set(ShipOff::name, "RSS Sir David Attenborough"),
    )
    .record_timestamps(true)
    .on_conflict(ShipOff::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let ship = ShipOff::find(Id::new(101)).on(&tx).await.unwrap();
    check_this_year(731, ship_years(&ship));
}

/// `alice.created_at`, by the alias.
fn stamp(developer: &StampedDeveloper, alias: &str) -> Option<NaiveDateTime> {
    let value = loco_orm::write::tracked::read_attribute(developer, alias).unwrap();
    loco_orm::__private::SqlType::from_bind(&value)
}

#[tokio::test]
async fn insert_all__test_upsert_all_implicitly_sets_timestamps_even_when_columns_are_aliased() {
    let cx = Cx::at(&[], now()).await;
    let tx = cx.tx().await;
    StampedDeveloper::upsert(
        StampedDeveloper::new()
            .set(StampedDeveloper::id, Id::new(101))
            .set(StampedDeveloper::name, "Alice"),
    )
    .on_conflict(StampedDeveloper::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let alice = StampedDeveloper::find(Id::new(101)).on(&tx).await.unwrap();
    check_held(
        "L744",
        &["refute_nil"],
        stamp(&alice, "created_at").is_some(),
    );
    check_held(
        "L745",
        &["refute_nil"],
        stamp(&alice, "created_on").is_some(),
    );
    check_held(
        "L746",
        &["refute_nil"],
        stamp(&alice, "updated_at").is_some(),
    );
    check_held(
        "L747",
        &["refute_nil"],
        stamp(&alice, "updated_on").is_some(),
    );
    // `alice.update!(created_at: nil, created_on: nil, updated_at: nil, updated_on: nil)`
    let none = None::<loco_orm::NaiveDateTime>;
    alice
        .clone()
        .change()
        .set(StampedDeveloper::created_at, none)
        .set(StampedDeveloper::created_on, none)
        .set(StampedDeveloper::updated_at, none)
        .set(StampedDeveloper::updated_on, none)
        .update()
        .on(&tx)
        .await
        .unwrap();
    StampedDeveloper::upsert(
        StampedDeveloper::new()
            .set(StampedDeveloper::id, alice.id)
            .set(StampedDeveloper::name, alice.name.clone().unwrap())
            .set(StampedDeveloper::salary, alice.salary.unwrap() * 2),
    )
    .on_conflict(StampedDeveloper::id)
    .update_all_columns()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let alice = StampedDeveloper::find(alice.id).on(&tx).await.unwrap();
    check("L754", &stamp(&alice, "created_at"));
    check("L755", &stamp(&alice, "created_on"));
    check_held(
        "L756",
        &["refute_nil"],
        stamp(&alice, "updated_at").is_some(),
    );
    check_held(
        "L757",
        &["refute_nil"],
        stamp(&alice, "updated_on").is_some(),
    );
}

// ---- bulk writes on a relation ----------------------------------------------------------

async fn jimmy(tx: &Transaction<'_>) -> AuthorI3 {
    AuthorI3::new()
        .set(AuthorI3::name, "Jimmy")
        .create()
        .on(tx)
        .await
        .unwrap()
}

async fn books_of(author: &AuthorI3, tx: &Transaction<'_>) -> i64 {
    author
        .related(AuthorI3::books)
        .count()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn insert_all__test_insert_all_on_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = jimmy(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .insert_all([BookI3::new()
            .set(BookI3::name, "My little book")
            .set(BookI3::isbn, "1974522598")])
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L790", &(books_of(&author, &tx).await - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_on_relation_precedence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = jimmy(&tx).await;
    let second = AuthorI3::new()
        .set(AuthorI3::name, "Bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .insert_all([BookI3::new()
            .set(BookI3::name, "My little book")
            .set(BookI3::isbn, "1974522598")
            .set(BookI3::author_id, second.id)])
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L799", &(books_of(&author, &tx).await - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_create_with() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let with_format = || Book::query().filter(Book::format.eq("X"));
    let before = with_format().count().on(&tx).await.unwrap();
    Book::query()
        .create_with(Book::new().set(Book::format, "X"))
        .insert_all([
            Book::new().set(Book::name, "A"),
            Book::new().set(Book::name, "B"),
        ])
        .run()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L813",
        &(with_format().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn insert_all__test_upsert_all_on_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = jimmy(&tx).await;
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .upsert_all([BookI3::new()
            .set(BookI3::name, "My little book")
            .set(BookI3::isbn, "1974522598")])
        .on_conflict(BookI3::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L828", &(books_of(&author, &tx).await - before));
}

#[tokio::test]
async fn insert_all__test_upsert_all_on_relation_precedence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = jimmy(&tx).await;
    let second = AuthorI3::new()
        .set(AuthorI3::name, "Bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = books_of(&author, &tx).await;
    author
        .assoc(AuthorI3::books)
        .upsert_all([BookI3::new()
            .set(BookI3::name, "My little book")
            .set(BookI3::isbn, "1974522598")
            .set(BookI3::author_id, second.id)])
        .on_conflict(BookI3::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check("L839", &(books_of(&author, &tx).await - before));
}

#[tokio::test]
async fn insert_all__test_upsert_all_create_with() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let with_format = || Book::query().filter(Book::format.eq("X"));
    let before = with_format().count().on(&tx).await.unwrap();
    Book::query()
        .create_with(Book::new().set(Book::format, "X"))
        .upsert_all([
            Book::new().set(Book::name, "A"),
            Book::new().set(Book::name, "B"),
        ])
        .on_conflict(Book::id)
        .update_all_columns()
        .run()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L857",
        &(with_format().count().on(&tx).await.unwrap() - before),
    );
}
