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
use loco_orm_conformance::ar::cr::{CrBook, CrOrder};
use loco_orm_conformance::ar::fc::{FcCompany, FcContract};
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::grouped;
use loco_orm_conformance::int_enums::enum_name;
use loco_orm_conformance::models::{
    Book, Club, CpkBook, Having, Organization, Post, T1NeedQuoting,
};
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

/// `Client`: `belongs_to :firm, foreign_key: "client_of"`.
#[model(table_name = "companies")]
#[belongs_to(firm: FirmClient, foreign_key = client_of)]
pub struct FirmClient {
    pub id: Id<FirmClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub client_of: Option<Id<FirmClient>>,
}
loco_orm_conformance::ser_model!(FirmClient);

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

/// `cpk_orders(:cpk_book_order_1)`: `(shop_id, id)`.
const BOOK_ORDER_1: (i32, i64) = (37_647_470, 75_294_940);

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
    let expected = (book.author_id, by_author().count().on(&tx).await.unwrap());
    let grouped_count = by_author().group(CpkBook::author_id).count().on(&tx).await;
    // Rails compares the grouped count with `{ book.author_id => count }`: both sides are the
    // recorded hash.
    check("L456#0", &grouped::map([expected]));
    check("L456#0", &grouped_count.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_count_for_a_composite_primary_key_model_with_includes_and_references() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:chapters).references(:chapters)` is an eager load.
    let all = CrBook::query().count().on(&tx).await;
    let joined = CrBook::query()
        .eager_load(CrBook::chapters)
        .count()
        .on(&tx)
        .await;
    // `assert_equal Cpk::Book.count, <the joined count>`: both sides are the recorded value.
    check("L460#0", &all);
    check("L460#0", &joined);
}

#[tokio::test]
async fn calculations__test_group_by_a_belongs_to_association_with_a_composite_primary_key_model() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let order = CrOrder::find(BOOK_ORDER_1).on(&tx).await.unwrap();
    let books = || {
        CrBook::filter(CrBook::shop_id.eq(order.shop_id) & CrBook::order_id.eq(i64::from(order.id)))
    };
    check("L466", &books().exists().on(&tx).await);
    let result = books()
        .group_by_relation(CrBook::order)
        .on(&tx)
        .await
        .unwrap();
    let count = books().count().on(&tx).await.unwrap();
    // The recorded hash is keyed by a record with creation timestamps, which the oracle does not compare.
    check_held("L470", &["assert_equal"], result == [(Some(order), count)]);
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
    let c = Minivan::query()
        .group_by_relation(Minivan::speedometer)
        .on(&tx)
        .await
        .unwrap();
    let (first_key, count) = c.first().unwrap();
    check("L573", &class_of(first_key.as_ref().unwrap()));
    check("L574", count);
}

#[tokio::test]
async fn calculations__test_should_sum_scoped_field_with_from() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Organization.clubs` is `scope :clubs, -> { from("clubs") }`.
    let (counts, sql) = Box::pin(capture(async {
        let all = Club::query().count().on(&tx).await?;
        let clubs = Organization::query()
            .from_raw("clubs")
            .count()
            .on(&tx)
            .await?;
        Ok::<_, loco_orm::Error>((all, clubs))
    }))
    .await;
    let (all, clubs) = counts.unwrap();
    check("L618#0", &all);
    check("L618#0", &clubs);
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
    let (loaded, sql) = capture(CpkBook::filter(CpkBook::title.eq(title)).load().on(&tx)).await;
    let loaded = loaded.unwrap();
    check_held("L1094", &["assert_predicate"], loaded.loaded());
    check_sql_tail("L1094", &sql);
    let keys: Vec<_> = loaded.ids().into_iter().map(|key| key.0).collect();
    check("L1095", &keys);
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
    let sum = joined().sum(ShipPart::id.raw()).on(&tx).await;
    check("L1363", &sum);
    let promise = joined().sum_async(ShipPart::id.raw()).on(&tx);
    check_async("L1364", promise.await).await;
}

#[tokio::test]
async fn calculations__test_pluck_joined_with_polymorphic_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    part_with_trinket(&tx).await;
    let joined = || ShipPart::query().joins(ShipPart::trinkets);
    let ids = joined().pluck(ShipPart::id).on(&tx).await;
    check("L1383", &ids);
    let promise = joined().select(ShipPart::id).load_async().on(&tx);
    check_async("L1384", promise.await).await;
}

#[tokio::test]
async fn calculations__test_grouped_calculation_with_polymorphic_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    part_with_trinket(&tx).await;
    let sums = ShipPart::query()
        .joins(ShipPart::trinkets)
        .group(ShipPart::name)
        .sum(ShipPart::id.raw())
        .on(&tx)
        .await;
    check("L1480", &sums.map(grouped::map));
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
    let (companies, load) = three_companies(&tx).await;
    let (names, sql) = capture(async { companies.pluck(Company::name) }).await;
    check("L1390/0:assert_equal", &names.unwrap());
    check("L1390", &sql.statements.len());
    check("L1390/3:assert_equal", &sql.statements.len());
    check_sql("L1390", &load);
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, load) = three_companies(&tx).await;
    let (pairs, sql) = capture(async { companies.pluck((Company::id, Company::name)) }).await;
    check("L1398/0:assert_equal", &pairs.unwrap());
    check("L1398", &sql.statements.len());
    check("L1398/3:assert_equal", &sql.statements.len());
    check_sql("L1398", &load);
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, load) = three_companies(&tx).await;
    let (name, sql) = capture(async { companies.pick(Company::name) }).await;
    check("L1447/0:assert_equal", &name.unwrap());
    check("L1447", &sql.statements.len());
    check("L1447/3:assert_equal", &sql.statements.len());
    check_sql("L1447", &load);
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (companies, load) = three_companies(&tx).await;
    let (pair, sql) = capture(async { companies.pick((Company::id, Company::name)) }).await;
    check("L1455/0:assert_equal", &pair.unwrap());
    check("L1455", &sql.statements.len());
    check("L1455/3:assert_equal", &sql.statements.len());
    check_sql("L1455", &load);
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
    // `includes(:contracts)` with a pluck of a column of its table is an eager load.
    let rows = FcCompany::query()
        .order(FcCompany::id)
        .eager_load(FcCompany::contracts)
        .pluck((FcCompany::name, FcContract::developer_id))
        .on(&tx)
        .await
        .unwrap();
    check("L1297#0", &FcCompany::query().count().on(&tx).await);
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
            let started = ShipPart::query().count_async().on(cache).await.unwrap();
            check("L1370#0", &started.is_async());
            let asked = started.wait().await?;
            Ok::<_, loco_orm::Error>((count, asked))
        })
        .await;
    let (count, asked) = first.unwrap();
    check("L1370#1", &count);
    check("L1370#1", &asked);
    // `count = ShipPart.async_count; assert_async_equal count.value, ShipPart.async_count`
    let second = tx
        .cached(async |cache| {
            let started = ShipPart::query().count_async().on(cache).await.unwrap();
            let value = started.wait().await?;
            let started = ShipPart::query().count_async().on(cache).await.unwrap();
            check("L1375#0", &started.is_async());
            let asked = started.wait().await?;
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
    let clients = || FirmClient::filter(FirmClient::type_.in_list(CLIENT_TYPES));
    clients()
        .change()
        .set(FirmClient::client_of, None)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let count = clients().count().on(&tx).await.unwrap();
    check("L1485#0", &grouped::map([(None::<i64>, count)]));
    let counts = clients().group_by_relation(FirmClient::firm).on(&tx).await;
    check("L1485#0", &counts.map(grouped::map));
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
            .eager_load(DevRating::comment.eager_load(DevComment::post))
            // A nested table is named in SQL: the typed conditions reach the tables of this query's own joins.
            .filter(raw::condition("posts.id = ?").bind(1_i64))
            .count()
            .on(&tx),
    )
    .await;
    check("L1489", &counted);
    // The recorded statements hold the clock of the insert, so the aliases are compared here.
    check_held(
        "L1489#0",
        &["assert_nothing_raised"],
        sql.only().contains(
            r#"LEFT OUTER JOIN "comments" AS "comments_ratings" ON "comments_ratings"."id" = "ratings"."comment_id""#,
        ),
    );
}

#[tokio::test]
async fn calculations__test_group_by_attribute_with_custom_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `status` is an integer enum; Rails names each group by its label.
    let counts = Book::query().group(Book::status).count().on(&tx).await;
    check("L1541", &counts.map(|c| grouped::map(named(c, "status"))));
}

/// The groups of an integer enum column, keyed by the label Rails prints for each stored value.
fn named<V>(
    rows: impl IntoIterator<Item = (Option<i32>, V)>,
    column: &str,
) -> Vec<(Option<&'static str>, V)> {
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
    let sums = by_status().sum(Book::status).on(&tx).await;
    check("L1549", &sums.map(|c| grouped::map(named(c, "status"))));
    let sums = by_status().sum(Book::difficulty).on(&tx).await;
    check("L1550", &sums.map(|c| grouped::map(named(c, "status"))));
    let mins = by_status().minimum(Book::difficulty).on(&tx).await;
    check("L1551", &mins.map(|c| grouped::map(named(c, "status"))));
    let maxes = by_status().maximum(Book::difficulty).on(&tx).await;
    check("L1552", &maxes.map(|c| grouped::map(named(c, "status"))));
}

#[tokio::test]
async fn calculations__test_group_by_with_order_by_virtual_count_attribute() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(:count)` on PostgreSQL is the row count of each group.
    let greatest = Post::query()
        .group(Post::type_)
        .order(count())
        .limit(2)
        .maximum(Post::legacy_comments_count)
        .on(&tx)
        .await;
    check("L1236", &greatest.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_group_alias_is_properly_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `NeedQuoting.group(:name).count` over a table whose name starts with a digit.
    let counts = T1NeedQuoting::query()
        .group(T1NeedQuoting::name)
        .count()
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
    let text = format!("{AVG_BY_FIRM}{} GROUP BY firm_id LIMIT 1", first_bind());
    let (found, sql) = capture(
        raw::query::<(Option<i64>, Decimal)>(&text)
            .bind(fixtures::companies::RAILS_CORE)
            .first()
            .on(&tx),
    )
    .await;
    let (firm_id, avg) = found.unwrap().unwrap();
    check_sql_tail("L1648", &sql);
    // `account.id`: it was not selected, and the row read by name has none.
    let rows = raw::select_all(&text).bind(fixtures::companies::RAILS_CORE);
    let row = rows.run().on(&tx).await.unwrap().first().unwrap();
    check("L1648", &row.get("id"));
    let firm = DependentFirm::find(Id::new(firm_id.unwrap()))
        .on(&tx)
        .await
        .unwrap();
    check("L1651", &AsClass(&firm));
    check("L1654", &avg_as_rails(avg));
}

/// `Account`: `belongs_to :firm`, and the virtual attribute the select adds.
#[model(table_name = "accounts")]
pub struct AverageAccount {
    pub id: Id<AverageAccount>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
    #[transient]
    pub avg_credit_limit: Option<f64>,
}

#[tokio::test]
async fn calculations__test_select_avg_with_group_by_as_virtual_attribute_with_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select(:firm_id, "AVG(credit_limit) AS avg_credit_limit").where(firm: rails_core).group(:firm_id).take!`
    let account =
        AverageAccount::filter(AverageAccount::firm_id.eq(fixtures::companies::RAILS_CORE))
            .group_records(AverageAccount::firm_id)
            .select_partial((
                AverageAccount::firm_id,
                avg(AverageAccount::credit_limit).read_as(AverageAccount::avg_credit_limit),
            ))
            .one()
            .on(&tx)
            .await
            .unwrap();
    check("L1668", &account.read(AverageAccount::id));
    let firm_id = account.read(AverageAccount::firm_id).unwrap();
    let firm = DependentFirm::find(Id::new(firm_id)).on(&tx).await.unwrap();
    check("L1671", &AsClass(&firm));
    check(
        "L1674",
        &account
            .read(AverageAccount::avg_credit_limit)
            .map(avg_f64_as_rails),
    );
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

/// `DependentFirm`: `has_one :account, foreign_key: "firm_id"`.
#[model(table_name = "companies")]
#[has_one(account: Account, foreign_key = firm_id)]
pub struct AccountedFirm {
    pub id: Id<AccountedFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    pub description: Option<String>,
    pub status: Option<i32>,
}
loco_orm_conformance::ser_model!(AccountedFirm);

#[tokio::test]
async fn calculations__test_select_avg_with_joins_and_group_by_as_virtual_attribute_with_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rails_core = Id::<AccountedFirm>::new(fixtures::companies::RAILS_CORE);
    // `select("companies.*", "AVG(accounts.credit_limit) AS avg_credit_limit").where(id: rails_core)
    // .joins(:account).group(:id).take!`: the firm with the average beside it.
    let rows = AccountedFirm::filter(AccountedFirm::id.eq(rails_core))
        .joins(AccountedFirm::account)
        .group_records(AccountedFirm::id)
        .limit(1)
        .all_with(avg(Account::credit_limit))
        .on(&tx)
        .await
        .unwrap();
    let [(firm, avg)] = rows.as_slice() else {
        panic!("one firm: {rows:?}");
    };
    let avg = avg.map(avg_f64_as_rails).expect("the group has an average");
    check(
        "L1710",
        &with_virtual(AsClass(firm).ser(), "avg_credit_limit", avg.clone()),
    );
    check("L1711", &firm.name);
    check("L1714", &avg);
}
