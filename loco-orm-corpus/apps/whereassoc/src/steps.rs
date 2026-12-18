//! Whereassoc steps WA01..WA16 (D1891): where.associated / where.missing and conditions on associations.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book, Comment, Profile, Publisher, Review};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("WA01", |db| Box::pin(w01(db))),
    ("WA02", |db| Box::pin(w02(db))),
    ("WA03", |db| Box::pin(w03(db))),
    ("WA04", |db| Box::pin(w04(db))),
    ("WA05", |db| Box::pin(w05(db))),
    ("WA06", |db| Box::pin(w06(db))),
    ("WA07", |db| Box::pin(w07(db))),
    ("WA08", |db| Box::pin(w08(db))),
    ("WA09", |db| Box::pin(w09(db))),
    ("WA10", |db| Box::pin(w10(db))),
    ("WA11", |db| Box::pin(w11(db))),
    ("WA12", |db| Box::pin(w12(db))),
    ("WA13", |db| Box::pin(w13(db))),
    ("WA14", |db| Box::pin(w14(db))),
    ("WA15", |db| Box::pin(w15(db))),
    ("WA16", |db| Box::pin(w16(db))),
];

macro_rules! titles {
    ($q:expr, $db:expr $(,)?) => {
        // Rails plucks `(:id, :title)`: the ordering column is selected too (a `distinct` query needs it on PostgreSQL).
        $q.order(Book::id)
            .select((Book::id, Book::title))
            .all($db)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, title)| title)
            .collect::<Vec<String>>()
    };
}

macro_rules! names {
    ($q:expr, $db:expr $(,)?) => {
        $q.order(Author::id)
            .select((Author::id, Author::name))
            .all($db)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<String>>()
    };
}

fn a(id: i64) -> Id<Author> {
    Id::new(id)
}

/// whereassoc.01 associated / missing over belongs_to and has_many.
async fn w01(db: &Db) -> Value {
    let associated = titles!(Book::filter(Book::author.exists()), db);
    let missing_publisher = titles!(Book::filter(Book::publisher.missing()), db);
    let associated_publisher = titles!(Book::filter(Book::publisher.exists()), db);
    let count = json!([
        Book::filter(Book::publisher.exists())
            .count(db)
            .await
            .unwrap(),
        Book::filter(Book::publisher.missing())
            .count(db)
            .await
            .unwrap()
    ]);
    let reviewed = titles!(Book::filter(Book::reviews.exists()).distinct(), db);
    let unreviewed = titles!(Book::filter(Book::reviews.missing()), db);
    json!({"associated": associated, "missing_publisher": missing_publisher, "associated_publisher": associated_publisher,
           "count": count, "reviewed": reviewed, "unreviewed": unreviewed})
}

/// whereassoc.02 several associations at once, chained, with other conditions.
async fn w02(db: &Db) -> Value {
    let both = titles!(
        Book::filter(Book::publisher.exists() & Book::reviews.exists()).distinct(),
        db
    );
    let neither = titles!(
        Book::filter(Book::publisher.missing() & Book::reviews.missing()),
        db
    );
    let chained = titles!(
        Book::filter(Book::publisher.exists()).filter(Book::reviews.missing()),
        db
    );
    let with_cond = titles!(
        Book::filter(Book::publisher.exists()).filter(Book::year.ge(1990)),
        db
    );
    let ordered: Vec<i32> = Book::filter(Book::publisher.missing())
        .order(Book::year.desc())
        .select(Book::year)
        .all(db)
        .await
        .unwrap();
    json!({"both": both, "neither": neither, "chained": chained, "with_cond": with_cond, "ordered": ordered})
}

/// whereassoc.03 has_many, has_many through, has_one.
async fn w03(db: &Db) -> Value {
    let authors_with_books = names!(Author::filter(Author::books.exists()).distinct(), db);
    let authors_without = names!(Author::filter(Author::books.missing()), db);
    let through_associated = names!(Author::filter(Author::reviews.exists()).distinct(), db);
    let through_missing = names!(Author::filter(Author::reviews.missing()), db);
    let profile_associated = names!(Author::filter(Author::profile.exists()), db);
    let profile_missing = names!(Author::filter(Author::profile.missing()), db);
    let publishers_without: Vec<String> = Publisher::filter(Publisher::books.missing())
        .order(Publisher::id)
        .select(Publisher::name)
        .all(db)
        .await
        .unwrap();
    let reviews_all = Review::filter(Review::book.exists())
        .count(db)
        .await
        .unwrap();
    json!({"authors_with_books": authors_with_books, "authors_without": authors_without,
           "through_associated": through_associated, "through_missing": through_missing,
           "profile_associated": profile_associated, "profile_missing": profile_missing,
           "publishers_without": publishers_without, "reviews_all": reviews_all})
}

/// whereassoc.04 nested joins: missing and present at the second level.
async fn w04(db: &Db) -> Value {
    let nested_missing = names!(
        Author::query()
            .distinct()
            .left_joins(Author::books)
            .left_joins(Book::reviews)
            .filter(Review::id.is_null()),
        db,
    );
    let nested_present = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .joins(Book::reviews),
        db
    );
    let nested_cond = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .joins(Book::reviews)
            .filter(Review::stars.eq(5)),
        db,
    );
    let three = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .joins(Book::reviews)
            .joins(Book::publisher)
            .filter(Publisher::name.eq("North") & Review::stars.between(4, 5)),
        db,
    );
    let left_counts: Vec<Value> = Author::query()
        .left_joins(Author::books)
        .order(Author::name)
        .group(Author::name)
        .select((Author::name, count_of(Book::id)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, c): (String, i64)| json!([n, c]))
        .collect();
    json!({"nested_missing": nested_missing, "nested_present": nested_present, "nested_cond": nested_cond,
           "three": three, "left_counts": left_counts})
}

/// whereassoc.05 joins with conditions on the associated tables.
async fn w05(db: &Db) -> Value {
    let us = titles!(
        Book::query()
            .joins(Book::author)
            .filter(Author::country.eq("US")),
        db
    );
    let north = titles!(
        Book::query()
            .joins(Book::publisher)
            .filter(Publisher::name.eq("North")),
        db
    );
    let both = titles!(
        Book::query()
            .joins(Book::author)
            .joins(Book::publisher)
            .filter(Author::country.eq("SE") & Publisher::name.in_list(["North", "East"])),
        db,
    );
    let years = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .filter(Book::year.ge(2000)),
        db
    );
    let not_us = titles!(
        Book::query()
            .joins(Book::author)
            .filter(!Author::country.eq("US")),
        db
    );
    let status = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .filter(Book::status.in_list(["draft", "out_of_print"])),
        db,
    );
    let sum = Author::query()
        .joins(Author::books)
        .filter(Author::country.eq("US"))
        .sum(Book::year, db)
        .await
        .unwrap();
    json!({"us": us, "north": north, "both": both, "years": years, "not_us": not_us, "status": status, "sum": sum})
}

/// whereassoc.06 merge of an association's scope.
async fn w06(db: &Db) -> Value {
    let author = titles!(
        Book::query()
            .joins(Book::author)
            .merge_joined(Author::filter(Author::country.eq("US"))),
        db
    );
    let books = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .merge_joined(Book::filter(Book::year.lt(1991))),
        db,
    );
    let ordered: Vec<String> = titles!(
        Book::query()
            .joins(Book::author)
            .merge_joined(Author::query().order(Author::name)),
        db,
    )
    .into_iter()
    .take(4)
    .collect();
    let chained = titles!(
        Book::query()
            .joins(Book::publisher)
            .merge_joined(Publisher::filter(
                Publisher::name.in_list(["North", "South"])
            ))
            .merge(Book::filter(Book::status.eq("in_print"))),
        db,
    );
    let reviews = titles!(
        Book::query()
            .distinct()
            .joins(Book::reviews)
            .merge_joined(Review::filter(Review::stars.eq(5))),
        db,
    );
    let two = names!(
        Author::query()
            .distinct()
            .joins(Author::books)
            .merge_joined(Book::filter(Book::status.eq("in_print")))
            .merge_joined(Book::filter(Book::year.ge(1990))),
        db,
    );
    json!({"author": author, "books": books, "ordered": ordered, "chained": chained, "reviews": reviews, "two": two})
}

/// whereassoc.07 `where(author: record)` and the forms around it on a belongs_to.
async fn w07(db: &Db) -> Value {
    let record = titles!(Book::filter(Book::author_id.eq(a(1))), db);
    let records = titles!(Book::filter(Book::author_id.in_list([a(1), a(2)])), db);
    let ids = titles!(Book::filter(Book::author_id.in_list([a(1), a(3)])), db);
    let not = titles!(Book::filter(Book::author_id.ne(a(1))), db);
    let us = Author::filter(Author::country.eq("US")).select(Author::id);
    let relation = titles!(Book::filter(Book::author_id.in_query(us.clone())), db);
    let not_relation = titles!(Book::filter(Book::author_id.not_in_query(us)), db);
    let nil = titles!(Book::filter(Book::publisher_id.is_null()), db);
    let publisher = titles!(
        Book::filter(Book::publisher_id.eq(Id::<Publisher>::new(2))),
        db
    );
    let publishers = titles!(
        Book::filter(Book::publisher_id.in_query(
            Publisher::filter(Publisher::name.in_list(["North", "East"])).select(Publisher::id),
        )),
        db,
    );
    let empty = Book::filter(Cond::any_of(Vec::<Cond<Book>>::new()))
        .count(db)
        .await
        .unwrap();
    let mixed_nil = titles!(
        Book::filter(Book::publisher_id.eq(Id::<Publisher>::new(1)) | Book::publisher_id.is_null()),
        db,
    );
    json!({"record": record, "records": records, "ids": ids, "not": not, "relation": relation, "not_relation": not_relation,
           "nil": nil, "publisher": publisher, "publishers": publishers, "empty": empty, "mixed_nil": mixed_nil})
}

async fn bodies(cond: Cond<Comment>, db: &Db) -> Vec<String> {
    Comment::filter(cond)
        .order(Comment::id)
        .select(Comment::body)
        .all(db)
        .await
        .unwrap()
}

/// whereassoc.08 `where(commentable: ..)` on a polymorphic belongs_to.
async fn w08(db: &Db) -> Value {
    let book = Id::<Book>::new(1);
    let ada = a(1);
    let one = bodies(Comment::commentable.eq(book), db).await;
    let author = bodies(Comment::commentable.eq(ada), db).await;
    let mixed = bodies(
        Comment::commentable.eq(book) | Comment::commentable.eq(ada),
        db,
    )
    .await;
    let mixed3 = bodies(
        Comment::commentable.eq(book)
            | Comment::commentable.eq(a(3))
            | Comment::commentable.eq(Id::<Book>::new(10)),
        db,
    )
    .await;
    let not = bodies(!Comment::commentable.eq(ada), db).await;
    let type_id = bodies(
        Comment::commentable.is_a::<Book>()
            & Cond::any_of([
                Comment::commentable.eq(book),
                Comment::commentable.eq(Id::<Book>::new(4)),
            ]),
        db,
    )
    .await;
    let relation = bodies(
        Comment::commentable
            .in_query::<Book, _, _>(Book::filter(Book::year.lt(1991)).select(Book::id)),
        db,
    )
    .await;
    let author_relation = bodies(
        Comment::commentable
            .in_query::<Author, _, _>(Author::filter(Author::country.eq("US")).select(Author::id)),
        db,
    )
    .await;
    let types = json!([
        [
            "Author",
            Comment::filter(Comment::commentable.is_a::<Author>())
                .count(db)
                .await
                .unwrap()
        ],
        [
            "Book",
            Comment::filter(Comment::commentable.is_a::<Book>())
                .count(db)
                .await
                .unwrap()
        ]
    ]);
    json!({"book": one, "author": author, "mixed": mixed, "mixed3": mixed3, "not": not, "type_id": type_id,
           "relation": relation, "author_relation": author_relation, "types": types})
}

/// whereassoc.09 `exists?` through associations.
async fn w09(db: &Db) -> Value {
    let ada = Author::find(1, db).await.unwrap();
    let author_books = ada
        .related(Author::books)
        .filter(Book::title.eq("Beta"))
        .exists(db)
        .await
        .unwrap();
    let none = ada
        .related(Author::books)
        .filter(Book::title.eq("Nope"))
        .exists(db)
        .await
        .unwrap();
    let through = ada.related(Author::reviews).exists(db).await.unwrap();
    let through_cond = json!([
        ada.related(Author::reviews)
            .filter(Review::stars.eq(5))
            .exists(db)
            .await
            .unwrap(),
        ada.related(Author::reviews)
            .filter(Review::stars.eq(1))
            .exists(db)
            .await
            .unwrap()
    ]);
    let bo = Author::find(2, db).await.unwrap();
    let bo_through = bo
        .related(Author::reviews)
        .filter(Review::stars.eq(2))
        .exists(db)
        .await
        .unwrap();
    let ed = Author::find(5, db).await.unwrap();
    let ed_json = json!([
        ed.related(Author::books).exists(db).await.unwrap(),
        ed.related(Author::reviews).exists(db).await.unwrap()
    ]);
    let book1 = Book::find(1, db).await.unwrap();
    let polymorphic = json!([
        ada.related(Author::comments).exists(db).await.unwrap(),
        bo.related(Author::comments).exists(db).await.unwrap(),
        book1
            .related(Book::comments)
            .filter(Comment::body.eq("second"))
            .exists(db)
            .await
            .unwrap()
    ]);
    let joined = Author::query()
        .joins(Author::books)
        .filter(Book::year.eq(1999))
        .exists(db)
        .await
        .unwrap();
    let joined_no = Author::query()
        .joins(Author::books)
        .filter(Book::year.eq(1900))
        .exists(db)
        .await
        .unwrap();
    let belongs = Book::filter(Book::author_id.eq(ada.id))
        .exists(db)
        .await
        .unwrap();
    let belongs_id = Book::filter(Book::author_id.eq(a(99)))
        .exists(db)
        .await
        .unwrap();
    let none_id = Book::filter(Book::id.eq(Id::<Book>::new(0)))
        .exists(db)
        .await
        .unwrap();
    let assoc = Book::filter(Book::publisher.exists())
        .filter(Book::year.eq(2015))
        .exists(db)
        .await
        .unwrap();
    let missing = Book::filter(Book::publisher.missing())
        .filter(Book::title.eq("Zeta"))
        .exists(db)
        .await
        .unwrap();
    json!({"author_books": author_books, "none": none, "through": through, "through_cond": through_cond,
           "bo_through": bo_through, "ed": ed_json, "polymorphic": polymorphic, "joined": joined, "joined_no": joined_no,
           "belongs": belongs, "belongs_id": belongs_id, "none_id": none_id, "assoc": assoc, "missing": missing})
}

/// whereassoc.10 has_one.
async fn w10(db: &Db) -> Value {
    let with_profile = names!(
        Author::query()
            .joins(Author::profile)
            .filter(Profile::bio.in_list(["writes", "edits"])),
        db,
    );
    let left = names!(
        Author::query()
            .left_joins(Author::profile)
            .filter(Profile::id.is_null()),
        db
    );
    let profile_for: Vec<String> = Profile::filter(
        Profile::author_id.in_query(Author::filter(Author::country.eq("US")).select(Author::id)),
    )
    .order(Profile::id)
    .select(Profile::bio)
    .all(db)
    .await
    .unwrap();
    let profile_author: Vec<String> = Profile::query()
        .joins(Profile::author)
        .filter(Author::country.eq("DE"))
        .select(Profile::bio)
        .all(db)
        .await
        .unwrap();
    let ada_profile = Author::find(1, db)
        .await
        .unwrap()
        .related(Author::profile)
        .first(db)
        .await
        .unwrap()
        .map(|p| p.bio);
    let ed_profile = Author::find(5, db)
        .await
        .unwrap()
        .related(Author::profile)
        .first(db)
        .await
        .unwrap()
        .map(|p| p.bio);
    json!({"with_profile": with_profile, "left": left, "profile_for": profile_for, "profile_author": profile_author,
           "ada_profile": ada_profile, "ed_profile": ed_profile})
}

/// whereassoc.11 grouping over associated tables.
async fn w11(db: &Db) -> Value {
    let grouped: Vec<Value> = Book::filter(Book::reviews.exists())
        .order(Book::status)
        .group(Book::status)
        .select((Book::status, count_distinct(Book::id)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(s, n): (String, i64)| json!([s, n]))
        .collect();
    let avg: Vec<Value> = Book::query()
        .joins(Book::reviews)
        .order(Book::title)
        .group(Book::title)
        .select((Book::title, avg(Review::stars)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(t, v): (String, Option<f64>)| json!([t, (v.unwrap_or(0.0) * 100.0).round() / 100.0]))
        .collect();
    let top: Vec<Value> = Author::query()
        .joins(Author::books)
        .joins(Book::reviews)
        .order(Author::name)
        .group(Author::name)
        .having(count_of(Review::id).gt(2))
        .select((Author::name, count_of(Review::id)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, c): (String, i64)| json!([n, c]))
        .collect();
    let missing_by_country: Vec<Value> = Author::filter(Author::books.missing())
        .order(Author::country)
        .group(Author::country)
        .select((Author::country, count()))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(c, n): (String, i64)| json!([c, n]))
        .collect();
    let pluck_assoc: Vec<Value> = Book::query()
        .joins(Book::author)
        .joins(Book::publisher)
        .order(Book::id)
        .select((Author::name, Publisher::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .take(5)
        .map(|(x, y): (String, String)| json!([x, y]))
        .collect();
    json!({"grouped": grouped, "avg": avg, "top": top, "missing_by_country": missing_by_country, "pluck_assoc": pluck_assoc})
}

/// whereassoc.12 combinations and subqueries.
async fn w12(db: &Db) -> Value {
    let or_missing = titles!(
        Book::filter(Book::publisher.missing() | Book::status.eq("draft")),
        db
    );
    let not_missing = titles!(
        Book::filter(Book::publisher.missing()).filter(Book::status.ne("draft")),
        db
    );
    let both_ways = titles!(
        Book::filter(Book::publisher.exists()).filter(Book::author_id.ne(a(1))),
        db
    );
    let nested_where = titles!(
        Book::filter(
            Book::author_id.in_query(Author::filter(Author::profile.exists()).select(Author::id))
        ),
        db,
    );
    let in_subquery = titles!(
        Book::filter(
            Book::id.in_query(Review::filter(Review::stars.eq(5)).select(Review::book_id))
        ),
        db,
    );
    let not_in_subquery = titles!(
        Book::filter(Book::id.not_in_query(Review::query().select(Review::book_id))),
        db
    );
    json!({"or_missing": or_missing, "not_missing": not_missing, "both_ways": both_ways, "nested_where": nested_where,
           "in_subquery": in_subquery, "not_in_subquery": not_in_subquery})
}

/// whereassoc.13 new rows show up in the same conditions.
async fn w13(db: &Db) -> Value {
    let bo = Author::find(2, db).await.unwrap();
    let new_book = Book::new()
        .set(Book::author_id, bo.id)
        .set(Book::title, "Lambda")
        .set(Book::year, 2020)
        .set(Book::status, "draft")
        .create(db)
        .await
        .unwrap();
    let extra = Book::new()
        .set(Book::author_id, a(5))
        .set(Book::publisher_id, Some(Id::<Publisher>::new(3)))
        .set(Book::title, "Mu")
        .set(Book::year, 2021)
        .set(Book::status, "in_print")
        .create(db)
        .await
        .unwrap();
    Comment::new()
        .set_morph(Comment::commentable, new_book.id)
        .set(Comment::body, "new")
        .create(db)
        .await
        .unwrap();
    let bo_titles = titles!(Book::filter(Book::author_id.eq(bo.id)), db);
    let ed = titles!(Book::filter(Book::author_id.eq(a(5))), db);
    let pub3 = titles!(
        Book::filter(Book::publisher_id.eq(Id::<Publisher>::new(3))),
        db
    );
    let missing = titles!(
        Book::filter(Book::reviews.missing()).filter(Book::year.ge(2020)),
        db
    );
    let authors = names!(Author::filter(Author::books.exists()).distinct(), db);
    let ed_missing = names!(Author::filter(Author::books.missing()), db);
    let new_comment = bodies(Comment::commentable.eq(new_book.id), db).await;
    json!({"bo": bo_titles, "ed": ed, "pub3": pub3, "missing": missing, "authors": authors, "ed_missing": ed_missing,
           "new_comment": new_comment, "ids": [new_book.id.into_inner(), extra.id.into_inner()]})
}

/// whereassoc.14 after deletes and updates.
async fn w14(db: &Db) -> Value {
    Review::filter(Review::book_id.eq(Id::<Book>::new(4)))
        .delete_all(db)
        .await
        .unwrap();
    Book::filter(Book::id.eq(Id::<Book>::new(3)))
        .change()
        .set(Book::publisher_id, Some(Id::<Publisher>::new(1)))
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let reviewed = titles!(Book::filter(Book::reviews.exists()).distinct(), db);
    let unreviewed = titles!(Book::filter(Book::reviews.missing()), db);
    let no_publisher = titles!(Book::filter(Book::publisher.missing()), db);
    let authors_missing_reviews = names!(Author::filter(Author::reviews.missing()), db);
    let delta = Book::find(4, db)
        .await
        .unwrap()
        .related(Book::reviews)
        .exists(db)
        .await
        .unwrap();
    let gamma = titles!(
        Book::filter(Book::publisher_id.eq(Id::<Publisher>::new(1))),
        db
    );
    json!({"reviewed": reviewed, "unreviewed": unreviewed, "no_publisher": no_publisher,
           "authors_missing_reviews": authors_missing_reviews, "delta": delta, "gamma": gamma})
}

/// whereassoc.15 preloading what the conditions selected.
async fn w15(db: &Db) -> Value {
    let authors = Author::filter(Author::books.exists())
        .distinct()
        .order(Author::id)
        .includes(Author::books)
        .all(db)
        .await
        .unwrap();
    let shapes: Vec<Value> = authors
        .iter()
        .map(|x| {
            let mut t: Vec<String> = x.books().iter().map(|b| b.title.clone()).collect();
            t.sort();
            json!([x.name, t])
        })
        .collect();
    let preload: Vec<Value> = Author::filter(Author::profile.missing())
        .order(Author::id)
        .includes(Author::books)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|x| json!([x.name, x.books().len()]))
        .collect();
    let eager: Vec<Value> = Author::query()
        .distinct()
        .joins(Author::books)
        .filter(Book::status.eq("in_print"))
        .order(Author::id)
        .includes(Author::books.filter(Book::status.eq("in_print")))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|x| {
            let mut t: Vec<String> = x.books().iter().map(|b| b.title.clone()).collect();
            t.sort();
            json!([x.name, t])
        })
        .collect();
    let book_authors: Vec<Value> = Book::filter(Book::publisher.exists())
        .order(Book::id)
        .includes(Book::author)
        .all(db)
        .await
        .unwrap()
        .iter()
        .take(4)
        .map(|b| json!([b.title, b.author().name]))
        .collect();
    let counts: Vec<i64> = Author::query()
        .joins(Author::books)
        .order(Author::id)
        .group(Author::id)
        .select(count())
        .all(db)
        .await
        .unwrap();
    json!({"shapes": shapes, "preload": preload, "eager": eager, "book_authors": book_authors, "counts": counts})
}

/// whereassoc.16 destroying through a polymorphic condition.
async fn w16(db: &Db) -> Value {
    let ada = a(1);
    let found = Comment::filter(Comment::commentable.eq(ada))
        .all(db)
        .await
        .unwrap();
    let destroyed = found.len();
    for c in found {
        c.destroy(db).await.unwrap();
    }
    let left = Comment::filter(Comment::commentable.eq(ada))
        .count(db)
        .await
        .unwrap();
    let total = Comment::query().count(db).await.unwrap();
    let books = Book::filter(Book::author_id.eq(ada))
        .count(db)
        .await
        .unwrap();
    let assoc_exists = Author::filter(Author::comments.exists())
        .select(Author::id)
        .distinct()
        .size(db)
        .await
        .unwrap();
    let missing_comments = names!(Author::filter(Author::comments.missing()), db);
    let book_comments = titles!(Book::filter(Book::comments.exists()).distinct(), db);
    json!({"destroyed": destroyed, "left": left, "total": total, "books": books, "assoc_exists": assoc_exists,
           "missing_comments": missing_comments, "book_comments": book_comments})
}
