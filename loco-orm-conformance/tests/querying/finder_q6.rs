//! `finder_test.rb`: unit Q6 (D180) — the `exists?` / `include?` / `find` / `first` / `find_by_sql`
//! remainder, from `finder_test_exists_uses_existing_scope` to `test_count_by_sql`.

use loco_orm::raw;
use loco_orm::types::Attr;
use loco_orm::zone::{TimeWithZone, TimeZone, ZonedAttr};
use loco_orm::TableAlias;
use loco_orm_conformance::ar::assoc::e3::AsClass;
use loco_orm_conformance::ar::assoc::q6::*;
use loco_orm_conformance::ar::assoc::r1::{Author, Post};
use loco_orm_conformance::ar::assoc::t3::{Reply, Topic as ReplyTopic, WhichTopic};
use loco_orm_conformance::ar::assoc::{j1, t3, Account, AsRails, Client, Company};
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{CpkBook, Customer, Developer, Topic};
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

/// The dialect's own placeholder for a raw statement's first bind (`?` on SQLite, `$1` on PostgreSQL).
fn first_bind() -> &'static str {
    match OracleDialect::current() {
        OracleDialect::Postgres => "$1",
        OracleDialect::Sqlite => "?",
    }
}

/// `assert_queries_match(/ORDER BY .. /i) { .. }`: `None` when a statement matches, as Rails records
/// a passing match assertion; otherwise what went wrong.
fn ordered(found: &loco_orm::Result<bool>, sql: &Sql, tail: &str) -> Option<String> {
    match found {
        Ok(true) => {}
        other => return Some(format!("include? answered {other:?}")),
    }
    let want = tail.to_lowercase();
    let hit = sql
        .statements
        .iter()
        .any(|s| s.replace('"', "").to_lowercase().contains(&want));
    (!hit).then(|| format!("no statement matched {tail}"))
}

/// The Ruby class a value of this type reads as (`NaiveDateTime` is `Time`).
fn ruby_class<T: 'static>(_: &T) -> &'static str {
    if std::any::TypeId::of::<T>() == std::any::TypeId::of::<NaiveDateTime>() {
        "Time"
    } else {
        "Object"
    }
}

const POSTS: &[&str] = &["posts", "comments", "authors", "author_addresses"];
const TOPICS: &[&str] = &["topics"];
const CUSTOMERS: &[&str] = &["customers"];

/// `assert_queries_match(/SELECT 1 AS one/i)`: `None` when a statement is the probe, as Rails
/// records a passing match assertion.
fn probe_in(sql: &Sql) -> Option<String> {
    let probes = sql
        .statements
        .iter()
        .filter(|s| s.to_lowercase().contains("select 1 as one"))
        .count();
    (probes == 0).then(|| format!("{} statements, no probe", sql.statements.len()))
}

#[tokio::test]
async fn finder__test_exists_uses_existing_scope() {
    // `includes(:posts).where(posts: { id: .. })` references the table: one LEFT JOIN statement.
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let david = Author::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let post = david
        .related(Author::posts)
        .order(Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let authors = Author::query()
        .eager_load(Author::posts)
        .filter(Author::name.eq("David"))
        .filter(Post::id.eq(post.id));
    check("L224", &authors.contains(david.id).on(&tx).await);
}

#[tokio::test]
async fn finder__test_any_with_scope_on_hash_includes() {
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "categorizations",
        "categories",
    ])
    .await;
    let tx = cx.tx().await;
    let david = j1::Author::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let post = david
        .related(j1::Author::posts)
        .order(j1::Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `includes(author: :posts).where(posts: { id: .. })` references `posts`: one LEFT JOIN statement.
    let categories = j1::Categorization::query()
        .eager_load(j1::Categorization::author.eager_load(j1::Author::posts))
        .filter(j1::Post::id.eq(post.id));
    check("L230", &categories.exists().on(&tx).await);
}

#[tokio::test]
async fn finder__test_exists_with_string() {
    let cx = Cx::new(&["subscribers"]).await;
    let tx = cx.tx().await;
    let has = |nick: &str| Subscriber::query().contains(nick.to_owned()).on(&tx);
    check("L247", &has("foo").await);
    check("L248", &has("   ").await);
    Subscriber::new()
        .set(Subscriber::nick, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Subscriber::new()
        .set(Subscriber::nick, "   ")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L253", &has("foo").await);
    check("L254", &has("   ").await);
}

#[tokio::test]
async fn finder__test_exists_with_loaded_relation_having_unsaved_records() {
    // Rails L310 loads the posts (a non-empty relation), destroys them, and `exists?` still asks the
    // database: the probe is sent even though the relation was loaded.
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let david = Author::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = david.related(Author::posts).all().on(&tx).await.unwrap();
    check_held("L310", &["refute_empty"], !posts.is_empty());
    for post in posts {
        post.destroy().on(&tx).await.unwrap();
    }
    let (found, sql) = capture(david.related(Author::posts).exists().on(&tx)).await;
    check("L313", &probe_in(&sql));
    // `assert_not_predicate posts, :exists?` is the block's second inner assertion.
    check("L313/1:refute", &found.unwrap());
}

#[tokio::test]
async fn finder__test_exists_with_loaded_relation_having_updated_owner_record() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let david = Author::find(Id::new(fixtures::authors::DAVID))
        .on(&tx)
        .await
        .unwrap();
    let posts = david.related(Author::posts).all().on(&tx).await.unwrap();
    check_held("L320", &["refute_empty"], !posts.is_empty());
    for post in posts {
        post.change()
            .set(Post::author_id, None)
            .update()
            .on(&tx)
            .await
            .unwrap();
    }
    let (found, sql) = capture(david.related(Author::posts).exists().on(&tx)).await;
    // `assert_not_predicate author.posts, :exists?` sits inside `assert_queries_count(1)`: one probe.
    check("L327", &sql.statements.len());
    check("L327/1:refute", &found.unwrap());
}

#[tokio::test]
async fn finder__test_exists_with_distinct_and_offset_and_eagerload_and_order() {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let comments = |offset| {
        Post::query()
            .eager_load(Post::comments)
            .distinct()
            .offset(offset)
            .order(loco_orm_conformance::ar::assoc::r1::Comment::post_id.asc())
    };
    check("L357", &comments(10).exists().on(&tx).await);
    check("L358", &comments(11).exists().on(&tx).await);
}

// `Topic.joins(:replies).where(replies_topics: { approved: true }).order("replies_topics.created_at DESC")`:
// the replies are the `topics` table read a second time, as `replies_topics`.

#[tokio::test]
async fn finder__test_exists_with_joins() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let found = ReplyTopic::query()
        .join_alias::<RepliesTopics, _, _>(ReplyTopic::replies)
        .filter(RepliesTopics::col(Reply::approved).eq(true))
        .order(RepliesTopics::col(Reply::created_at).desc())
        .exists()
        .on(&tx)
        .await;
    check("L396", &found);
}

#[tokio::test]
async fn finder__test_exists_with_left_joins() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let found = ReplyTopic::query()
        .left_join_alias::<RepliesTopics, _, _>(ReplyTopic::replies)
        .filter(RepliesTopics::col(Reply::approved).eq(true))
        .order(RepliesTopics::col(Reply::created_at).desc())
        .exists()
        .on(&tx)
        .await;
    check("L400", &found);
}

#[tokio::test]
async fn finder__test_exists_with_includes_limit_and_empty_result() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `assert_no_queries { .. limit(0).exists? }`: a zero limit is answered without a statement.
    let (found, sql) = capture(
        ReplyTopic::query()
            .includes(ReplyTopic::replies)
            .limit(0)
            .exists()
            .on(&tx),
    )
    .await;
    check("L408", &sql.statements.len());
    check("L408/0:assert_equal", &found.unwrap());
    // `limit(1).where("0 = 1")`: one probe.
    let (found, sql) = capture(
        ReplyTopic::query()
            .includes(ReplyTopic::replies)
            .limit(1)
            .filter(raw::condition("0 = 1"))
            .exists()
            .on(&tx),
    )
    .await;
    check("L409", &sql.statements.len());
    check("L409/0:assert_equal", &found.unwrap());
}

/// `Author` (`author.rb`): `has_many :unique_categorized_posts, -> { distinct }, through: :categorizations`.
#[model(table_name = "authors")]
#[has_many(categorizations: UcCategorization, foreign_key = author_id)]
#[has_many(unique_categorized_posts: UcPost, through = categorizations, source = post, scope = loco_orm::Query::distinct)]
pub struct UcAuthor {
    id: Id<UcAuthor>,
    name: String,
}

#[model(table_name = "categorizations")]
#[belongs_to(author: UcAuthor)]
#[belongs_to(post: UcPost)]
pub struct UcCategorization {
    id: Id<UcCategorization>,
    author_id: Option<Id<UcAuthor>>,
    post_id: Option<Id<UcPost>>,
}

/// `Post` (`post.rb`): `has_many :special_comments`.
#[model(table_name = "posts")]
#[has_many(special_comments: UcSpecialComment, foreign_key = post_id, scope = special_only)]
pub struct UcPost {
    id: Id<UcPost>,
    title: String,
}

/// `SpecialComment < Comment` (`comment.rb`), whose `default_scope` leaves out the deleted ones.
#[model(table_name = "comments")]
pub struct UcSpecialComment {
    id: Id<UcSpecialComment>,
    post_id: Id<UcPost>,
    #[column(name = "type")]
    type_: Option<String>,
    tags_count: Option<i32>,
    deleted_at: Option<NaiveDateTime>,
}

fn special_only(q: Query<UcSpecialComment>) -> Query<UcSpecialComment> {
    q.filter(UcSpecialComment::type_.in_list(["SpecialComment", "SubSpecialComment"]))
        .filter(UcSpecialComment::deleted_at.is_null())
}

#[tokio::test]
async fn finder__test_exists_with_distinct_association_includes_and_limit() {
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "categorizations",
        "categories",
        "comments",
    ])
    .await;
    let tx = cx.tx().await;
    let author = UcAuthor::query().first_or_fail().on(&tx).await.unwrap();
    let posts = author
        .related(UcAuthor::unique_categorized_posts)
        .includes(UcPost::special_comments);
    // `limit(0)` is answered without a statement; `includes` adds no join to `exists?`.
    let (found, sql) = capture(posts.clone().limit(0).exists().on(&tx)).await;
    check("L415", &sql.statements.len());
    check("L415/0:assert_equal", &found.unwrap());
    let (found, sql) = capture(posts.limit(1).exists().on(&tx)).await;
    check("L416", &sql.statements.len());
    check("L416/0:assert_equal", &found.unwrap());
}

#[tokio::test]
async fn finder__test_exists_with_distinct_association_includes_limit_and_order() {
    let cx = Cx::new(&[
        "posts",
        "authors",
        "author_addresses",
        "categorizations",
        "categories",
        "comments",
    ])
    .await;
    let tx = cx.tx().await;
    let author = UcAuthor::query().first_or_fail().on(&tx).await.unwrap();
    // `includes(:special_comments).order("comments.tags_count DESC")` references `comments`, so the
    // include is read by a LEFT JOIN.
    let posts = author
        .related(UcAuthor::unique_categorized_posts)
        .eager_load(UcPost::special_comments)
        .order(UcSpecialComment::tags_count.desc());
    let (found, sql) = capture(posts.clone().limit(0).exists().on(&tx)).await;
    check("L422", &sql.statements.len());
    check("L422/0:assert_equal", &found.unwrap());
    let (found, sql) = capture(posts.limit(1).exists().on(&tx)).await;
    check("L423", &sql.statements.len());
    check("L423/0:assert_equal", &found.unwrap());
}

#[tokio::test]
async fn finder__test_exists_should_reference_correct_aliases_while_joining_tables_of_has_many_through_association(
) {
    let cx = Cx::new(&["developers", "comments", "ratings", "posts"]).await;
    let tx = cx.tx().await;
    let david = DevR::find(Id::new(fixtures::developers::DAVID))
        .on(&tx)
        .await
        .unwrap();
    // `includes(comment: :post).where(posts: { id: 1 })` joins `comments` a second time, beside the
    // through join's own `comments`.
    let ratings = david
        .related(DevR::ratings)
        .eager_load(DevRating::comment.eager_load(DevComment::post))
        .filter(DevPost::id.eq(Id::<DevPost>::new(1)));
    let (found, sql) = capture(ratings.limit(1).exists().on(&tx)).await;
    check("L428", &sql.statements.len());
    check("L428/1:refute", &found.unwrap());
}

// ---- include? / member? ----

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_with_offset() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(
        Customer::query()
            .offset(1)
            .order(Customer::name.asc())
            .contains(Id::<Customer>::new(fixtures::customers::MARY))
            .on(&tx),
    )
    .await;
    check(
        "L504",
        &ordered(&found, &sql, "ORDER BY customers.name ASC"),
    );
}

#[tokio::test]
async fn finder__test_member_on_unloaded_relation_with_offset() {
    // `member?` is `include?` in Rails (an alias); loco-orm has the one verb, `contains`, so this
    // body is the same call as `include_on_unloaded_relation_with_offset`.
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(
        Customer::query()
            .offset(1)
            .order(Customer::name.asc())
            .contains(Id::<Customer>::new(fixtures::customers::MARY))
            .on(&tx),
    )
    .await;
    check(
        "L584",
        &ordered(&found, &sql, "ORDER BY customers.name ASC"),
    );
}

/// `Customer.where(name: "David").load` and the fixture read `customers(:x)`: the two statements the
/// block's recording holds. The `include?` / `member?` itself runs on the loaded rows, which is a
/// synchronous call that cannot send a statement (D178). Its answer comes first.
async fn david_load(tx: &Transaction<'_>, other: i64) -> (bool, Sql) {
    let (rows, sql) = Box::pin(capture(async {
        let loaded = Customer::filter(Customer::name.eq("David"))
            .all()
            .on(tx)
            .await?;
        let fixture = Customer::find(Id::<Customer>::new(other)).on(tx).await?;
        Ok::<_, loco_orm::Error>((loaded, fixture))
    }))
    .await;
    let (customers, other) = rows.unwrap();
    (customers.contains(&other), sql)
}

#[tokio::test]
async fn finder__test_include_on_loaded_relation_with_match() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(david_load(&tx, fixtures::customers::DAVID)).await;
    check("L532/0:assert_equal", &found);
    check_sql("L532", &sql);
}

#[tokio::test]
async fn finder__test_include_on_loaded_relation_without_match() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(david_load(&tx, fixtures::customers::MARY)).await;
    check("L541/0:assert_equal", &found);
    check_sql("L541", &sql);
}

#[tokio::test]
async fn finder__test_member_on_loaded_relation_with_match() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(david_load(&tx, fixtures::customers::DAVID)).await;
    check("L603/0:assert_equal", &found);
    check_sql("L603", &sql);
}

#[tokio::test]
async fn finder__test_member_on_loaded_relation_without_match() {
    let cx = Cx::new(CUSTOMERS).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(david_load(&tx, fixtures::customers::MARY)).await;
    check("L612/0:assert_equal", &found);
    check_sql("L612", &sql);
}

/// `cpk_books(:cpk_great_author_first_book)`: the `(author_id, id)` of the fixture row.
const GREAT_AUTHOR_FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);
const CPK_BOOKS: &[&str] = &["cpk_books"];

/// `Cpk::Book.where(title: "The first book").include?(book)` on an unloaded relation: the fixture
/// read, then one `SELECT 1 AS one .. LIMIT` probe whose key is the composite `(author_id, id)`.
async fn composite_probe(key: &str) {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let (found, sql) = Box::pin(capture(async {
        let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK).on(&tx).await?;
        CpkBook::filter(CpkBook::title.eq("The first book"))
            .contains(book.key())
            .on(&tx)
            .await
    }))
    .await;
    // `assert Cpk::Book.where(..).include?(book)` is the block's first assertion; the window's
    // statements (fixture read, then the `SELECT 1 AS one .. LIMIT` probe) are compared as SQL.
    check(&format!("{key}/0:assert"), &found.as_ref().ok().copied());
    check_sql(key, &sql);
}

/// The relation loaded first, then `include?` / `member?` on the rows: the statements are the
/// relation's read and the fixture read (the membership test itself sends nothing, D178).
async fn composite_loaded(key: &str) {
    let cx = Cx::new(CPK_BOOKS).await;
    let tx = cx.tx().await;
    let (rows, sql) = Box::pin(capture(async {
        let books = CpkBook::filter(CpkBook::title.eq("The first book"))
            .all()
            .on(&tx)
            .await?;
        let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK).on(&tx).await?;
        Ok::<_, loco_orm::Error>((books, book))
    }))
    .await;
    let (books, book) = rows.unwrap();
    check(&format!("{key}/0:assert"), &books.contains(&book));
    check_sql(key, &sql);
}

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_with_composite_primary_key() {
    Box::pin(composite_probe("L547")).await;
}

#[tokio::test]
async fn finder__test_include_on_loaded_relation_with_composite_primary_key() {
    Box::pin(composite_loaded("L557")).await;
}

#[tokio::test]
async fn finder__test_member_on_unloaded_relation_with_composite_primary_key() {
    // `member?` is `include?` (an alias); the one verb is `contains`.
    Box::pin(composite_probe("L618")).await;
}

#[tokio::test]
async fn finder__test_member_on_loaded_relation_with_composite_primary_key() {
    Box::pin(composite_loaded("L628")).await;
}

// ---- find with limit / offset, large numbers ----

#[tokio::test]
async fn finder__test_find_with_order_limit_and_offset_matches_unordered_path() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let ids = Developer::query()
        .order(Developer::id.asc())
        .ids()
        .on(&tx)
        .await
        .unwrap();
    check("L675", &ids.len());
    // Rails' `[limit, offset]` pairs; every one runs both paths over the same keys.
    for (limit, offset) in [(3, 2), (4, 7), (3, 9), (5, 9), (2, 11), (3, 15), (11, 0)] {
        let ordered = Developer::query()
            .order(Developer::id.asc())
            .limit(limit)
            .offset(offset)
            .find_many(ids.clone())
            .on(&tx)
            .await
            .map(|rows| rows.iter().map(|d| *d.id.get()).collect::<Vec<_>>());
        check("L685", &ordered);
        let unordered = Developer::query()
            .limit(limit)
            .offset(offset)
            .find_many(ids.clone())
            .on(&tx)
            .await
            .map(|rows| {
                let mut ids = rows.iter().map(|d| *d.id.get()).collect::<Vec<_>>();
                ids.sort_unstable();
                ids
            });
        check("L689", &unordered);
    }
}

#[tokio::test]
async fn finder__test_exists_with_large_number() {
    // Rails' bounds beyond `i64` cannot be bound (the type guarantees them); the in-range
    // comparisons are ported with `i64::MIN` / `i64::MAX` standing at the edges.
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let id = |n: i64| Id::<Topic>::new(n);
    let any = |c: Cond<Topic>| Topic::filter(c);
    check(
        "L373",
        &any(Topic::id.in_list([id(1), id(i64::MAX)]))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L374",
        &any(Topic::id.in_range(id(1)..=id(i64::MAX)))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L375",
        &any(Topic::id.in_range(id(i64::MIN)..=id(i64::MAX)))
            .exists()
            .on(&tx)
            .await,
    );
    // `MAX + 1..MAX + 2` and `MIN - 2..MIN - 1` hold no `i64`: the last and the first one stand for them.
    check(
        "L376",
        &any(Topic::id.in_range(id(i64::MAX)..=id(i64::MAX)))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L377",
        &any(Topic::id.in_range(id(i64::MIN)..=id(i64::MIN)))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L378",
        &any(Topic::id.in_range(id(i64::MAX)..=id(1)))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L379",
        &any(Topic::id.eq(id(1)) | Topic::id.eq(id(i64::MAX)))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L380",
        &any(Topic::id.ne(id(i64::MAX))).exists().on(&tx).await,
    );
    check(
        "L384",
        &any(Topic::id.gt(id(i64::MIN))).exists().on(&tx).await,
    );
    check(
        "L385",
        &any(Topic::id.ge(id(i64::MIN))).exists().on(&tx).await,
    );
    check(
        "L386",
        &any(Topic::id.lt(id(i64::MAX))).exists().on(&tx).await,
    );
    check(
        "L387",
        &any(Topic::id.le(id(i64::MAX))).exists().on(&tx).await,
    );
    check(
        "L389",
        &any(Topic::id.gt(id(i64::MAX)))
            .exists()
            .on(&tx)
            .await
            .map(|found| !found),
    );
    check(
        "L390",
        &any(Topic::id.ge(id(i64::MAX)))
            .exists()
            .on(&tx)
            .await
            .map(|found| !found),
    );
    check(
        "L391",
        &any(Topic::id.lt(id(i64::MIN)))
            .exists()
            .on(&tx)
            .await
            .map(|found| !found),
    );
    check(
        "L392",
        &any(Topic::id.le(id(i64::MIN)))
            .exists()
            .on(&tx)
            .await
            .map(|found| !found),
    );
}

// ---- find_by_sql ----

#[tokio::test]
async fn finder__test_find_with_entire_select_statement() {
    if known_gap(OracleDialect::Sqlite, "raw-query-async") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "raw-query-async") {
        return;
    }
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let sql = "SELECT * FROM topics WHERE author_name = 'Mary'";
    let topics = raw::query::<ReplyTopic>(sql).all().on(&tx).await.unwrap();
    check("L756", &topics.len());
    check("L757", &topics.first().map(|t| t.title.clone()));
    // `async_find_by_sql`: a raw read has no `load_async`, so no promise is started.
    let promise: Option<loco_orm::Loading<'_, Vec<ReplyTopic>>> = None;
    check("L759", &promise.is_some_and(|p| p.is_async()));
    let again = raw::query::<ReplyTopic>(sql).all().on(&tx).await;
    check("L759#1", &again);
}

#[tokio::test]
async fn finder__test_find_with_prepared_select_statement() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let topics = raw::query::<ReplyTopic>(&format!(
        "SELECT * FROM topics WHERE author_name = {}",
        first_bind()
    ))
    .bind("Mary".to_owned())
    .all()
    .on(&tx)
    .await
    .unwrap();
    check("L765", &topics.len());
    check("L766", &topics.first().map(|t| t.title.clone()));
}

#[tokio::test]
async fn finder__test_count_by_sql() {
    if known_gap(OracleDialect::Sqlite, "raw-query-async") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "raw-query-async") {
        return;
    }
    let cx = Cx::new(&["entrants"]).await;
    let tx = cx.tx().await;
    let none = raw::query::<(i64,)>("SELECT COUNT(*) FROM entrants WHERE id > 3")
        .one()
        .on(&tx)
        .await
        .map(|(n,)| n);
    check("L1659", &none);
    let above = |n: i64| {
        raw::query::<(i64,)>(&format!(
            "SELECT COUNT(*) FROM entrants WHERE id > {}",
            first_bind()
        ))
        .bind(n)
        .one()
        .on(&tx)
    };
    check("L1660", &above(2).await.map(|(n,)| n));
    check("L1661", &above(1).await.map(|(n,)| n));
    // `async_count_by_sql`: a raw read has no `load_async`, so no promise is started.
    let promise: Option<loco_orm::Loading<'_, i64>> = None;
    check("L1663", &promise.is_some_and(|p| p.is_async()));
    check("L1663#1", &above(1).await.map(|(n,)| n));
}

// ---- find_by / sole ----

const fn firm(id: i64) -> Id<Company> {
    Id::new(id)
}

#[tokio::test]
async fn finder__test_find_by_association_subquery() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let first_firm = Company::find(firm(fixtures::companies::FIRST_FIRM))
        .on(&tx)
        .await
        .unwrap();
    let in_firm = || {
        Company::filter(Company::type_.eq("Firm"))
            .filter(Company::id.eq(first_firm.id))
            .select(Company::id)
    };
    // `firm.account`, and `Account.find_by(firm: Firm.where(id: firm))`.
    let own = first_firm
        .related(Company::account)
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let by_assoc = Account::query()
        .find_by(Account::firm_id.in_query(in_firm()))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L776", &AsRails(&by_assoc));
    check("L776#0", &AsRails(&own));
    // `Account.find_by(firm_id: Firm.where(id: firm))`: the same subquery over the key column.
    let by_key = Account::query()
        .find_by(Account::firm_id.in_query(in_firm()))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L777", &AsRails(&by_key));
    check("L777#0", &AsRails(&own));
}

#[tokio::test]
async fn finder__test_find_by_and_where_consistency_with_active_record_instance() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let first_firm = Company::find(firm(fixtures::companies::FIRST_FIRM))
        .on(&tx)
        .await
        .unwrap();
    let by_key = Account::filter(Account::firm_id.eq(first_firm.id));
    let taken = by_key.take().on(&tx).await.unwrap().unwrap();
    let found = Account::query()
        .find_by(Account::firm_id.eq(first_firm.id))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L782", &AsRails(&found));
    check("L782#0", &AsRails(&taken));
}

#[tokio::test]
async fn finder__test_find_by_with_alias() {
    // `alias_attribute :available_credit, :credit_limit`: the alias is the same column.
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    let last = Account::find(Id::new(fixtures::accounts::LAST_ACCOUNT))
        .on(&tx)
        .await
        .unwrap();
    let found = Account::query()
        .find_by(Account::credit_limit.eq(last.credit_limit.unwrap()))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L787", &AsRails(&found));
    check("L787#0", &AsRails(&last));
}

#[tokio::test]
async fn finder__test_sole_record_exceeded_record_accessor() {
    if known_gap(OracleDialect::Sqlite, "multiple-rows-relation") {
        return;
    }
    if known_gap(OracleDialect::Postgres, "multiple-rows-relation") {
        return;
    }
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let relation = || Topic::filter(raw::condition("author_name = 'Carl'"));
    let error = relation().sole().on(&tx).await;
    check_err("L835", &error);
    let message = error.as_ref().err().map(ToString::to_string);
    check(
        "L835/2:assert",
        &message.and_then(|text| text.find("Wanted only one Topic")),
    );
    // `error.record`: `Error::MultipleRows` names the model and holds no query.
    let record: Option<Query<Topic>> = match error {
        Err(loco_orm::Error::MultipleRows { model: _ }) => None,
        _ => Some(Topic::query()),
    };
    check(
        "L839",
        &record
            .as_ref()
            .map(|_| serde_json::json!({ "__class": "ActiveRecord::Relation" })),
    );
    let count = match record {
        Some(query) => query.count().on(&tx).await.ok(),
        None => None,
    };
    check("L840", &count);
}

#[tokio::test]
async fn finder__test_sole_on_loaded_relation() {
    // `Topic.where("title = 'The First Topic'").load`, then `topics(:first)`: the block's two
    // statements; `relation.sole` runs on the loaded rows and cannot send one (D178).
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (rows, sql) = Box::pin(capture(async {
        let loaded = Topic::filter(Topic::title.eq("The First Topic"))
            .all()
            .on(&tx)
            .await?;
        let first = Topic::find(Id::<Topic>::new(fixtures::topics::FIRST))
            .on(&tx)
            .await?;
        Ok::<_, loco_orm::Error>((loaded, first))
    }))
    .await;
    let (relation, expected) = rows.unwrap();
    let sole = match relation.as_slice() {
        [one] => Some(one),
        _ => None,
    };
    check_held(
        "L847/0:assert_equal",
        &["assert_equal"],
        sole == Some(&expected),
    );
    check_sql("L847", &sql);
}

#[tokio::test]
async fn finder__test_fourth_have_primary_key_order_by_default() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `expected.touch`: PostgreSQL changes the default order if no order clause is used.
    Topic::find(Id::new(fixtures::topics::FOURTH))
        .on(&tx)
        .await
        .unwrap()
        .touch()
        .on(&tx)
        .await
        .unwrap();
    check("L947", &ReplyTopic::query().fourth().on(&tx).await);
    check("L948", &ReplyTopic::query().limit(5).fourth().on(&tx).await);
    check(
        "L949",
        &ReplyTopic::query().order(()).fourth().on(&tx).await,
    );
}

#[tokio::test]
async fn finder__test_fifth_have_primary_key_order_by_default() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    Topic::find(Id::new(fixtures::topics::FIFTH))
        .on(&tx)
        .await
        .unwrap()
        .touch()
        .on(&tx)
        .await
        .unwrap();
    check("L971", &ReplyTopic::query().fifth().on(&tx).await);
    check("L972", &ReplyTopic::query().limit(5).fifth().on(&tx).await);
    check("L973", &ReplyTopic::query().order(()).fifth().on(&tx).await);
}

#[tokio::test]
async fn finder__test_last_on_loaded_relation_should_not_use_sql() {
    // `Topic.limit(10).load`; `relation.last` and `last(2)` then read the loaded rows (D178).
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(async {
        let rows = Topic::query().limit(10).all().on(&tx).await?;
        let last = rows.last().cloned();
        let last_two = rows[rows.len().saturating_sub(2)..].to_vec();
        Ok::<_, loco_orm::Error>((rows, last, last_two))
    })
    .await;
    // The load is the only statement: reading the last rows sends nothing more.
    check_sql("L1098", &sql);
    let (rows, last, last_two) = rows.unwrap();
    let ids: Vec<_> = rows.iter().map(|t| t.id).collect();
    let two: Vec<_> = last_two.iter().map(|t| t.id).collect();
    if two.len() != 2 || !ids.ends_with(&two) || last.map(|t| t.id) != two.last().copied() {
        panic!("the last rows of {ids:?} read as {two:?}");
    }
}

/// `Class.new(Edge) { self.primary_key = "source_id" }`.
#[model(table_name = "edges")]
pub struct KeyedEdge {
    #[primary_key]
    source_id: i32,
    sink_id: i32,
}

/// `assert_nothing_raised { ordered_edge.all.first }`, and the order its `source_id` key gives: `None` when the
/// read succeeded and the statement orders as Rails does.
fn edge_order(r: &loco_orm::Result<Option<KeyedEdge>>, sql: &Sql, tail: &str) -> Option<String> {
    if let Err(e) = r {
        return Some(e.to_string());
    }
    let want = tail.to_lowercase();
    let hit = sql
        .statements
        .iter()
        .any(|s| s.replace('"', "").to_lowercase().contains(&want));
    (!hit).then(|| format!("no statement matched {tail}"))
}

#[tokio::test]
async fn finder__test_first_with_at_least_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(KeyedEdge::query().first().on(&tx)).await;
    check(
        "L1135",
        &edge_order(&r, &sql, "ORDER BY edges.source_id ASC LIMIT"),
    );
}

#[tokio::test]
async fn finder__test_last_with_at_least_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(KeyedEdge::query().last().on(&tx)).await;
    check(
        "L1190",
        &edge_order(&r, &sql, "ORDER BY edges.source_id DESC LIMIT"),
    );
}

// ---- first / last with limit and offset ----

const fn sti_comments() -> Id<t3::Post> {
    Id::new(fixtures::posts::STI_COMMENTS)
}

/// `post.comments.order(id: :asc)` over the STI post `sti_comments`.
fn sti_comments_of(post: &t3::Post) -> Query<t3::Comment> {
    post.related(t3::Post::comments)
        .order(t3::Comment::id.asc())
}

#[tokio::test]
async fn finder__test_last_on_relation_with_limit_and_offset() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = t3::Post::find(sti_comments()).on(&tx).await.unwrap();
    let comments = || sti_comments_of(&post);
    check("L1224", &comments().limit(2).last().on(&tx).await);
    check("L1225", &comments().limit(2).last_n(2).on(&tx).await);
    check("L1226", &comments().limit(2).last_n(3).on(&tx).await);
    check("L1228", &comments().offset(2).last().on(&tx).await);
    check("L1229", &comments().offset(2).last_n(2).on(&tx).await);
    check("L1230", &comments().offset(2).last_n(3).on(&tx).await);
    let skipped = || sti_comments_of(&post).offset(1);
    check("L1233", &skipped().limit(2).last().on(&tx).await);
    check("L1234", &skipped().limit(2).last_n(2).on(&tx).await);
    check("L1235", &skipped().limit(2).last_n(3).on(&tx).await);
}

#[tokio::test]
async fn finder__test_first_on_relation_with_limit_and_offset() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = t3::Post::find(sti_comments()).on(&tx).await.unwrap();
    let comments = || sti_comments_of(&post);
    check("L1242", &comments().limit(2).first().on(&tx).await);
    check("L1243", &comments().limit(2).first_n(2).on(&tx).await);
    check("L1244", &comments().limit(2).first_n(3).on(&tx).await);
    check("L1246", &comments().offset(2).first().on(&tx).await);
    check("L1247", &comments().offset(2).first_n(2).on(&tx).await);
    check("L1248", &comments().offset(2).first_n(3).on(&tx).await);
    let skipped = || sti_comments_of(&post).offset(1);
    check("L1251", &skipped().limit(2).first().on(&tx).await);
    check("L1252", &skipped().limit(2).first_n(2).on(&tx).await);
    check("L1253", &skipped().limit(2).first_n(3).on(&tx).await);
}

#[tokio::test]
async fn finder__test_first_have_determined_order_by_default() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let mut names = Vec::new();
    for label in [
        fixtures::companies::SECOND_CLIENT,
        fixtures::companies::ANOTHER_CLIENT,
    ] {
        names.push(
            Client::find(Id::new(label))
                .on(&tx)
                .await
                .unwrap()
                .name
                .unwrap(),
        );
    }
    let clients = || Client::filter(Client::name.in_list(names.clone()));
    let whole = |rows: loco_orm::Result<Vec<Client>>| {
        rows.map(|rows| rows.iter().map(|c| AsClass(c).ser()).collect::<Vec<_>>())
    };
    check("L1260", &whole(clients().first_n(2).on(&tx).await));
    check("L1261", &whole(clients().limit(5).first_n(2).on(&tx).await));
    check(
        "L1262",
        &whole(clients().order(()).first_n(2).on(&tx).await),
    );
}

// ---- hash conditions ----

#[tokio::test]
async fn finder__test_find_with_hash_conditions_on_joined_table() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firms = || {
        Company::filter(Company::type_.eq("Firm"))
            .joins(Company::account)
            .filter(Account::credit_limit.eq(50))
    };
    check("L1407", &firms().size().on(&tx).await);
    let first = firms().order(Company::id).first().on(&tx).await.unwrap();
    check("L1408", &first.as_ref().map(AsClass));
}

#[tokio::test]
async fn finder__test_find_with_hash_conditions_on_joined_table_and_with_range() {
    let cx = Cx::new(&["companies", "accounts"]).await;
    let tx = cx.tx().await;
    let firms = || {
        Company::filter(Company::type_.eq("DependentFirm"))
            .filter(Company::name.eq("RailsCore"))
            .joins(Company::account)
            .filter(Account::credit_limit.between(55, 60))
    };
    check("L1413", &firms().size().on(&tx).await);
    let first = firms().order(Company::id).first().on(&tx).await.unwrap();
    check("L1414", &first.as_ref().map(AsClass));
}

#[tokio::test]
async fn finder__test_condition_hash_interpolation() {
    let cx = Cx::new(&["companies", "topics"]).await;
    let tx = cx.tx().await;
    let signals = Company::filter(Company::name.eq("37signals"))
        .order(Company::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    // `assert_kind_of Firm`: the record's class is the one its `type` names.
    check(
        "L1483",
        &signals
            .as_ref()
            .map(|c| serde_json::json!({ "__class": c.type_ })),
    );
    let none = Company::filter(Company::name.eq("37signals!"))
        .order(Company::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1484", &none.as_ref().map(AsClass));
    let topic = Topic::filter(Topic::id.eq(Id::<Topic>::new(1)))
        .order(Topic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1485",
        &topic
            .written_on
            .map(|t| serde_json::json!({ "__class": ruby_class(&t) })),
    );
}

#[tokio::test]
async fn finder__test_hash_condition_find_with_escaped_characters() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let name = "Ain't noth'n like' #stuff";
    Company::new()
        .set(Company::name, name)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Company::filter(Company::name.eq(name))
        .order(Company::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1496", &found.as_ref().map(AsClass));
}

// ---- a local-time bind against the UTC column ----

/// `topic.written_on.getlocal` under `TZ=America/New_York`: the same instant, shown in that zone.
fn local_written_on(topic: &ReplyTopic) -> Attr<ZonedAttr> {
    let zone = TimeZone::named("America/New_York").unwrap();
    let local = TimeWithZone::new(topic.written_on.unwrap().and_utc(), zone);
    Attr(local)
}

/// `topics` with a `written_on` that takes a time in any zone.
#[model(table_name = "topics")]
pub struct ZonedTopic {
    id: Id<ZonedTopic>,
    written_on: Option<Attr<ZonedAttr>>,
}

#[tokio::test]
async fn finder__test_condition_local_time_interpolation_with_default_timezone_utc() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let topic = ReplyTopic::query().first_or_fail().on(&tx).await.unwrap();
    // `Topic.where(["written_on = ?", topic.written_on.getlocal]).first`
    let found = ReplyTopic::filter(raw::condition("written_on = ?").bind(local_written_on(&topic)))
        .first()
        .on(&tx)
        .await;
    check("L1614", &found);
}

#[tokio::test]
async fn finder__test_hash_condition_local_time_interpolation_with_default_timezone_utc() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let topic = ReplyTopic::query().first_or_fail().on(&tx).await.unwrap();
    // `Topic.where(written_on: topic.written_on.getlocal).first`; the whole record is then read by its key.
    let found = ZonedTopic::filter(ZonedTopic::written_on.eq(local_written_on(&topic)))
        .first()
        .on(&tx)
        .await
        .required()
        .unwrap();
    check(
        "L1623",
        &ReplyTopic::find(Id::new(*found.id.get())).on(&tx).await,
    );
}

// A row that was `deferred(fixture-post-taggings-comment)` (unit XN, D3304):
// `Post.tagged_with_comment` is `joins(:taggings).where(taggings: { comment: .. })`.
#[tokio::test]
async fn finder__test_exists_with_polymorphic_relation() {
    use loco_orm::types::cast;
    use loco_orm_conformance::ar::assoc::t3::{Post as TPost, Tagging};
    let cx = Cx::new(&["posts", "taggings", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = TPost::new()
        .set(TPost::title, "Post")
        .set(TPost::body, "default")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(TPost::taggings)
        .create(Tagging::new().set(Tagging::comment, "tagging comment"))
        .on(&tx)
        .await
        .unwrap();
    let relation = || {
        TPost::query()
            .joins(TPost::taggings)
            .filter(Tagging::comment.eq("tagging comment"))
    };
    check(
        "L237",
        &relation()
            .filter(TPost::title.in_list(["Post"]))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L238",
        &relation()
            .filter(TPost::title.like("Post%"))
            .exists()
            .on(&tx)
            .await,
    );
    check("L239", &relation().exists().on(&tx).await);
    check(
        "L240",
        &relation()
            .filter(TPost::id.eq(post.id))
            .exists()
            .on(&tx)
            .await,
    );
    // `exists?(post.id.to_s)`: the text is cast to the key.
    let id = Id::<TPost>::new(cast::integer(&post.id.get().to_string()).unwrap());
    check(
        "L241",
        &relation().filter(TPost::id.eq(id)).exists().on(&tx).await,
    );
    loco_orm_conformance::oracle::unchecked(
        "L243",
        &["assert_equal"],
        "`exists?(false)`: a bool is no condition, so the call does not compile (the probe of \
         `finder__test_exists_returns_false_with_false_arg`)",
    );
}
