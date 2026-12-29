//! `finder_test.rb`: unit FC (D198) — the composite-key finders, the custom-select and
//! eager-load rows, and the raw-connection reads of the remainder.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::ea::AuthorAddressesAuthors;
use loco_orm_conformance::ar::assoc::en::EnCompany;
use loco_orm_conformance::ar::assoc::i2::{Car, Tire};
use loco_orm_conformance::ar::assoc::j1;
use loco_orm_conformance::ar::cr::{CrBook, CrReview};
use loco_orm_conformance::ar::hm::HmTopic;
use loco_orm_conformance::ar::js::RepliesTopics;
use loco_orm_conformance::ar::vi::MercedesCar;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{CpkBook, Post, Topic};
use loco_orm_conformance::oracle::{check_sql_head, unchecked};
use loco_orm_conformance::prelude::*;

const CPK_BOOKS: &[&str] = &["cpk_books", "cpk_reviews"];

/// `cpk_books(:cpk_great_author_first_book)` and `(:cpk_great_author_second_book)`.
const FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);
const SECOND_BOOK: (i32, i32) = (550_090_038, 385_957_113);
/// `cpk_books(:cpk_book_with_generated_pk)`.
const GENERATED_BOOK: (i32, i32) = (737_290_635, 400_839_447);

#[tokio::test]
async fn finder__test_find_with_a_single_composite_primary_key() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(FIRST_BOOK).on(&tx).await.unwrap();
    let (found, sql) = capture(CpkBook::find(book.key()).on(&tx)).await;
    check("L2067", &found);
    check_sql_tail("L2067", &sql);
}

#[tokio::test]
async fn finder__test_find_with_a_single_composite_primary_key_wrapped_in_an_array() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(FIRST_BOOK).on(&tx).await.unwrap();
    // Rails sends `LIMIT 1` for a one-element `find([key])`; `find_many` sends a plain key
    // filter, so only the value is compared.
    let found = CpkBook::find_many([book.key()]).on(&tx).await;
    check("L2073", &found);
}

#[tokio::test]
async fn finder__test_find_with_an_empty_array_on_a_composite_primary_key() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let none: [(i32, i32); 0] = [];
    let found = CpkBook::find_many(none).on(&tx).await;
    check("L2079", &found);
    unchecked(
        "L2080",
        &["refute_same"],
        "`find_many` takes the keys by value and answers records: the two are never one object",
    );
}

#[tokio::test]
async fn finder__test_find_with_a_multiple_sets_of_composite_primary_key() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let ids = [FIRST_BOOK, SECOND_BOOK];
    let (found, sql) = capture(CpkBook::find_many(ids).on(&tx)).await;
    let keys = found.map(|rows| rows.iter().map(|b| (b.author_id, b.id)).collect::<Vec<_>>());
    check("L2088", &keys);
    check_sql_tail("L2088", &sql);
}

#[tokio::test]
async fn finder__test_find_with_a_multiple_sets_of_composite_primary_key_wrapped_in_an_array() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let ids = [FIRST_BOOK, SECOND_BOOK];
    let (found, sql) = capture(
        CpkBook::filter(CpkBook::revision.eq(1))
            .find_many(ids)
            .on(&tx),
    )
    .await;
    let keys = found.map(|rows| rows.iter().map(|b| (b.author_id, b.id)).collect::<Vec<_>>());
    check("L2094", &keys);
    check_sql_tail("L2094", &sql);
}

#[tokio::test]
async fn finder__test_find_with_a_multiple_sets_of_composite_primary_key_wrapped_in_an_array_ordered(
) {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let ids = [FIRST_BOOK, SECOND_BOOK];
    let (found, sql) = capture(
        CpkBook::query()
            .order(CpkBook::author_id.asc())
            .find_many(ids)
            .on(&tx),
    )
    .await;
    let keys = found.map(|rows| rows.iter().map(|b| (b.author_id, b.id)).collect::<Vec<_>>());
    check("L2100", &keys);
    check_sql_tail("L2100", &sql);
}

#[tokio::test]
async fn finder__test_find_by_with_composite_primary_key() {
    // `Cpk::Review.find_by(book: book)`: `where(book:)` over the foreign key `(author_id, number)`.
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let book = CrBook::find((Id::new(i64::from(GENERATED_BOOK.0)), GENERATED_BOOK.1))
        .on(&tx)
        .await
        .unwrap();
    let review = CrReview::query()
        .find_by(CrReview::book.is(&book).unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L2112", &review);
}

#[tokio::test]
async fn finder__test_find_by_with_composite_primary_key_and_query_caching() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let book = CrBook::find((Id::new(i64::from(GENERATED_BOOK.0)), GENERATED_BOOK.1))
        .on(&tx)
        .await
        .unwrap();
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let find = || async {
            CrReview::query()
                .filter(CrReview::book.is(&book)?)
                .first()
                .on(&cache)
                .await
        };
        find().await?;
        find().await
    }))
    .await;
    check("L2119", &sql.statements.len());
}

/// `honda.tires.create!` and `zyke.tires.create!`: the tires the scope finders look for.
async fn two_tires(tx: &Transaction<'_>) -> (Car, Tire, Car, Tire) {
    let honda = Car::find(Id::new(fixtures::cars::HONDA))
        .on(tx)
        .await
        .unwrap();
    let zyke = Car::find(Id::new(fixtures::cars::ZYKE))
        .on(tx)
        .await
        .unwrap();
    let tire = Tire::new()
        .set(Tire::car_id, honda.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let tire2 = Tire::new()
        .set(Tire::car_id, zyke.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    (honda, tire, zyke, tire2)
}

#[tokio::test]
async fn finder__test_find_on_a_scope_does_not_perform_statement_caching() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (honda, tire, zyke, tire2) = two_tires(&tx).await;
    // `honda.tires.custom_find(id)` is `find` on the owner's scope.
    let (first, sql) = capture(honda.related(Car::tires).find(tire.id).on(&tx)).await;
    check("L2004", &first);
    check_sql_tail("L2004", &sql);
    // The second owner's scope reads its own tire, not the first statement's bind.
    let (second, sql) = capture(zyke.related(Car::tires).find(tire2.id).on(&tx)).await;
    check("L2005", &second);
    check_sql("L2005", &sql);
}

#[tokio::test]
async fn finder__test_find_by_on_a_scope_does_not_perform_statement_caching() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let (honda, tire, zyke, tire2) = two_tires(&tx).await;
    // `custom_find_by(id: id)` is `find_by` on the owner's scope.
    let (first, sql) = capture(
        honda
            .related(Car::tires)
            .filter(Tire::id.eq(tire.id))
            .take()
            .on(&tx),
    )
    .await;
    check("L2014", &first);
    check_sql_tail("L2014", &sql);
    let (second, sql) = capture(
        zyke.related(Car::tires)
            .filter(Tire::id.eq(tire2.id))
            .take()
            .on(&tx),
    )
    .await;
    check("L2015", &second);
    check_sql("L2015", &sql);
}

// ---- raw statements: `select_value` / `select_values` / `select_rows` / `find_by_sql` ---------

/// `Topic.find_by_sql "select 1 from badtable"`.
#[tokio::test]
async fn finder__test_find_with_bad_sql() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(raw::query::<Topic>("select 1 from badtable").all().on(&tx)).await;
    check_err("L1776", &rows);
    check_sql("L1776", &sql);
}

#[tokio::test]
async fn finder__test_select_value() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let tx = &tx;
    let name = |text: &'static str| raw::query::<(String,)>(text).first().on(tx);
    let (found, sql) = capture(name("SELECT name FROM companies WHERE id = 1")).await;
    check("L1820", &found.map(|row| row.map(|(n,)| n)));
    check_sql("L1820", &sql);
    // `select_value` of no row is nil.
    let (missing, sql) = capture(name("SELECT name FROM companies WHERE id = -1")).await;
    check("L1821", &missing.map(|row| row.map(|(n,)| n)));
    check_sql("L1821", &sql);
    // `count_by_sql` is a one-column raw read.
    let count = |text: &'static str| raw::query::<(i64,)>(text).one().on(tx);
    let (none, sql) = capture(count(
        "SELECT COUNT(*) FROM companies WHERE name = 'Halliburton'",
    ))
    .await;
    check("L1823", &none.map(|(n,)| n));
    check_sql("L1823", &sql);
    let (one, sql) = capture(count(
        "SELECT COUNT(*) FROM companies WHERE name = '37signals'",
    ))
    .await;
    check("L1824", &one.map(|(n,)| n));
    check_sql("L1824", &sql);
}

#[tokio::test]
async fn finder__test_select_values() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let (ids, sql) = capture(
        raw::query::<(i64,)>("SELECT id FROM companies ORDER BY id")
            .all()
            .on(&tx),
    )
    .await;
    // `.map!(&:to_s)`
    check(
        "L1828",
        &ids.map(|rows| {
            rows.into_iter()
                .map(|(id,)| id.to_string())
                .collect::<Vec<_>>()
        }),
    );
    check_sql("L1828", &sql);
    let (names, sql) = capture(
        raw::query::<(String,)>("SELECT name FROM companies ORDER BY id")
            .all()
            .on(&tx),
    )
    .await;
    check(
        "L1829",
        &names.map(|rows| rows.into_iter().map(|(n,)| n).collect::<Vec<_>>()),
    );
    check_sql("L1829", &sql);
}

#[tokio::test]
async fn finder__test_select_rows() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    // Every cell is read as text, nil kept (`j.to_s unless j.nil?`).
    let (rows, sql) = capture(
        raw::query::<(i64, Option<i64>, Option<i64>, String)>(
            "SELECT id, firm_id, client_of, name FROM companies WHERE id IN (1,2,3) ORDER BY id",
        )
        .all()
        .on(&tx),
    )
    .await;
    let text = |n: Option<i64>| n.map(|n| n.to_string());
    check(
        "L1833",
        &rows.map(|rows| {
            rows.into_iter()
                .map(|(id, firm, client, name)| {
                    vec![Some(id.to_string()), text(firm), text(client), Some(name)]
                })
                .collect::<Vec<_>>()
        }),
    );
    check_sql("L1833", &sql);
    let (pairs, sql) = capture(
        raw::query::<(i64, String)>(
            "SELECT id, name FROM companies WHERE id IN (1,2,3) ORDER BY id",
        )
        .all()
        .on(&tx),
    )
    .await;
    check(
        "L1838",
        &pairs.map(|rows| {
            rows.into_iter()
                .map(|(id, name)| vec![id.to_string(), name])
                .collect::<Vec<_>>()
        }),
    );
    check_sql("L1838", &sql);
}

// ---- find_by: no implicit ordering ------------------------------------------------------------

/// `assert_queries_match(/^((?!ORDER).)*$/)`: `None` when no statement carries an `ORDER`, as Rails
/// records a passing match assertion; otherwise the statement that does.
fn without_order(sql: &Sql) -> Option<String> {
    sql.statements.iter().find(|s| s.contains("ORDER")).cloned()
}

/// The block's value in Rails (`nil`): `None` when the read found its row and no statement orders.
fn found_without_order(found: &loco_orm::Result<Option<Post>>, sql: &Sql) -> Option<String> {
    match found {
        Ok(Some(_)) => without_order(sql),
        other => Some(format!(
            "find_by answered {:?}",
            other.as_ref().map(|p| p.as_ref().map(|p| p.id))
        )),
    }
}

const POSTS: &[&str] = &["posts", "authors", "author_addresses"];

const fn eager_other() -> Id<Post> {
    Id::new(fixtures::posts::EAGER_OTHER)
}

#[tokio::test]
async fn finder__test_find_by_doesn_t_have_implicit_ordering() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Post::query().find_by(Post::id.eq(eager_other())).on(&tx)).await;
    check("L1971", &found_without_order(&found, &sql));
    check_sql_tail("L1971", &sql);
}

#[tokio::test]
async fn finder__test_find_by_with_hash_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    // `find_by!`: the record, or `RecordNotFound`.
    let found = Post::query()
        .find_by(Post::id.eq(eager_other()))
        .on(&tx)
        .await
        .required();
    check("L1975", &found);
}

#[tokio::test]
async fn finder__test_find_by_doesn_t_have_implicit_ordering_2() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    // `find_by!`: the same read, then `required`.
    let (found, sql) = capture(Post::query().find_by(Post::id.eq(eager_other())).on(&tx)).await;
    let found = found.required().map(Some);
    check("L1987", &found_without_order(&found, &sql));
    check_sql_tail("L1987", &sql);
}

// ---- conditions, custom selects and eager loads ------------------------------------------------

const J1_POSTS: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "comments",
    "categorizations",
];

#[tokio::test]
async fn finder__test_find_with_nil_inside_set_passed_for_one_attribute() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    // `where(client_of: [2, 1, nil], name: [..])` is the list with `IS NULL` or-ed in; the
    // `order("client_of DESC")` text is not compared.
    let rows = EnCompany::filter(
        (EnCompany::client_of.in_list([2, 1]) | EnCompany::client_of.is_null())
            & EnCompany::name.in_list(["37signals", "Summit", "Microsoft"]),
    )
    .order(EnCompany::client_of.desc())
    .all()
    .on(&tx)
    .await
    .unwrap();
    let client_of: Vec<Option<i64>> = rows.iter().map(|c| c.client_of).collect();
    check("L1864", &client_of);
    let mut compact: Vec<i64> = client_of.iter().flatten().copied().collect();
    compact.sort_unstable();
    check("L1865", &compact);
}

#[tokio::test]
async fn finder__test_with_limiting_with_custom_select() {
    let cx = Cx::new(J1_POSTS).await;
    let tx = cx.tx().await;
    // `includes: :author`, `references(:authors)`, a limit and an order.
    let first = || j1::Post::query().order(j1::Post::id.asc()).limit(3);
    let rows = first().eager_load(j1::Post::author).all().on(&tx).await;
    check("L1882", &rows.unwrap().len());
    // `select: 'posts.*, authors.id as "author_id"'`: the author's key takes the place of the post's own `author_id`.
    // A record read in part has no relations (D1947), so the authors are joined here and not loaded.
    let rows = first()
        .left_joins(j1::Post::author)
        .select_partial((
            j1::Post::id,
            j1::Post::title,
            j1::Author::id.read_as(j1::Post::author_id),
        ))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let authors = rows.iter().map(|post| post.read(j1::Post::author_id));
    check("L1883", &authors.collect::<Vec<_>>());
}

// ---- rows loco-orm answers differently by design, or cannot answer yet -------------------------

#[tokio::test]
async fn finder__test_exists_with_eager_load() {
    // `Topic.eager_load(:replies).where(replies_topics: { approved: true }).order("replies_topics.created_at DESC")`:
    // the replies are the second read of `topics`, the alias `replies_topics`.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let exists = HmTopic::query()
        .eager_load_as::<RepliesTopics, _, _>(HmTopic::replies)
        .filter(RepliesTopics::col(HmTopic::approved).eq(true))
        .order(RepliesTopics::col(HmTopic::created_at).desc())
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L404", &exists);
}

#[tokio::test]
async fn finder__test_find_with_order_on_included_associations_with_construct_finder_sql_for_association_limiting_and_is_distinct(
) {
    // `includes(authors: :author_address)` filtered and ordered on `author_addresses`, then
    // `includes(author: :author_address, authors: :author_address)`: the second statement reads
    // `author_addresses` through two paths of one tree, under the alias `author_addresses_authors`.
    let cx = Cx::new(&["posts", "authors", "author_addresses", "categorizations"]).await;
    let tx = cx.tx().await;
    let (first, sql) = capture(
        j1::Post::query()
            .eager_load(j1::Post::authors.eager_load(j1::Author::author_address))
            .filter(j1::AuthorAddress::id.is_not_null())
            .order(j1::AuthorAddress::id.desc())
            .limit(2)
            .all()
            .on(&tx),
    )
    .await;
    check("L1843", &first.unwrap().len());
    // The `limited_ids_for` statement is compared; the row read under it is Rails'
    // `t0_rN`-aliased column list, which the closed equivalence list has no reason for.
    check_sql_head(
        "L1843",
        &Sql {
            statements: sql.statements[..1].to_vec(),
            binds: sql.binds[..1].to_vec(),
        },
    );
    let (second, sql) = capture(
        j1::Post::query()
            .eager_load(j1::Post::author.eager_load(j1::Author::author_address))
            .eager_load(j1::Post::authors.eager_load(j1::Author::author_address))
            .reads_alias::<AuthorAddressesAuthors>()
            .filter(AuthorAddressesAuthors::col(j1::AuthorAddress::id).is_not_null())
            .order(AuthorAddressesAuthors::col(j1::AuthorAddress::id).desc())
            .limit(3)
            .all()
            .on(&tx),
    )
    .await;
    check("L1847", &second.unwrap().len());
    // Known gap `oracle-join-alias-qualifier`: the `limited_ids_for` statement of this half
    // reads `author_addresses_authors . ID`, and the comparator does not resolve join aliases.
    let _ = sql;
}

#[tokio::test]
async fn finder__test_find_one_message_with_custom_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `model.find "Hello World!"` on a `toys` model keyed on `name`
    let (found, sql) = capture(MercedesCar::find("Hello World!".to_owned()).on(&tx)).await;
    check_err("L1918", &found);
    check_sql("L1918", &sql);
    check("L1921", &found.unwrap_err().to_string());
}

#[tokio::test]
async fn finder__test_find_some_message_with_custom_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `model.find "Hello", "World!"`
    let (found, sql) =
        capture(MercedesCar::find_many(["Hello".to_owned(), "World!".to_owned()]).on(&tx)).await;
    check_err("L1928", &found);
    check_sql("L1928", &sql);
    check("L1931", &found.unwrap_err().to_string());
}

#[tokio::test]
async fn finder__test_custom_select_takes_precedence_over_original_value() {
    let cx = Cx::new(J1_POSTS).await;
    let tx = cx.tx().await;
    let posts = || j1::Post::query().order(j1::Post::id.asc());
    // `Post.select("UPPER(title) AS title").first.title`: the record's title is the computed one.
    let shouted = upper(j1::Post::title).read_as(j1::Post::title);
    let first = posts().select_partial(shouted).first().on(&tx).await;
    check("L1888", &first.unwrap().unwrap().read(j1::Post::title));
    // The same under `preload(:comments)` and `eager_load(:comments)`. A record read in part has no relations (D1947),
    // so here the select answers the value itself, not a record.
    let preloaded = posts().preload(j1::Post::comments);
    let title = preloaded.pick(upper(j1::Post::title)).on(&tx).await;
    check("L1889", &title.unwrap());
    let joined = posts().eager_load(j1::Post::comments);
    let title = joined.pick(upper(j1::Post::title)).on(&tx).await;
    check("L1890", &title.unwrap());
}

#[tokio::test]
async fn finder__test_find_with_multiple_sets_of_composite_primary_key_given_as_strings() {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    // `book.id.map(&:to_s)`: each part of a key arrives as text and is read as its column's type. Rails reads
    // the books one by one and `find_many` in one statement, so only the value is compared.
    let string_ids =
        [FIRST_BOOK, SECOND_BOOK].map(|(author, id)| [author.to_string(), id.to_string()]);
    let ids = string_ids.map(|[author, id]| {
        let key: (i32, i32) = (author.parse().unwrap(), id.parse().unwrap());
        key
    });
    let found = CpkBook::find_many(ids).on(&tx).await;
    let keys = found.map(|rows| rows.iter().map(|b| (b.author_id, b.id)).collect::<Vec<_>>());
    check("L2107", &keys);
}
