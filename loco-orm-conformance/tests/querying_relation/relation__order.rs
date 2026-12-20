//! `relation/order_test.rb` (unit HY, D242). Rails orders by hashes, symbols, strings and Arel
//! nodes; the typed forms are a column, `.asc()` / `.desc()` and a tuple of them. The string
//! forms (`"name"`, `"books.name desc"`) are `na(R03)` elsewhere and are not repeated here.

use loco_orm_conformance::ar::assoc::hy::HyBook;
use loco_orm_conformance::ar::rq::RqAuthor;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses"];

/// The relation the oracle records: `{"__relation": class, "records": [..]}`.
fn relation<T: loco_orm_conformance::ser::Ser>(
    class: &str,
    rows: &loco_orm::Result<Vec<T>>,
) -> serde_json::Value {
    use loco_orm_conformance::ser::Ser;
    serde_json::json!({ "__relation": class, "records": rows.ser() })
}

/// The clock the books are stamped by: Rails ran this file on 2026-12-02 (SQLite) and 2026-12-05
/// (PostgreSQL) at 17:02:33 UTC, and `updated_on` is the day it stamped.
async fn cx() -> Cx {
    let at = match Dialect::current() {
        Dialect::Postgres => 1_796_490_153,
        Dialect::Sqlite => 1_796_230_953,
    };
    let now = loco_orm::Timestamp::from_timestamp(at, 0).unwrap_or_default();
    Cx::at(FIXTURES, now).await
}

/// `Book.delete_all`, then Zulu (david), Yankee (mary), X-Ray (david), in this order.
async fn books(tx: &Transaction<'_>) {
    HyBook::query()
        .all_rows()
        .delete_all()
        .on(tx)
        .await
        .unwrap();
    for (name, author) in [("Zulu", 1), ("Yankee", 2), ("X-Ray", 1)] {
        HyBook::new()
            .set(HyBook::name, Some(name.to_owned()))
            .set(HyBook::author_id, Some(Id::new(author)))
            .create()
            .on(tx)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn relation__order__test_order_asc() {
    let cx = cx().await;
    let tx = cx.tx().await;
    books(&tx).await;
    // `order(name: :asc)`.
    check(
        "L21",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(:name)`.
    check(
        "L24",
        &relation(
            "Book",
            &HyBook::query().order(HyBook::name).all().on(&tx).await,
        ),
    );
    // `order(Book.arel_table["name"])`.
    check(
        "L27",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .reorder(HyBook::name)
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(books: { name: :asc })`.
    check(
        "L28",
        &relation(
            "Book",
            &HyBook::query()
                .reorder(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(name: :ASC)`: the direction has one typed spelling.
    check(
        "L22",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(name: "asc")`.
    check(
        "L23",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("name")`: the column, ascending.
    check(
        "L25",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("books.name")`.
    check(
        "L26",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn relation__order__test_order_desc() {
    let cx = cx().await;
    let tx = cx.tx().await;
    books(&tx).await;
    // `order(name: :desc)`.
    check(
        "L38",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(:name).reverse_order`.
    check(
        "L41",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name)
                .reverse_order()
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(Book.arel_table["name"].desc)`.
    check(
        "L43",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::id.asc())
                .reorder(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(books: { name: :desc })`.
    check(
        "L44",
        &relation(
            "Book",
            &HyBook::query()
                .reorder(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(name: :DESC)`.
    check(
        "L39",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(name: "desc")`.
    check(
        "L40",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("name desc")`.
    check(
        "L42",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(books: { name: :desc })`.
    check(
        "L45",
        &relation(
            "Book",
            &HyBook::query()
                .order(HyBook::name.desc())
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn relation__order__test_order_with_association() {
    let cx = cx().await;
    let tx = cx.tx().await;
    books(&tx).await;
    let included = || HyBook::query().left_joins(HyBook::author);
    // `order(authors: { name: :asc }, books: { name: :asc })`.
    check(
        "L55",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.asc(), HyBook::name.asc()))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order({ authors: { name: :asc } }, Book.arel_table[:name])`.
    check(
        "L58",
        &relation(
            "Book",
            &included()
                .order(RqAuthor::name.asc())
                .order(HyBook::name)
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(Author.arel_table[:name], Book.arel_table[:name])`.
    check(
        "L59",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name, HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(authors: { name: :desc }, books: { name: :asc })`.
    check(
        "L63",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.desc(), HyBook::name.asc()))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(Author.arel_table[:name].desc, books: { name: :asc })`.
    check(
        "L65",
        &relation(
            "Book",
            &included()
                .order(RqAuthor::name.desc())
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order({ authors: { name: :desc } }, :name)`.
    check(
        "L66",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.desc(), HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("authors.name", books: { name: :asc })`.
    check(
        "L56",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.asc(), HyBook::name.asc()))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("authors.name", "books.name")`.
    check(
        "L57",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.asc(), HyBook::name.asc()))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("authors.name desc", books: { name: :asc })`.
    check(
        "L64",
        &relation(
            "Book",
            &included()
                .order((RqAuthor::name.desc(), HyBook::name.asc()))
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn relation__order__test_order_with_association_alias() {
    let cx = cx().await;
    let tx = cx.tx().await;
    books(&tx).await;
    // `includes(:author)` joins `authors` under the alias `author`; the typed column is the
    // same table reached through the relation, whatever Rails names it.
    let by_author =
        |sort: loco_orm::Sort<RqAuthor, _>| HyBook::query().left_joins(HyBook::author).order(sort);
    // `order(author: { name: :asc }, books: { name: :asc })`.
    check(
        "L78",
        &relation(
            "Book",
            &by_author(RqAuthor::name.asc())
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order({ author: { name: :asc } }, :name)`.
    check(
        "L80",
        &relation(
            "Book",
            &by_author(RqAuthor::name.asc())
                .order(HyBook::name)
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(author: { name: :desc }, books: { name: :asc })`.
    check(
        "L85",
        &relation(
            "Book",
            &by_author(RqAuthor::name.desc())
                .order(HyBook::name.asc())
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order({ author: { name: :desc } }, :name)`.
    check(
        "L87",
        &relation(
            "Book",
            &by_author(RqAuthor::name.desc())
                .order(HyBook::name)
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("author.name", books: { name: :asc })`.
    check(
        "L79",
        &relation(
            "Book",
            &HyBook::query()
                .left_joins(HyBook::author)
                .order((RqAuthor::name.asc(), HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(author_name, :name)`, `author_name` being `authors` aliased `author`.
    check(
        "L81",
        &relation(
            "Book",
            &HyBook::query()
                .left_joins(HyBook::author)
                .order((RqAuthor::name.asc(), HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order("author.name desc", books: { name: :asc })`.
    check(
        "L86",
        &relation(
            "Book",
            &HyBook::query()
                .left_joins(HyBook::author)
                .order((RqAuthor::name.desc(), HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
    // `order(author_name.desc, :name)`.
    check(
        "L88",
        &relation(
            "Book",
            &HyBook::query()
                .left_joins(HyBook::author)
                .order((RqAuthor::name.desc(), HyBook::name))
                .all()
                .on(&tx)
                .await,
        ),
    );
}
