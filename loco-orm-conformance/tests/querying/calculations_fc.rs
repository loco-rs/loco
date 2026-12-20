//! `calculations_test.rb`: unit FC (D198) — the composite-key, polymorphic, loaded-relation,
//! enum and `find_by_sql` remainder.

use loco_orm::query::Loaded;
use loco_orm::raw::{self, WithValues};
use loco_orm_conformance::ar::assoc::c3::{ShipPart, Trinket, TrinketLooter};
use loco_orm_conformance::ar::assoc::e3::AsClass;
use loco_orm_conformance::ar::assoc::en::EnCompany;
use loco_orm_conformance::ar::assoc::q6::{CommentsRatings, DevComment, DevPost, DevR, DevRating};
use loco_orm_conformance::ar::assoc::t1::{Minivan, Speedometer};
use loco_orm_conformance::ar::assoc::t2::DependentFirm;
use loco_orm_conformance::ar::assoc::Company;
use loco_orm_conformance::ar::cr::CrBook;
use loco_orm_conformance::ar::fc::{FcCompany, FcContract};
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::grouped;
use loco_orm_conformance::int_enums::enum_name;
use loco_orm_conformance::models::{Book, Club, CpkBook, CpkChapter, Having, Post, T1NeedQuoting};
use loco_orm_conformance::oracle::{rails_skipped, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

/// `fixtures :companies, :accounts, ...` (`calculations_test.rb:32`).
const FIXTURES: &[&str] = &[
    "companies",
    "accounts",
    "authors",
    "author_addresses",
    "topics",
    "speedometers",
    "minivans",
    "books",
    "posts",
    "comments",
    "cpk_books",
    "cpk_orders",
];

/// The dialect's own placeholder for a raw statement's first bind (`?` on SQLite, `$1` on PostgreSQL).
fn first_bind() -> &'static str {
    match OracleDialect::current() {
        OracleDialect::Postgres => "$1",
        OracleDialect::Sqlite => "?",
    }
}

/// The class names the `Client` subclasses store in `companies.type`.
const CLIENT_TYPES: [&str; 4] = [
    "Client",
    "SpecialClient",
    "LargeClient",
    "VerySpecialClient",
];

/// An `AVG` of an integer column as Rails returns it: a `Float` on SQLite, a `BigDecimal` on PostgreSQL.
fn avg_as_rails(avg: Decimal) -> serde_json::Value {
    match OracleDialect::current() {
        OracleDialect::Sqlite => avg
            .to_string()
            .parse::<f64>()
            .map_or(serde_json::Value::Null, |f| f.ser()),
        OracleDialect::Postgres => avg.ser(),
    }
}

/// An `AVG` that loco-orm returns as a double, as Rails returns it for an integer column.
fn avg_f64_as_rails(avg: f64) -> serde_json::Value {
    match OracleDialect::current() {
        OracleDialect::Sqlite => avg.ser(),
        OracleDialect::Postgres => serde_json::json!({ "__decimal": avg.to_string() }),
    }
}

/// A record as Rails prints it when the statement selected one more column: that column is one more
/// attribute of the record (`firm.attributes["avg_credit_limit"]`).
fn with_virtual(
    mut record: serde_json::Value,
    name: &str,
    value: serde_json::Value,
) -> serde_json::Value {
    record["attributes"][name] = value;
    record
}

/// The Ruby class of a loaded record (`first_key.class`).
fn class_of<M: Model>(_: &M) -> serde_json::Value {
    serde_json::json!({ "__class": M::NAME })
}

/// `cpk_books(:cpk_great_author_first_book)`.
const GREAT_AUTHOR_FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);

#[tokio::test]
async fn calculations__test_count_for_a_composite_primary_key_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK)
        .on(&tx)
        .await
        .unwrap();
    // Rails' `where(author_id:, id:)` on a composite model sends `id IN (author_id, id)`;
    // the typed filter names each column once, so only the count is compared.
    let counted = CpkBook::filter(CpkBook::author_id.eq(book.author_id))
        .filter(CpkBook::id.eq(book.id))
        .count()
        .on(&tx)
        .await;
    check("L450", &counted);
}

#[tokio::test]
async fn calculations__test_group_by_count_for_a_composite_primary_key_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK)
        .on(&tx)
        .await
        .unwrap();
    let by_author = || CpkBook::filter(CpkBook::author_id.eq(book.author_id));
    let grouped_count = by_author()
        .group(CpkBook::author_id)
        .select((CpkBook::author_id, count()))
        .all()
        .on(&tx)
        .await;
    // Rails compares the grouped count with `{ book.author_id => count }`; the recorded hash
    // is that value.
    check("L456", &grouped_count.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_count_for_a_composite_primary_key_model_with_includes_and_references() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:chapters).references(:chapters)` is the distinct left join on both key columns.
    let counts = async {
        let all = CpkBook::query().count().on(&tx).await?;
        let joined = CpkBook::query()
            .left_join_on::<CpkChapter, _, _>(
                CpkChapter::author_id.eq(CpkBook::author_id) & CpkChapter::book_id.eq(CpkBook::id),
            )
            .distinct()
            .count()
            .on(&tx)
            .await?;
        Ok::<_, loco_orm::Error>((all, joined))
    }
    .await;
    // `assert_equal Cpk::Book.count, <the joined count>`: both sides are the recorded value.
    let (all, joined) = counts.unwrap();
    check("L460#0", &all);
    check("L460#0", &joined);
}

#[tokio::test]
async fn calculations__test_group_by_a_belongs_to_association_with_a_composite_primary_key_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Book.group(:order).count`: the counts by the composite foreign key, then each
    // key's record (D526).
    let grouped_count = CrBook::query()
        .group_by_relation(CrBook::order)
        .on(&tx)
        .await;
    // L470's hash is keyed by a record with creation timestamps (the oracle skips its value);
    // L466's `assert_predicate .., :any?` is the live check that a group was found.
    check("L466", &grouped_count.as_ref().is_ok_and(|g| !g.is_empty()));
    check("L470", &grouped_count.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_group_by_association_with_non_numeric_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Speedometer::new()
        .set(Speedometer::speedometer_id, "ABC")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Minivan::new()
        .set(Minivan::minivan_id, "OMG")
        .set(Minivan::speedometer_id, "ABC")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Minivan.group(:speedometer).count(:all)`: the counts by foreign key, then each key's record.
    let counts = Minivan::query()
        .group(Minivan::speedometer_id)
        .select((Minivan::speedometer_id, count()))
        .order(Minivan::speedometer_id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (key, n) = counts.first().cloned().unwrap();
    let speedometer = Speedometer::find(key.unwrap()).on(&tx).await.unwrap();
    check("L573", &class_of(&speedometer));
    check("L574", &n);
}

#[tokio::test]
async fn calculations__test_should_sum_scoped_field_with_from() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Organization.clubs` is `from("clubs")`: the same table read through a raw `FROM`.
    let (counts, sql) = Box::pin(capture(async {
        let all = Club::query().count().on(&tx).await?;
        let (via_from,) = raw::query::<(i64,)>("SELECT COUNT(*) FROM clubs")
            .one()
            .on(&tx)
            .await?;
        Ok::<_, loco_orm::Error>((all, via_from))
    }))
    .await;
    let (all, via_from) = counts.unwrap();
    check("L618#0", &all);
    check("L618#0", &via_from);
    check_sql("L618", &sql);
}

#[tokio::test]
async fn calculations__test_ids_for_a_composite_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Cpk::Book.all.map(&:id).sort` is the keys of the rows; `.ids` is the keys alone.
    let (ids, sql) = capture(CpkBook::query().ids().on(&tx)).await;
    let mut keys: Vec<(i32, i32)> = ids.unwrap().into_iter().map(|k| k.0).collect();
    keys.sort_unstable();
    check("L1076", &keys);
    check_sql_tail("L1076", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_for_a_composite_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (plucked, sql) = capture(
        CpkBook::query()
            .select((CpkBook::author_id, CpkBook::id))
            .all()
            .on(&tx),
    )
    .await;
    let mut pairs = plucked.unwrap();
    pairs.sort_unstable();
    check("L1080", &pairs);
    check_sql_tail("L1080", &sql);
}

#[tokio::test]
async fn calculations__test_ids_for_a_composite_primary_key_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK)
        .on(&tx)
        .await
        .unwrap();
    let title = book.title.clone().unwrap();
    let (ids, sql) = capture(CpkBook::filter(CpkBook::title.eq(title)).ids().on(&tx)).await;
    check(
        "L1086",
        &ids.map(|keys| keys.into_iter().map(|k| k.0).collect::<Vec<_>>()),
    );
    check_sql_tail("L1086", &sql);
}

#[tokio::test]
async fn calculations__test_ids_for_a_composite_primary_key_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(GREAT_AUTHOR_FIRST_BOOK)
        .on(&tx)
        .await
        .unwrap();
    let title = book.title.clone().unwrap();
    // `relation.to_a`, then `relation.ids` reads the loaded rows. `loaded?` (L1094) has no
    // counterpart: the handle is the rows (D178); its window holds the load's statement.
    let (loaded, sql) = capture(CpkBook::filter(CpkBook::title.eq(title)).load().on(&tx)).await;
    let keys = loaded
        .unwrap()
        .records()
        .iter()
        .map(|b| (b.author_id, b.id))
        .collect::<Vec<_>>();
    check("L1095", &keys);
    check_sql_tail("L1094", &sql);
}

// ---- polymorphic relations (`ship_part.trinkets`) ---------------------------------------------

/// `part = ShipPart.create!(name: "has trinket"); part.trinkets.create!`.
async fn part_with_trinket(tx: &Transaction<'_>) -> ShipPart {
    let part = ShipPart::new()
        .set(ShipPart::name, "has trinket")
        .create()
        .on(tx)
        .await
        .unwrap();
    Trinket::new()
        .set(Trinket::looter, TrinketLooter::from(part.id))
        .create()
        .on(tx)
        .await
        .unwrap();
    part
}

#[tokio::test]
async fn calculations__test_calculation_with_polymorphic_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    part_with_trinket(&tx).await;
    let joined = || ShipPart::query().joins(ShipPart::trinkets);
    let (sum, sql) = capture(joined().sum(ShipPart::id.raw()).on(&tx)).await;
    check("L1363", &sum);
    check_sql("L1363", &sql);
    // `assert_async_equal`: the same call; its value is the second record (`#1`).
    let asked = joined().sum(ShipPart::id.raw()).on(&tx).await;
    check("L1364#1", &asked);
}

#[tokio::test]
async fn calculations__test_pluck_joined_with_polymorphic_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    part_with_trinket(&tx).await;
    let joined = || {
        ShipPart::query()
            .joins(ShipPart::trinkets)
            .select(ShipPart::id)
    };
    let (ids, sql) = capture(joined().all().on(&tx)).await;
    check("L1383", &ids);
    check_sql("L1383", &sql);
    let asked = joined().all().on(&tx).await;
    check("L1384#1", &asked);
}

#[tokio::test]
async fn calculations__test_grouped_calculation_with_polymorphic_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    part_with_trinket(&tx).await;
    let rows = ShipPart::query()
        .joins(ShipPart::trinkets)
        .group(ShipPart::name)
        .select((ShipPart::name, sum(ShipPart::id.raw())))
        .all()
        .on(&tx)
        .await;
    check("L1480", &rows.map(grouped::map));
}

// ---- loaded relations: `pluck` / `pick` read the rows in hand --------------------------------

/// `Company.order(:id).limit(3).load`: the three rows and the statement that read them.
async fn three_companies(tx: &Transaction<'_>) -> (Loaded<Company>, Sql) {
    let (loaded, sql) = capture(
        Company::query()
            .order(Company::id.asc())
            .limit(3)
            .load()
            .on(tx),
    )
    .await;
    (loaded.unwrap(), sql)
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, sql) = three_companies(&tx).await;
    // The read is the load's one statement; the pluck is the rows' `name` (no statement, D178).
    let names: Vec<_> = companies.records().iter().map(|c| c.name.clone()).collect();
    check("L1390/0:assert_equal", &names);
    check_sql("L1390", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, sql) = three_companies(&tx).await;
    let pairs: Vec<_> = companies
        .records()
        .iter()
        .map(|c| (c.id, c.name.clone()))
        .collect();
    check("L1398/0:assert_equal", &pairs);
    check_sql("L1398", &sql);
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, sql) = three_companies(&tx).await;
    // `pick(:name)` is the first row's `name`.
    let picked = companies.records().first().map(|c| c.name.clone());
    check("L1447/0:assert_equal", &picked.flatten());
    check_sql("L1447", &sql);
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, sql) = three_companies(&tx).await;
    let picked = companies.records().first().map(|c| (c.id, c.name.clone()));
    check("L1455/0:assert_equal", &picked);
    check_sql("L1455", &sql);
}

// ---- plucks, groups and raw statements --------------------------------------------------------

#[tokio::test]
async fn calculations__test_pluck_with_multiple_columns_and_includes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = FcCompany::new()
        .set(FcCompany::name, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    FcContract::new()
        .set(FcContract::company_id, company.id)
        .set(FcContract::developer_id, 7)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `includes(:contracts)` with a pluck of both tables' columns is the left join.
    // `order("companies.id")` is a string fragment, so the statement is not compared.
    let read = async {
        let rows = FcCompany::query()
            .left_joins(FcCompany::contracts)
            .order(FcCompany::id.asc())
            .select((FcCompany::name, FcContract::developer_id))
            .all()
            .on(&tx)
            .await?;
        let total = FcCompany::query().count().on(&tx).await?;
        Ok::<_, loco_orm::Error>((rows, total))
    }
    .await;
    let (rows, total) = read.unwrap();
    check("L1297#0", &total);
    check("L1297#0", &rows.len());
    check("L1298", &rows.first());
    check("L1299", &rows.last());
}

#[tokio::test]
async fn calculations__test_pluck_with_reserved_words() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Having::new()
        .set(Having::where_, "Over There")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (plucked, sql) = capture(Having::query().select(Having::where_).all().on(&tx)).await;
    check("L1305", &plucked);
    check_sql_tail("L1305", &sql);
}

#[tokio::test]
async fn calculations__test_calculation_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `ShipPart.cache { count = ShipPart.count; assert_async_equal count, ShipPart.async_count }`
    let first = tx
        .cached(async |cache| {
            let count = ShipPart::query().count().on(cache).await?;
            let asked = ShipPart::query()
                .count_async()
                .on(cache)
                .await
                .unwrap()
                .wait()
                .await?;
            Ok::<_, loco_orm::Error>((count, asked))
        })
        .await;
    let (count, asked) = first.unwrap();
    // Rails' `async_count` skips the query cache (two `COUNT` statements); a `Cached` handle
    // answers the second read from memory (one), so only the values are compared.
    check("L1370#1", &count);
    check("L1370#1", &asked);
    // `count = ShipPart.async_count; assert_async_equal count.value, ShipPart.async_count`
    let second = tx
        .cached(async |cache| {
            let started = ShipPart::query().count_async().on(cache).await.unwrap();
            let value = started.wait().await?;
            let asked = ShipPart::query()
                .count_async()
                .on(cache)
                .await
                .unwrap()
                .wait()
                .await?;
            Ok::<_, loco_orm::Error>((value, asked))
        })
        .await;
    let (value, asked) = second.unwrap();
    check("L1375#1", &value);
    check("L1375#1", &asked);
}

#[tokio::test]
async fn calculations__test_calculation_grouped_by_association_doesnt_error_when_no_records_have_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let clients = || EnCompany::filter(EnCompany::type_.in_list(CLIENT_TYPES));
    clients()
        .change()
        .set(EnCompany::client_of, None)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    // `Client.group(:firm).count`: every row has no firm, so the one group is `nil`.
    let counts = clients()
        .group(EnCompany::client_of)
        .select((EnCompany::client_of, count()))
        .all()
        .on(&tx)
        .await;
    check("L1485", &counts.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_reference_correct_aliases_while_joining_tables_of_has_many_through_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = DevR::new()
        .set(DevR::name, "developer")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `developer.ratings.includes(comment: :post).where(posts: { id: 1 }).count`: the through join's
    // own `comments`, and `comments_ratings` for the included one.
    let (counted, sql) = capture(
        developer
            .related(DevR::ratings)
            .left_join_alias::<CommentsRatings, _, _>(DevRating::comment)
            .left_join_on::<DevPost, _, _>(
                DevPost::id.eq(CommentsRatings::col(DevComment::post_id)),
            )
            .filter(DevPost::id.eq(Id::<DevPost>::new(1)))
            .count()
            .on(&tx),
    )
    .await;
    check("L1489", &counted);
    check_sql("L1489", &sql);
}

#[tokio::test]
async fn calculations__test_group_by_attribute_with_custom_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `status` is an integer enum; Rails names each group by its label.
    let counts = Book::query()
        .group(Book::status)
        .select((Book::status, count()))
        .all()
        .on(&tx)
        .await;
    check(
        "L1541",
        &counts.map(|rows| grouped::map(named(rows, "status"))),
    );
}

/// The groups of an integer enum column, keyed by the label Rails prints for each stored value.
fn named<V>(rows: Vec<(Option<i32>, V)>, column: &str) -> Vec<(Option<&'static str>, V)> {
    rows.into_iter()
        .map(|(stored, v)| {
            (
                stored.and_then(|n| enum_name("books", column, i64::from(n))),
                v,
            )
        })
        .collect()
}

#[tokio::test]
async fn calculations__test_aggregate_attribute_on_enum_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The aggregates read the stored integers.
    check("L1545", &Book::query().sum(Book::status).on(&tx).await);
    check("L1546", &Book::query().sum(Book::difficulty).on(&tx).await);
    check(
        "L1547",
        &Book::query().minimum(Book::difficulty).on(&tx).await,
    );
    check(
        "L1548",
        &Book::query().maximum(Book::difficulty).on(&tx).await,
    );
    let by_status = || Book::query().group(Book::status);
    let sums = by_status()
        .select((Book::status, sum(Book::status)))
        .all()
        .on(&tx)
        .await;
    check(
        "L1549",
        &sums.map(|rows| grouped::map(named(rows, "status"))),
    );
    let sums = by_status()
        .select((Book::status, sum(Book::difficulty)))
        .all()
        .on(&tx)
        .await;
    check(
        "L1550",
        &sums.map(|rows| grouped::map(named(rows, "status"))),
    );
    let mins = by_status()
        .select((Book::status, min(Book::difficulty)))
        .all()
        .on(&tx)
        .await;
    check(
        "L1551",
        &mins.map(|rows| grouped::map(named(rows, "status"))),
    );
    let maxes = by_status()
        .select((Book::status, max(Book::difficulty)))
        .all()
        .on(&tx)
        .await;
    check(
        "L1552",
        &maxes.map(|rows| grouped::map(named(rows, "status"))),
    );
}

#[tokio::test]
async fn calculations__test_group_by_with_order_by_virtual_count_attribute() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(:count)` on PostgreSQL is the row count of each group.
    let rows = Post::query()
        .group(Post::type_)
        .select((Post::type_, max(Post::legacy_comments_count)))
        .order(count().asc())
        .limit(2)
        .all()
        .on(&tx)
        .await;
    check("L1236", &rows.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_group_alias_is_properly_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `NeedQuoting.group(:name).count` over a table whose name starts with a digit.
    let counts = T1NeedQuoting::query()
        .group(T1NeedQuoting::name)
        .select((T1NeedQuoting::name, count()))
        .all()
        .on(&tx)
        .await;
    check("L1780", &counts.map(grouped::map));
}

// ---- virtual attributes: `find_by_sql` and `select` with an aggregate ------------------------

/// `Account.find_by_sql([sql, rails_core])`: the group's `firm_id` and `avg_credit_limit`.
const AVG_BY_FIRM: &str = "SELECT firm_id, AVG(credit_limit) AS avg_credit_limit \
    FROM accounts WHERE firm_id = ";

#[tokio::test]
async fn calculations__test_select_avg_with_group_by_as_virtual_attribute_with_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(
        raw::query::<(Option<i64>, Decimal)>(&format!(
            "{AVG_BY_FIRM}{} GROUP BY firm_id LIMIT 1",
            first_bind()
        ))
        .bind(fixtures::companies::RAILS_CORE)
        .first()
        .on(&tx),
    )
    .await;
    let (firm_id, avg) = found.unwrap().unwrap();
    // `id` was not selected: a raw row has no such field (L1648).
    check_sql_tail("L1648", &sql);
    let firm = DependentFirm::find(Id::new(firm_id.unwrap()))
        .on(&tx)
        .await
        .unwrap();
    check("L1651", &AsClass(&firm));
    check("L1654", &avg_as_rails(avg));
}

#[tokio::test]
async fn calculations__test_select_avg_with_group_by_as_virtual_attribute_with_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _rails_core = Id::<DependentFirm>::new(fixtures::companies::RAILS_CORE);
    // `select(:firm_id, "AVG(credit_limit) AS avg_credit_limit").where(firm: rails_core).group(:firm_id).take!`
    let row = Account::filter(Account::firm_id.eq(fixtures::companies::RAILS_CORE))
        .group(Account::firm_id)
        .select((Account::firm_id, avg(Account::credit_limit)))
        .one()
        .on(&tx)
        .await
        .unwrap();
    // `id` was not selected: the row has no such field (L1668).
    let firm = DependentFirm::find(Id::new(row.0.unwrap()))
        .on(&tx)
        .await
        .unwrap();
    check("L1671", &AsClass(&firm));
    check("L1674", &row.1.map(avg_f64_as_rails));
}

#[tokio::test]
async fn calculations__test_select_avg_with_joins_and_group_by_as_virtual_attribute_with_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rails_core = fixtures::companies::RAILS_CORE;
    let found = raw::query::<WithValues<DependentFirm, (Decimal,)>>(&format!(
        "SELECT companies.*, AVG(accounts.credit_limit) AS avg_credit_limit \
         FROM companies INNER JOIN accounts ON companies.id = accounts.firm_id \
         WHERE companies.id = {} GROUP BY companies.id LIMIT 1",
        first_bind()
    ))
    .bind(rails_core)
    .first()
    .on(&tx)
    .await
    .unwrap()
    .unwrap();
    let firm = found.model;
    // `assert_equal rails_core, firm` and its `name`.
    let avg = avg_as_rails(found.values.0);
    check(
        "L1692",
        &with_virtual(AsClass(&firm).ser(), "avg_credit_limit", avg.clone()),
    );
    check("L1693", &firm.name);
    check("L1696", &avg);
}

#[tokio::test]
async fn calculations__test_select_avg_with_joins_and_group_by_as_virtual_attribute_with_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rails_core = Id::<DependentFirm>::new(fixtures::companies::RAILS_CORE);
    // `select("companies.*", "AVG(accounts.credit_limit) AS avg_credit_limit").where(id: rails_core)
    // .joins(:account).group(:id).take!`: the firm's key and name, and the aggregate.
    let row = DependentFirm::filter(DependentFirm::id.eq(rails_core))
        .join_on::<Account, _, _>(Account::firm_id.eq(DependentFirm::id.raw()))
        .group(DependentFirm::id)
        .select((
            DependentFirm::id,
            DependentFirm::name,
            avg(Account::credit_limit),
        ))
        .one()
        .on(&tx)
        .await
        .unwrap();
    let firm = DependentFirm::find(row.0).on(&tx).await.unwrap();
    let avg = row.2.map(avg_f64_as_rails);
    let record = AsClass(&firm).ser();
    check(
        "L1710",
        &with_virtual(
            record,
            "avg_credit_limit",
            avg.clone().expect("the group has an average"),
        ),
    );
    check("L1711", &row.1);
    check("L1714", &avg);
}
