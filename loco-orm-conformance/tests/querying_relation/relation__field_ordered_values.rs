//! `relation/field_ordered_values_test.rb` (unit RQ, D196): `Query::in_order_of(column, values)`
//! (`WHERE column IN (..) ORDER BY CASE WHEN column = v THEN 1 .. END`) and
//! `in_order_of_unfiltered` (`filter: false`).

use loco_orm::__private::{arithmetic, Arith};
use loco_orm_conformance::ar::rq::*;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts"];

fn ids(posts: &[RqPost]) -> Vec<i64> {
    posts.iter().map(|p| *p.id.get()).collect()
}

/// `Book.destroy_all`, then one book per `format` (`Book.create!(format: ..)`), in this order.
async fn books_with_format(formats: &[Option<&str>], tx: &Transaction<'_>) {
    RqBook::query()
        .all_rows()
        .delete_all()
        .on(tx)
        .await
        .unwrap();
    for format in formats {
        RqBook::new()
            .set(RqBook::format, format.map(str::to_owned))
            .create()
            .on(tx)
            .await
            .unwrap();
    }
}

/// `Book.destroy_all`, then one book per `status`.
async fn books_with_status(tx: &Transaction<'_>) {
    RqBook::query()
        .all_rows()
        .delete_all()
        .on(tx)
        .await
        .unwrap();
    for status in [RqStatus::Proposed, RqStatus::Written, RqStatus::Published] {
        RqBook::new()
            .set(RqBook::status, status)
            .create()
            .on(tx)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (posts, sql) = capture(
        RqPost::query()
            .in_order_of(RqPost::id, [Id::new(3), Id::new(4), Id::new(1)])
            .all()
            .on(&tx),
    )
    .await;
    check("L15", &ids(&posts.unwrap()));
    check_sql("L15", &sql);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || RqPost::query().in_order_of(RqPost::id, Vec::<Id<RqPost>>::new());
    // Rails prints the empty list as `WHERE (1=0)`; loco-orm as `WHERE FALSE`: no SQL check.
    check(
        "L21/1:assert",
        &none().all().on(&tx).await.unwrap().is_empty(),
    );
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_enums_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_status(&tx).await;
    let order = [RqStatus::Written, RqStatus::Published, RqStatus::Proposed];
    // `in_order_of(:status, order)` and `in_order_of("status", order)` are one call here: a column
    // is a typed value, never a name.
    let books = RqBook::query()
        .in_order_of(RqBook::status, order)
        .all()
        .on(&tx)
        .await;
    let statuses: Vec<RqStatus> = books.unwrap().iter().filter_map(|b| b.status).collect();
    check("L32", &statuses);
    let (books, sql) = capture(
        RqBook::query()
            .in_order_of(RqBook::status, order)
            .all()
            .on(&tx),
    )
    .await;
    let statuses: Vec<RqStatus> = books.unwrap().iter().filter_map(|b| b.status).collect();
    check("L35", &statuses);
    check_sql("L35", &sql);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_enums_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_status(&tx).await;
    // `Book.statuses[:written]`, ..: the stored integers.
    let order = [RqStatus::Written, RqStatus::Published, RqStatus::Proposed];
    let books = RqBook::query()
        .in_order_of(RqBook::status, order)
        .all()
        .on(&tx)
        .await;
    let keys: Vec<i32> = books
        .unwrap()
        .iter()
        .filter_map(|b| b.status.map(RqStatus::value))
        .collect();
    check("L47", &keys);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.in_order_of(Arel.sql("id * 2"), [6, 8, 2])`: the expression is typed, `id * 2`.
    let doubled = || arithmetic(RqPost::id, Arith::Mul, Id::<RqPost>::new(2));
    let posts = RqPost::query()
        .in_order_of(doubled(), [Id::new(6), Id::new(8), Id::new(2)])
        .all()
        .on(&tx)
        .await;
    check("L54", &ids(&posts.unwrap()));
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_string_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_format(&[Some("paperback"), Some("ebook"), Some("hardcover")], &tx).await;
    let order = ["hardcover", "paperback", "ebook"];
    let books = RqBook::query()
        .in_order_of(RqBook::format, order)
        .all()
        .on(&tx)
        .await;
    let formats: Vec<Option<String>> = books.unwrap().into_iter().map(|b| b.format).collect();
    check("L65", &formats);
    let (books, sql) = capture(
        RqBook::query()
            .in_order_of(RqBook::format, order)
            .all()
            .on(&tx),
    )
    .await;
    let formats: Vec<Option<String>> = books.unwrap().into_iter().map(|b| b.format).collect();
    check("L68", &formats);
    check_sql("L68", &sql);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_after_regular_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = [Id::new(3), Id::new(4), Id::new(1)];
    let relation = || {
        RqPost::filter(RqPost::type_.eq("Post"))
            .order(RqPost::type_)
            .in_order_of(RqPost::id, order)
    };
    let (posts, sql) = capture(relation().all().on(&tx)).await;
    check("L74", &ids(&posts.unwrap()));
    check_sql("L74", &sql);
    let (posts, sql) = capture(relation().all().on(&tx)).await;
    check("L77", &ids(&posts.unwrap()));
    check_sql("L77", &sql);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_format(&[Some("paperback"), Some("ebook"), None], &tx).await;
    let order = [Some("ebook"), None, Some("paperback")];
    let books = RqBook::query()
        .in_order_of(RqBook::format, order)
        .all()
        .on(&tx)
        .await;
    let formats: Vec<Option<String>> = books.unwrap().into_iter().map(|b| b.format).collect();
    check("L88", &formats);
    let (books, sql) = capture(
        RqBook::query()
            .in_order_of(RqBook::format, order)
            .all()
            .on(&tx),
    )
    .await;
    let formats: Vec<Option<String>> = books.unwrap().into_iter().map(|b| b.format).collect();
    check("L91", &formats);
    check_sql("L91", &sql);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_filter_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let relation =
        || RqPost::query().in_order_of_unfiltered(RqPost::id, [Id::new(3), Id::new(4), Id::new(1)]);
    let (first, sql) = capture(relation().limit(3).all().on(&tx)).await;
    check("L117", &ids(&first.unwrap()));
    check_sql("L117", &sql);
    check("L118", &relation().count().on(&tx).await);
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_column_from_cte() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_format(&[Some("paperback"), Some("ebook"), Some("hardcover")], &tx).await;
    // `Book.select(:id, format: :book_format)` as the common table `cte_books`; the rows are read
    // from it (`from("cte_books")`) and ordered by its column.
    let cte = Query::<RqCteBook>::cte(RqBook::query().select((RqBook::id, RqBook::format)));
    let order = ["hardcover", "paperback", "ebook"];
    let books = cte
        .in_order_of(RqCteBook::book_format, order)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let formats: Vec<Option<String>> = books.into_iter().map(|b| b.book_format).collect();
    check("L180", &formats);
}

/// `Book.nullable_status` (`enum :nullable_status, [:single, :married]`).
#[db_enum(int)]
pub enum MaritalStatus {
    Single = 0,
    Married = 1,
}

#[model(table_name = "books")]
pub struct MaritalBook {
    pub id: Id<MaritalBook, i32>,
    pub nullable_status: Option<MaritalStatus>,
}

/// The statuses of a list of keys given as texts: a key that names none is left out. (`from_label` gives `None`
/// for it, and `None` in the list of `in_order_of` would ask for the NULL rows.)
fn statuses(keys: &[&str]) -> Vec<MaritalStatus> {
    keys.iter()
        .filter_map(|key| MaritalStatus::from_label(key))
        .collect()
}

/// `Book.destroy_all`, then one book per `nullable_status`; their ids, in this order.
async fn books_with_nullable_status(
    given: &[Option<MaritalStatus>],
    tx: &Transaction<'_>,
) -> Vec<Id<MaritalBook, i32>> {
    MaritalBook::query()
        .all_rows()
        .delete_all()
        .on(tx)
        .await
        .unwrap();
    let mut ids = Vec::new();
    for status in given {
        let book = MaritalBook::new()
            .set(MaritalBook::nullable_status, *status)
            .create()
            .on(tx)
            .await
            .unwrap();
        ids.push(book.id);
    }
    ids
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_unknown_enum_key_does_not_match_nulls(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = [
        Some(MaritalStatus::Single),
        Some(MaritalStatus::Married),
        None,
    ];
    let created = books_with_nullable_status(&created, &tx).await;
    let found = MaritalBook::query()
        .in_order_of(
            MaritalBook::nullable_status,
            statuses(&["married", "bogus", "single"]),
        )
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L152",
        &["assert_equal"],
        found == [created[1], created[0]],
    );
}

#[tokio::test]
async fn relation__field_ordered_values__test_in_order_of_with_only_unrepresentable_values_does_not_build_empty_case(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    books_with_nullable_status(&[Some(MaritalStatus::Single), None], &tx).await;
    // `filter: false` too gives no row for a list with nothing in it.
    let unfiltered = MaritalBook::query()
        .in_order_of_unfiltered(MaritalBook::nullable_status, statuses(&["bogus"]))
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check_held("L160", &["assert_empty"], unfiltered.is_empty());
    let filtered = MaritalBook::query()
        .in_order_of(MaritalBook::nullable_status, statuses(&["bogus"]))
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check_held("L161", &["assert_empty"], filtered.is_empty());
}
