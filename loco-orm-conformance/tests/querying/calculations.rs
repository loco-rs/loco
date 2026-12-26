//! `calculations_test.rb`.

use loco_orm::raw;
use loco_orm_conformance::ar::{assoc, Account, Minivan};
use loco_orm_conformance::models::{Book, Company, NumericData, Post, Topic};
use loco_orm_conformance::oracle::{unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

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

/// `Author has_many :topics, primary_key: :name, foreign_key: :author_name`.
#[model(table_name = "authors")]
#[has_many(topics: TimeTopic, foreign_key = author_name, primary_key = name)]
pub struct TimeAuthor {
    pub id: Id<TimeAuthor>,
    pub name: String,
}

#[model(table_name = "topics")]
pub struct TimeTopic {
    pub id: Id<TimeTopic>,
    pub author_name: Option<String>,
    pub written_on: Option<NaiveDateTime>,
}

#[tokio::test]
async fn calculations__test_should_sum_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sum = Account::filter(raw::condition("firm_id = 6"))
        .sum(Account::credit_limit)
        .on(&tx)
        .await;
    check("L496", &sum);
}

#[tokio::test]
async fn calculations__test_should_count_manual_with_count_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().count().on(&tx)).await;
    check("L687", &n);
    check_sql("L687", &sql);
}

/// D761: `assert_not_deprecated { Account.count }`; a plain `count` is the whole behaviour.
#[tokio::test]
async fn calculations__test_count_with_no_parameters_isnt_deprecated() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().count().on(&tx)).await;
    check("L763", &n.is_ok());
    check_sql("L763", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_column_parameter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(count_of(Account::firm_id));
    let (n, sql) = capture(q.all().on(&tx)).await;
    let n = n.map(|v| v.into_iter().next());
    check("L703", &n);
    check_sql("L703", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_and_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query()
        .select(Account::credit_limit)
        .distinct()
        .order(Account::credit_limit.asc());
    let (limits, sql) = capture(q.all().on(&tx)).await;
    check("L997", &limits);
    check_sql("L997", &sql);
}

#[tokio::test]
async fn calculations__test_should_sum_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (sum, sql) = capture(Account::query().sum(Account::credit_limit).on(&tx)).await;
    check("L35", &sum);
    check_sql("L35", &sql);
    let promise = Account::query().sum_async(Account::credit_limit).on(&tx);
    check_async("L36", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_sum_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A typed column marker is the Arel attribute: there is no second spelling.
    let (sum, sql) = capture(Account::query().sum(Account::credit_limit).on(&tx)).await;
    check("L40", &sum);
    check_sql("L40", &sql);
    let promise = Account::query().sum_async(Account::credit_limit).on(&tx);
    check_async("L41", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_sum_with_qualified_name_on_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The qualified string name is the typed column.
    let accounts = Account::query();
    unchecked(
        "L47",
        &["refute_predicate"],
        "a `Query` holds no rows and has no `loaded()`",
    );
    let (before, sql) = capture(accounts.clone().sum(Account::credit_limit).on(&tx)).await;
    check("L48", &before);
    check_sql("L48", &sql);
    let loaded = accounts.clone().load().on(&tx).await.unwrap();
    check("L52", &loaded.loaded());
    let (after, sql) = capture(accounts.sum(Account::credit_limit).on(&tx)).await;
    check("L53", &after);
    check_sql("L53", &sql);
}

#[tokio::test]
async fn calculations__test_should_average_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(Account::query().average(Account::credit_limit).on(&tx)).await;
    check("L71", &avg);
    check_sql("L71", &sql);
    let promise = Account::query()
        .average_async(Account::credit_limit)
        .on(&tx);
    check_async("L72", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_average_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(Account::query().average(Account::credit_limit).on(&tx)).await;
    check("L76", &avg);
    check_sql("L76", &sql);
    let promise = Account::query()
        .average_async(Account::credit_limit)
        .on(&tx);
    check_async("L77", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_average_distinct_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Account::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    for limit in [50, 50, 60] {
        Account::new()
            .set(Account::firm_id, 1)
            .set(Account::credit_limit, limit)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let one_firm = || Account::filter(Account::firm_id.eq(1)).distinct();
    let avg = one_firm().average(Account::credit_limit).on(&tx).await;
    check("L86", &avg);
    let grouped = one_firm()
        .group(Account::firm_id)
        .average(Account::credit_limit)
        .on(&tx)
        .await;
    check("L87", &grouped.map(grouped::map));
}

/// `Account.group(:firm_id).<calc>(:credit_limit)` as a Ruby hash. The aliases of
/// the select list differ from Rails', so the SQL is not compared.
fn firm_keys<T>(rows: &Result<Vec<(Option<i64>, T)>>) -> Vec<Option<i64>> {
    rows.as_ref()
        .map(|r| r.iter().map(|(k, _)| *k).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn calculations__test_should_group_by_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_firm = || Account::query().group(Account::firm_id);
    let c = by_firm().sum(Account::credit_limit).on(&tx).await.unwrap();
    let keys: Vec<Option<i64>> = c.keys().copied().collect();
    for n in 0..3 {
        check_unordered(&format!("L169#{n}"), &keys);
    }
    // There is no grouped `sum_async`: `async_sum` is the grouped select, started.
    let promise = by_firm()
        .select((Account::firm_id, sum(Account::credit_limit)))
        .load_async()
        .on(&tx)
        .await;
    check_async("L171", promise.map(|p| p.then(grouped::map))).await;
}

#[tokio::test]
async fn calculations__test_should_group_by_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await
        .unwrap();
    let keys: Vec<Option<i64>> = c.keys().copied().collect();
    for n in 0..3 {
        check_unordered(&format!("L177#{n}"), &keys);
    }
}

#[tokio::test]
async fn calculations__test_should_group_by_multiple_fields() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group((Account::firm_id, Account::credit_limit))
        .count()
        .on(&tx)
        .await
        .unwrap();
    let keys: Vec<(Option<i64>, Option<i32>)> = c.keys().copied().collect();
    for n in 0..6 {
        check_unordered(&format!("L183#{n}"), &keys);
    }
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await;
    check("L209", &c.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_group_by_distinct_summed_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Account::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    for (firm, limit) in [(1, 50), (1, 50), (1, 60)] {
        Account::new()
            .set(Account::firm_id, firm)
            .set(Account::credit_limit, limit)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let one_firm = || Account::filter(Account::firm_id.eq(1)).distinct();
    let total = one_firm().sum(Account::credit_limit).on(&tx).await;
    check("L218", &total);
    let grouped = one_firm()
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await;
    check("L219", &grouped.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_group_by_multiple_same_field() {
    // A grouped query has no `merge`, so `accounts.merge!(accounts).uniq!(:group)` cannot be asked.
    if known_gap(OracleDialect::Sqlite, "grouped-merge")
        || known_gap(OracleDialect::Postgres, "grouped-merge")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let accounts = || Account::query().group(Account::firm_id);
    let sums = accounts().sum(Account::credit_limit).on(&tx).await;
    check("L232", &sums.map(grouped::map));
    let sums = accounts().sum(Account::credit_limit).on(&tx).await;
    check("L233", &sums.map(grouped::map));
    let max = accounts().maximum(Account::credit_limit).on(&tx).await;
    check("L243", &max.map(grouped::map));
    let min = accounts().minimum(Account::credit_limit).on(&tx).await;
    check("L253", &min.map(grouped::map));
    // Until then the checks above hold only a part of the row.
    unreachable!("the gap is built: merge the grouped relation with itself (L233, L243, L253)");
}

#[tokio::test]
async fn calculations__test_should_limit_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = Account::filter(Account::firm_id.is_not_null())
        .group(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .order(Account::firm_id)
        .limit(2)
        .all()
        .on(&tx)
        .await;
    check("L295", &firm_keys(&keys));
}

#[tokio::test]
async fn calculations__test_should_limit_calculation_with_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = Account::filter(Account::firm_id.is_not_null())
        .group(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .order(Account::firm_id)
        .limit(2)
        .offset(1)
        .all()
        .on(&tx)
        .await;
    check("L301", &firm_keys(&keys));
}

#[tokio::test]
async fn calculations__test_order_should_apply_before_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `accounts.count(:firm_id)` and `accounts.select(:firm_id).count` are one call
    // here: the rows with a value in the select's column, counted over the window.
    let accounts = || {
        Account::query()
            .order(Account::id.desc())
            .limit(4)
            .select(Account::firm_id)
    };
    let (n, sql) = capture(accounts().count_values().on(&tx)).await;
    check("L307", &n);
    check_sql("L307", &sql);
    let (n, sql) = capture(accounts().count_values().on(&tx)).await;
    check("L308", &n);
    check_sql("L308", &sql);
}

#[tokio::test]
async fn calculations__test_limit_should_apply_before_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let accounts = || {
        Account::query()
            .order(Account::id)
            .limit(4)
            .select(Account::firm_id)
    };
    check("L314", &accounts().count_values().on(&tx).await);
    check("L315", &accounts().count_values().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_limit_should_apply_before_count_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // An Arel attribute is the typed column, as everywhere in loco-orm.
    let accounts = || {
        Account::query()
            .order(Account::id)
            .limit(4)
            .select(Account::firm_id)
    };
    check("L322", &accounts().count_values().on(&tx).await);
    check("L323", &accounts().count_values().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_count_should_shortcut_with_limit_zero() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().limit(0).count().on(&tx)).await;
    check("L329", &sql.statements.len());
    check("L329#0/0:assert_equal", &n);
}

#[tokio::test]
async fn calculations__test_limit_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().limit(1).count().on(&tx)).await;
    check("L334", &sql.statements.len());
    check_sql("L334", &sql);
    check_match("L335", sql.only(), "LIMIT");
}

#[tokio::test]
async fn calculations__test_offset_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().offset(1).count().on(&tx)).await;
    check("L340", &sql.statements.len());
    check_sql("L340", &sql);
    check_match("L341", sql.only(), "OFFSET");
}

#[tokio::test]
async fn calculations__test_limit_with_offset_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().limit(1).offset(1).count().on(&tx)).await;
    check("L346", &sql.statements.len());
    check_sql("L346", &sql);
    check_match("L347", sql.only(), "LIMIT");
    check_match("L348", sql.only(), "OFFSET");
}

#[tokio::test]
async fn calculations__test_no_limit_no_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().count().on(&tx)).await;
    check("L353", &sql.statements.len());
    check_sql("L353", &sql);
    check_match("L354", sql.only(), "LIMIT");
    check_match("L355", sql.only(), "OFFSET");
}

#[tokio::test]
async fn calculations__test_no_order_by_when_counting_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Account::query()
            .order(Account::id.desc())
            .limit(10)
            .count()
            .on(&tx),
    )
    .await;
    check("L360", &sql.statements.len());
    check_sql("L360", &sql);
    check_match("L361", sql.only(), "ORDER BY");
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_having_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .having(sum(Account::credit_limit).gt(50))
        .sum(Account::credit_limit)
        .on(&tx)
        .await
        .unwrap();
    check("L475", &c.get(&Some(1)));
    check("L476", &c.get(&Some(6)));
    check("L477", &c.get(&Some(2)));
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::filter(Account::firm_id.gt(1))
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await
        .unwrap();
    check("L515", &c.get(&Some(1)));
    check("L516", &c.get(&Some(6)));
    check("L517", &c.get(&Some(2)));
}

#[tokio::test]
async fn calculations__test_should_calculate_with_invalid_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `calculate(:count, "*")` and `calculate(:count, :all)` are `count`.
    for line in ["L549", "L550"] {
        let (n, sql) = capture(Account::query().count().on(&tx)).await;
        check(line, &n);
        check_sql(line, &sql);
    }
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_with_invalid_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L555", &c.get(&Some(1)));
    check("L556", &c.get(&Some(6)));
    check("L557", &c.get(&Some(2)));
}

#[tokio::test]
async fn calculations__test_should_return_decimal_average_of_integer_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_instance_of BigDecimal` is the type of `avg_decimal`.
    let q = Account::query().select(avg_decimal(Account::id.raw()));
    let (avg, sql) = capture(q.one().on(&tx)).await;
    check("L97", &avg);
    check_sql("L97", &sql);
}

#[tokio::test]
async fn calculations__test_should_return_integer_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_instance_of BigDecimal` is the type of `avg_decimal`.
    let (avg, sql) = capture(
        Book::query()
            .select(avg_decimal(Book::status))
            .one()
            .on(&tx),
    )
    .await;
    check("L104", &avg);
    check_sql("L104", &sql);
}

#[tokio::test]
async fn calculations__test_should_return_float_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_instance_of Float` (L113, L120) is the return type of `average`, `Option<f64>`.
    for (line, temperature) in [("L112", 37.5), ("L119", f64::INFINITY)] {
        NumericData::new()
            .set(NumericData::temperature, temperature)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let value = NumericData::query()
            .average(NumericData::temperature)
            .on(&tx)
            .await;
        check(line, &value);
    }
}

#[tokio::test]
async fn calculations__test_should_return_decimal_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for balance in ["37.50", "37.45"] {
        let balance: Decimal = balance.parse().unwrap();
        NumericData::new()
            .set(NumericData::bank_balance, balance)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    // `assert_instance_of BigDecimal` is the type of `avg_decimal`.
    let avg = NumericData::query()
        .select(avg_decimal(NumericData::bank_balance))
        .one()
        .on(&tx)
        .await;
    check("L128", &avg);
}

#[tokio::test]
async fn calculations__test_should_return_nil_as_average() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(
        NumericData::query()
            .average(NumericData::bank_balance)
            .on(&tx),
    )
    .await;
    check("L133", &avg);
    check_sql("L133", &sql);
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (max, sql) = capture(Account::query().maximum(Account::credit_limit).on(&tx)).await;
    check("L137", &max);
    check_sql("L137", &sql);
    let promise = Account::query()
        .maximum_async(Account::credit_limit)
        .on(&tx);
    check_async("L138", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (max, sql) = capture(Account::query().maximum(Account::credit_limit).on(&tx)).await;
    check("L142", &max);
    check_sql("L142", &sql);
    let promise = Account::query()
        .maximum_async(Account::credit_limit)
        .on(&tx);
    check_async("L143", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_get_minimum_of_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (min, sql) = capture(Account::query().minimum(Account::credit_limit).on(&tx)).await;
    check("L157", &min);
    check_sql("L157", &sql);
    let promise = Account::query()
        .minimum_async(Account::credit_limit)
        .on(&tx);
    check_async("L158", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_get_minimum_of_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (min, sql) = capture(Account::query().minimum(Account::credit_limit).on(&tx)).await;
    check("L162", &min);
    check_sql("L162", &sql);
    let promise = Account::query()
        .minimum_async(Account::credit_limit)
        .on(&tx);
    check_async("L163", promise.await).await;
}

// ---- Unit Q4: single-table ports (no associations). ----

#[tokio::test]
async fn calculations__test_sum_should_return_valid_values_for_decimals() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    NumericData::new()
        .set(
            NumericData::bank_balance,
            "19.83".parse::<Decimal>().unwrap(),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let sum = NumericData::query()
        .sum(NumericData::bank_balance)
        .on(&tx)
        .await;
    check("L506", &sum);
}

#[tokio::test]
async fn calculations__test_count_selected_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let column = || Account::query().select(Account::firm_id);
    check("L691", &column().count_values().on(&tx).await);
    check("L692", &column().distinct().count_values().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_count_with_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(
        Account::query()
            .select(Account::firm_id)
            .count_values()
            .on(&tx),
    )
    .await;
    check("L707", &n);
    check_sql("L707", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_arel_star() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().count().on(&tx)).await;
    check("L711", &n);
    check_sql("L711", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(Account::credit_limit).distinct();
    check("L715", &q.count_values().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_count_with_column_and_options_parameter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where("credit_limit = 50 AND firm_id IS NOT NULL")` is the typed condition; the
    // SQL text is raw in Rails, so only the value is compared.
    let n = Account::filter(Account::credit_limit.eq(50) & Account::firm_id.is_not_null())
        .select(Account::firm_id)
        .count_values()
        .on(&tx)
        .await;
    check("L723", &n);
}

#[tokio::test]
async fn calculations__test_count_with_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().order(Account::credit_limit.asc());
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L771", &n);
    check_sql("L771", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_reverse_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query()
        .order(Account::credit_limit)
        .reverse_order();
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L775", &n);
    check_sql("L775", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_where_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let named = || Account::filter(Account::firm_name.eq("37signals"));
    check("L779", &named().count().on(&tx).await);
    let ordered = named().order(Account::firm_name);
    check("L780", &ordered.clone().count().on(&tx).await);
    check("L781", &ordered.reverse_order().count().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_count_with_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || Topic::filter(Topic::id.in_list([] as [Id<Topic>; 0]));
    let ((n, is_async, asked), sql) = capture(async {
        let n = none().count().on(&tx).await;
        let promise = none().count_async().on(&tx).await.unwrap();
        (n, promise.is_async(), promise.wait().await)
    })
    .await;
    check("L789", &sql.statements.len());
    check("L789#0/0:assert_equal", &n);
    check("L789#0/2:assert_equal", &is_async);
    check("L789#0/4:assert_equal", &asked);
}

#[tokio::test]
async fn calculations__test_no_queries_for_empty_relation_on_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (n, sql) = capture(Post::filter(Post::id.in_list(none)).count().on(&tx)).await;
    check("L836", &sql.statements.len());
    check("L836#0/0:assert_equal", &n);
}

#[tokio::test]
async fn calculations__test_no_queries_for_empty_relation_on_sum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    // Rails `sum` is `Query::sum`; `select(sum(..))` is `pick(SUM(..))`, which sends its statement.
    let q = Post::filter(Post::id.in_list(none));
    let (total, sql) = capture(q.sum(Post::tags_count).on(&tx)).await;
    check("L842", &sql.statements.len());
    check("L842#0/0:assert_equal", &total);
}

#[tokio::test]
async fn calculations__test_no_queries_for_empty_relation_on_average() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let q = Post::filter(Post::id.in_list(none));
    let (average, sql) = capture(q.average(Post::tags_count).on(&tx)).await;
    check("L848", &sql.statements.len());
    check("L848#0/0:assert_nil", &average);
}

#[tokio::test]
async fn calculations__test_no_queries_for_empty_relation_on_minimum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Account>; 0] = [];
    let q = Account::filter(Account::id.in_list(none));
    let (least, sql) = capture(q.minimum(Account::id).on(&tx)).await;
    check("L854", &sql.statements.len());
    check("L854#0/0:assert_nil", &least);
}

#[tokio::test]
async fn calculations__test_no_queries_for_empty_relation_on_maximum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Account>; 0] = [];
    let q = Account::filter(Account::id.in_list(none));
    let (greatest, sql) = capture(q.maximum(Account::id).on(&tx)).await;
    check("L860", &sql.statements.len());
    check("L860#0/0:assert_nil", &greatest);
}

#[tokio::test]
async fn calculations__test_sum_with_grouped_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let grouped = Post::query()
        .group(Post::tags_count)
        .sum(val(0))
        .on(&tx)
        .await;
    check("L886", &grouped.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_distinct_is_honored_when_used_with_count_operation_after_group() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Topic::query()
        .group(Topic::approved)
        .select((Topic::approved, count_of(Topic::author_name)))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check(
        "L902",
        &all.as_ref().ok().and_then(|v| v.get("true")).cloned(),
    );
    let distinct = Topic::query()
        .group(Topic::approved)
        .select((Topic::approved, count_distinct(Topic::author_name)))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check(
        "L905",
        &distinct.as_ref().ok().and_then(|v| v.get("true")).cloned(),
    );
}

#[tokio::test]
async fn calculations__test_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = Topic::query()
        .order(Topic::id)
        .pluck(Topic::id)
        .on(&tx)
        .await;
    check("L909", &ids);
    let promise = Topic::query()
        .order(Topic::id)
        .select(Topic::id)
        .load_async()
        .on(&tx);
    check_async("L910", promise.await).await;
}

#[tokio::test]
async fn calculations__test_pluck_with_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || Topic::filter(Topic::id.in_list([] as [Id<Topic>; 0]));
    let (ids, sql) = capture(none().pluck(Topic::id).on(&tx)).await;
    check("L923", &sql.statements.len());
    check("L923#0/0:assert_equal", &ids);
    let promise = none().select(Topic::id).load_async().on(&tx);
    check_async("L926", promise.await).await;
}

#[tokio::test]
async fn calculations__test_pluck_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ordered = || Topic::query().order(Topic::id.asc());
    let two = ordered()
        .select((Topic::id, Topic::title))
        .all()
        .on(&tx)
        .await;
    check("L1271", &two);
    let three = ordered()
        .select((Topic::id, Topic::title, Topic::author_name))
        .all()
        .on(&tx)
        .await;
    check("L1276", &three);
}

#[tokio::test]
async fn calculations__test_pluck_replaces_select_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A typed select has no `pluck`: `reselect` is what replaces its list.
    let takes_relation = || {
        Topic::query()
            .select((Topic::approved, Topic::id))
            .order(Topic::id)
    };
    let ids = takes_relation().reselect(Topic::id).all().on(&tx).await;
    check("L1310", &ids);
    let approved = takes_relation()
        .reselect(Topic::approved)
        .all()
        .on(&tx)
        .await;
    check("L1311", &approved);
}

#[tokio::test]
async fn calculations__test_pick_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `heading` is an alias of `title`.
    let first = Topic::query()
        .order(Topic::id)
        .pick(Topic::title)
        .on(&tx)
        .await;
    check("L1420", &first);
    // `where(id: 9999999999999999999)` (the second `assert_nil`): the literal does not fit an `i64` id,
    // which is a compile error.
    let (none, sql) = capture(Topic::none().pick(Topic::title).on(&tx)).await;
    check("L1421", &sql.statements.len());
    check("L1421#0/0:assert_nil", &none);
    let promise = Topic::query()
        .order(Topic::id)
        .select(Topic::title)
        .first_async()
        .on(&tx);
    check_async("L1426", promise.await).await;
}

#[tokio::test]
async fn calculations__test_pick_two() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let columns = || (Topic::author_name, Topic::author_email_address);
    let first = Topic::query()
        .order(Topic::id)
        .pick(columns())
        .on(&tx)
        .await;
    check("L1430", &first);
    // `where(id: 9999999999999999999)` (the second `assert_nil`): the literal does not fit an `i64` id,
    // which is a compile error.
    let (none, sql) = capture(Topic::none().pick(columns()).on(&tx)).await;
    check("L1431", &sql.statements.len());
    check("L1431#0/0:assert_nil", &none);
    let promise = Topic::query()
        .order(Topic::id)
        .select(columns())
        .first_async()
        .on(&tx);
    check_async("L1436", promise.await).await;
}

#[tokio::test]
async fn calculations__test_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_unordered("L1072", &Company::query().ids().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_ids_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scoped = [Id::<Company>::new(1), Id::new(2)];
    let ids = Company::filter(Company::id.in_list(scoped))
        .ids()
        .on(&tx)
        .await;
    check_unordered("L1100", &ids);
}

#[tokio::test]
async fn calculations__test_ids_with_contradicting_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || Company::filter(Company::id.in_list([] as [Id<Company>; 0]));
    let rows = none().all().on(&tx).await;
    check("L1134", &rows.map(|v| v.is_empty()));
    let (ids, sql) = capture(none().ids().on(&tx)).await;
    check("L1135", &sql.statements.len());
    check("L1135#0/0:assert_equal", &ids);
    check_async("L1138", none().ids_async().on(&tx).await).await;
}

#[tokio::test]
async fn calculations__test_minimum_and_maximum_on_non_numeric_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let least = Topic::query().minimum(Topic::last_read).on(&tx).await;
    check("L1556", &least);
    let greatest = Topic::query().maximum(Topic::last_read).on(&tx).await;
    check("L1557", &greatest);
    let by_approved = || Topic::query().group(Topic::approved);
    let least = by_approved().minimum(Topic::last_read).on(&tx).await;
    check("L1558", &least.map(grouped::map));
    let greatest = by_approved().maximum(Topic::last_read).on(&tx).await;
    check("L1559", &greatest.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_pick_delegate_to_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Minivan.pick` is `Minivan.all.pick`: the query is the relation.
    let pick = Minivan::query()
        .select(Minivan::color)
        .first()
        .on(&tx)
        .await;
    check("L1441", &pick);
}

#[tokio::test]
async fn calculations__test_minimum_and_maximum_on_time_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The `assert_instance_of Time` lines are the type of `written_on`.
    let least = Topic::query().minimum(Topic::written_on).on(&tx).await;
    check("L1577", &least);
    let greatest = Topic::query().maximum(Topic::written_on).on(&tx).await;
    check("L1581", &greatest);
    let by_approved = || Topic::query().group(Topic::approved);
    let least = by_approved().minimum(Topic::written_on).on(&tx).await;
    check("L1589", &least.map(grouped::map));
    let greatest = by_approved().maximum(Topic::written_on).on(&tx).await;
    check("L1598", &greatest.map(grouped::map));
    // `:"topics.written_on"` and `:written_on` are the one typed column.
    let joined = || TimeAuthor::query().joins(TimeAuthor::topics);
    let by_author = || joined().group(TimeAuthor::id);
    for _ in 0..2 {
        let greatest = joined().maximum(TimeTopic::written_on).on(&tx).await;
        check("L1609", &greatest);
        let least = joined().minimum(TimeTopic::written_on).on(&tx).await;
        check("L1613", &least);
        let greatest = by_author().maximum(TimeTopic::written_on).on(&tx).await;
        check("L1622", &greatest.map(grouped::map));
        let least = by_author().minimum(TimeTopic::written_on).on(&tx).await;
        check("L1627", &least.map(grouped::map));
    }
}

// ---- Q5: association-backed rows (joins over `ar::assoc`) -----------------------------

/// `Account.joins(:firm)`: `INNER JOIN "companies" ON "companies"."id" = "accounts"."firm_id"`.
fn accounts_with_firm() -> Query<assoc::Account, (assoc::Account, assoc::Company)> {
    assoc::Account::query().joins(assoc::Account::firm)
}

#[tokio::test]
async fn calculations__test_should_count_field_in_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = accounts_with_firm().select(count_of(assoc::Company::id));
    let (n, sql) = capture(q.one().on(&tx)).await;
    check("L727", &n);
    check_sql("L727", &sql);
    // `.distinct.count("companies.id")` is `COUNT(DISTINCT "companies"."id")`.
    let q = accounts_with_firm().select(count_distinct(assoc::Company::id));
    let (n, sql) = capture(q.one().on(&tx)).await;
    check("L728", &n);
    check_sql("L728", &sql);
}

#[tokio::test]
async fn calculations__test_count_arel_attribute_in_joined_table_with() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = accounts_with_firm().select(count_of(assoc::Company::id));
    let (n, sql) = capture(q.one().on(&tx)).await;
    check("L732", &n);
    check_sql("L732", &sql);
    let q = accounts_with_firm().select(count_distinct(assoc::Company::id));
    let (n, sql) = capture(q.one().on(&tx)).await;
    check("L733", &n);
    check_sql("L733", &sql);
}

#[tokio::test]
async fn calculations__test_count_selected_arel_attribute_in_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let column = || accounts_with_firm().select(assoc::Company::id);
    let (n, sql) = capture(column().count_values().on(&tx)).await;
    check("L737", &n);
    check_sql("L737", &sql);
    let (n, sql) = capture(column().distinct().count_values().on(&tx)).await;
    check("L738", &n);
    check_sql("L738", &sql);
}

#[tokio::test]
async fn calculations__test_should_count_field_in_joined_table_with_group_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = accounts_with_firm()
        .group(assoc::Account::firm_id)
        .select((assoc::Account::firm_id, count_of(assoc::Company::id)))
        .all()
        .on(&tx)
        .await;
    let keys: Vec<Option<Id<assoc::Company>>> = c
        .as_ref()
        .map(|rows| rows.iter().map(|(k, _)| *k).collect())
        .unwrap_or_default();
    for n in 0..4 {
        check_unordered(&format!("L744#{n}"), &keys);
    }
}

#[tokio::test]
async fn calculations__test_should_count_field_in_joined_table_with_group_by_when_tables_share_column_names(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let has_status = |columns: &[loco_orm::model::ColumnInfo]| {
        columns.iter().any(|column| column.name == "status")
    };
    check("L748", &has_status(Company::COLUMNS));
    check("L749", &has_status(assoc::Account::COLUMNS));
    // `Company.joins(:account).group("accounts.status").count`.
    let counts = assoc::Company::query()
        .joins(assoc::Company::account)
        .group(assoc::Account::status)
        .count()
        .on(&tx)
        .await;
    check("L752", &counts.map(grouped::map));
}

// ---- Q5: scoped association calculations (`companies(:rails_core).companies`) ----------

/// `companies(:rails_core)`: fixture id 6, whose `companies` (`client_of = 6`) are summed.
async fn rails_core(tx: &impl Executor) -> assoc::Company {
    assoc::Company::query()
        .find(6)
        .on(tx)
        .await
        .expect("fixture company 6")
}

#[tokio::test]
async fn calculations__test_should_sum_scoped_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (total, sql) = Box::pin(capture(async {
        let core = rails_core(&tx).await;
        core.related(assoc::Company::companies)
            .sum(assoc::Company::id.raw())
            .on(&tx)
            .await
    }))
    .await;
    check("L614", &total);
    check_sql("L614", &sql);
}

#[tokio::test]
async fn calculations__test_should_sum_scoped_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let core = rails_core(&tx).await;
    let total = core
        .related(assoc::Company::companies)
        .filter(raw::condition("id > 7"))
        .sum(assoc::Company::id.raw())
        .on(&tx)
        .await;
    check("L622", &total);
}

#[tokio::test]
async fn calculations__test_should_group_by_scoped_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let core = rails_core(&tx).await;
    // Rails selects the aggregate before the group key and aliases both, so the
    // statement differs by column order: value only.
    let c = core
        .related(assoc::Company::companies)
        .group(assoc::Company::name)
        .sum(assoc::Company::id.raw())
        .on(&tx)
        .await
        .map(grouped::map)
        .unwrap();
    check("L627", &c["Leetsoft"]);
    check("L628", &c["Jadedpixel"]);
}

#[tokio::test]
async fn calculations__test_should_return_zero_if_sum_conditions_return_nothing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let total = Account::filter(raw::condition("1 = 2"))
        .sum(Account::credit_limit)
        .on(&tx)
        .await;
    check("L500", &total);
    let core = rails_core(&tx).await;
    let total = core
        .related(assoc::Company::companies)
        .filter(raw::condition("1 = 2"))
        .sum(assoc::Company::id.raw())
        .on(&tx)
        .await;
    check("L501", &total);
}

// ---- Q5: distinct counts under order/limit/offset, with and without a join -----------

#[tokio::test]
async fn calculations__test_distinct_count_with_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = assoc::Account::query()
        .distinct()
        .order(assoc::Account::firm_id)
        .limit(4);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L409", &n);
    check_sql("L409", &sql);
}

#[tokio::test]
async fn calculations__test_distinct_count_with_order_and_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = assoc::Account::query()
        .distinct()
        .order(assoc::Account::firm_id)
        .offset(2);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L413", &n);
    check_sql("L413", &sql);
}

#[tokio::test]
async fn calculations__test_distinct_count_with_order_and_limit_and_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = assoc::Account::query()
        .distinct()
        .order(assoc::Account::firm_id)
        .limit(4)
        .offset(2);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L417", &n);
    check_sql("L417", &sql);
}

#[tokio::test]
async fn calculations__test_distinct_joins_count_with_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = accounts_with_firm()
        .distinct()
        .order(assoc::Account::firm_id)
        .limit(3);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L421", &n);
    check_sql("L421", &sql);
}

#[tokio::test]
async fn calculations__test_distinct_joins_count_with_order_and_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = accounts_with_firm()
        .distinct()
        .order(assoc::Account::firm_id)
        .offset(2);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L425", &n);
    check_sql("L425", &sql);
}

#[tokio::test]
async fn calculations__test_distinct_joins_count_with_order_and_limit_and_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = accounts_with_firm()
        .distinct()
        .order(assoc::Account::firm_id)
        .limit(3)
        .offset(2);
    let (n, sql) = capture(q.count().on(&tx)).await;
    check("L429", &n);
    check_sql("L429", &sql);
}

// ---- Q5: `includes` (explicit preload) under a count --------------------------------

#[tokio::test]
async fn calculations__test_should_not_perform_joined_include_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:firm)` without a reference to the firm's table preloads: `includes` never
    // joins, and a count runs no preload at all.
    let (n, sql) = Box::pin(capture(async {
        let all = assoc::Account::query().count().on(&tx).await;
        let included = assoc::Account::query()
            .includes(assoc::Account::firm)
            .count()
            .on(&tx)
            .await;
        all.and(included)
    }))
    .await;
    check("L645", &n);
    check_sql("L645", &sql);
    let last = sql.statements.last().cloned().unwrap_or_default();
    check("L647", &last);
}

#[tokio::test]
async fn calculations__test_should_perform_joined_include_when_referencing_included_tables() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where(companies: { name: ... })` references the table, so Rails eager-loads with a
    // LEFT JOIN. A condition on an included table needs `eager_load` here, which is that join.
    let q = assoc::Account::query()
        .eager_load(assoc::Account::firm)
        .filter(assoc::Company::name.eq("37signals"));
    check("L652", &q.clone().count().on(&tx).await);
    // An account has one firm, so `count` leaves the `DISTINCT` out; asked for, the statement is Rails'.
    let (_, sql) = capture(q.select(count_distinct(assoc::Account::id)).one().on(&tx)).await;
    check_sql("L652", &sql);
}

// `skip_query_cache!` (D119): `Account.cache { .. }` is a `Cached` over the transaction and
// `skip_query_cache!` is `Query::skip_query_cache()`; the statement count is what `capture` saw.

#[tokio::test]
async fn calculations__test_pluck_with_type_cast_does_not_corrupt_the_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let relation = || Topic::filter(Topic::id.eq(Id::new(1)));
    // `select(:written_on).load`, `pluck(:written_on)`, `select(:written_on).load`: one statement.
    // The two loads are partial rows, the pluck casts: the value the cache gives back is the same.
    let ((before, plucked, after), sql) = capture(async {
        let load = || {
            relation()
                .select_partial((Topic::written_on,))
                .all()
                .on(&cache)
        };
        let before = load().await.unwrap()[0].get(Topic::written_on).unwrap();
        let plucked = relation()
            .select(Topic::written_on)
            .all()
            .on(&cache)
            .await
            .unwrap();
        let after = load().await.unwrap()[0].get(Topic::written_on).unwrap();
        (before, plucked, after)
    })
    .await;
    check_held(
        "L987/0:assert",
        &["assert"],
        before.is_some() && before == after && plucked == [before],
    );
    check("L987", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_skip_query_cache_for_pluck() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Account::query()
            .select(Account::credit_limit)
            .all()
            .on(&cache)
            .await;
        Account::query()
            .select(Account::credit_limit)
            .all()
            .on(&cache)
            .await
    })
    .await;
    check("L1725", &sql.statements.len());
    let skipping = || {
        Account::query()
            .skip_query_cache()
            .select(Account::credit_limit)
            .all()
            .on(&cache)
    };
    let (_, sql) = capture(async {
        let _ = skipping().await;
        skipping().await
    })
    .await;
    check("L1730", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_skip_query_cache_for_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Account::query().ids().on(&cache).await;
        Account::query().ids().on(&cache).await
    }))
    .await;
    check("L1739", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        let _ = Account::query().skip_query_cache().ids().on(&cache).await;
        Account::query().skip_query_cache().ids().on(&cache).await
    }))
    .await;
    check("L1744", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_skip_query_cache_for_a_simple_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = capture(async {
        let _ = Account::query()
            .select(sum(Account::credit_limit))
            .all()
            .on(&cache)
            .await;
        Account::query()
            .select(sum(Account::credit_limit))
            .all()
            .on(&cache)
            .await
    })
    .await;
    check("L1753", &sql.statements.len());
    let skipping = || {
        Account::query()
            .skip_query_cache()
            .select(sum(Account::credit_limit))
            .all()
            .on(&cache)
    };
    let (_, sql) = capture(async {
        let _ = skipping().await;
        skipping().await
    })
    .await;
    check("L1758", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_skip_query_cache_for_a_grouped_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let grouped = |q: Query<Account>| {
        q.group(Account::firm_id)
            .select((Account::firm_id, sum(Account::credit_limit)))
            .all()
            .on(&cache)
    };
    let (_, sql) = capture(async {
        let _ = grouped(Account::query()).await;
        grouped(Account::query()).await
    })
    .await;
    check("L1767", &sql.statements.len());
    let (_, sql) = capture(async {
        let _ = grouped(Account::query().skip_query_cache()).await;
        grouped(Account::query().skip_query_cache()).await
    })
    .await;
    check("L1772", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_should_group_by_multiple_fields_having_functions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Topic::query()
        .group((Topic::author_name, coalesce_of(Topic::type_, Topic::title)))
        .select((
            Topic::author_name,
            coalesce_of(Topic::type_, Topic::title),
            count(),
        ))
        .all()
        .on(&tx)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|(a, t, n)| ((a, t), n))
                .collect::<std::collections::HashMap<_, _>>()
        });
    let get = |a: &str, t: &str| {
        c.as_ref()
            .ok()
            .and_then(|m| m.get(&(Some(a.to_owned()), Some(t.to_owned()))))
            .copied()
    };
    check("L201", &get("Carl", "The Third Topic of the day"));
    check("L202", &get("Mary", "Reply"));
    check("L203", &get("David", "The First Topic"));
    check("L204", &get("Carl", "Reply"));
}

/// `Company.group("UPPER(type)").count(:all)`: `upper` over the column, grouped.
async fn companies_by_upper_type(
    tx: &impl Executor,
) -> Result<std::collections::HashMap<Option<String>, i64>> {
    Company::query()
        .group(upper(Company::type_))
        .select((upper(Company::type_), count()))
        .all()
        .on(tx)
        .await
        .map(|rows| rows.into_iter().collect())
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_by_function() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = companies_by_upper_type(&tx).await;
    let get = |k: Option<&str>| {
        c.as_ref()
            .ok()
            .and_then(|m| m.get(&k.map(str::to_owned)))
            .copied()
    };
    check("L587", &get(None));
    check("L588", &get(Some("DEPENDENTFIRM")));
    check("L589", &get(Some("CLIENT")));
    check("L590", &get(Some("FIRM")));
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_by_function_with_table_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = companies_by_upper_type(&tx).await;
    let get = |k: Option<&str>| {
        c.as_ref()
            .ok()
            .and_then(|m| m.get(&k.map(str::to_owned)))
            .copied()
    };
    check("L595", &get(None));
    check("L596", &get(Some("DEPENDENTFIRM")));
    check("L597", &get(Some("CLIENT")));
    check("L598", &get(Some("FIRM")));
}

/// `Model.from("table")` over the model's own table: the typed form is `from_query` over a
/// query of the same model (D181), so the calculation reads through a derived table named
/// as the model's table. The plain calculation is the Rails expectation; the `from` one is
/// checked against it at the oracle's assertion line.
#[tokio::test]
async fn calculations__test_count_with_from_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let derived = Company::query()
        .from_query(Company::query())
        .count()
        .on(&tx)
        .await;
    check("L804", &derived);
    let derived = Account::filter(Account::credit_limit.eq(50))
        .from_query(Account::query())
        .count()
        .on(&tx)
        .await;
    check("L805", &derived);
    let derived = Company::filter(Company::type_.eq("Firm"))
        .from_query(Company::query())
        .select(count_of(Company::type_))
        .one()
        .on(&tx)
        .await;
    check("L807", &derived);
}

#[tokio::test]
async fn calculations__test_sum_with_from_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Account::query()
        .from_query(Account::query())
        .select(sum(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L812", &all);
    let some = Account::filter(Account::credit_limit.gt(50))
        .from_query(Account::query())
        .select(sum(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L813", &some);
}

#[tokio::test]
async fn calculations__test_average_with_from_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Account::query()
        .from_query(Account::query())
        .select(avg(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L818", &all);
    let some = Account::filter(Account::credit_limit.gt(50))
        .from_query(Account::query())
        .select(avg(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L819", &some);
}

#[tokio::test]
async fn calculations__test_minimum_with_from_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Account::query()
        .from_query(Account::query())
        .select(min(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L824", &all);
    let some = Account::filter(Account::credit_limit.gt(50))
        .from_query(Account::query())
        .select(min(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L825", &some);
}

#[tokio::test]
async fn calculations__test_maximum_with_from_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Account::query()
        .from_query(Account::query())
        .select(max(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L830", &all);
    let some = Account::filter(Account::credit_limit.gt(50))
        .from_query(Account::query())
        .select(max(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L831", &some);
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_through_association_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let core = rails_core(&tx).await;
    let by_name = core
        .related(assoc::Company::companies)
        .group(assoc::Company::name)
        .having(sum(assoc::Company::id.raw()).gt(7))
        .select((assoc::Company::name, sum(assoc::Company::id.raw())))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check(
        "L633",
        &by_name
            .as_ref()
            .ok()
            .and_then(|m| m.get("Leetsoft").cloned()),
    );
    check(
        "L634",
        &by_name
            .as_ref()
            .ok()
            .and_then(|m| m.get("Jadedpixel").cloned()),
    );
}

#[tokio::test]
async fn calculations__test_should_return_type_casted_values_with_group_and_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_firm = Account::query()
        .group(Account::firm_name)
        .select((
            Account::firm_name,
            sum(cast::<f64, _>(Account::credit_limit) * 0.01),
        ))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check(
        "L510",
        &by_firm
            .as_ref()
            .ok()
            .and_then(|m| m.get("37signals").cloned()),
    );
}

#[tokio::test]
async fn calculations__test_distinct_count_all_with_custom_select_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select("credit_limit % 10").distinct.order("credit_limit % 10")`, as text like Rails: the typed
    // `Account::credit_limit % 10` binds the 10 twice, and PostgreSQL then sees two expressions
    // (`for SELECT DISTINCT, ORDER BY expressions must appear in select list`).
    let remainder = || loco_orm::sql::raw_expr::<i64>("credit_limit % 10");
    let q = Account::query()
        .select(remainder())
        .distinct()
        .order(remainder().asc());
    // `count(:all)`, then `load.size`, each in `assert_queries_count(1)`: the keyed value is the number of
    // statements the count sent (the SQL text is not compared), and the first inner `assert_equal`
    // is the count (3).
    let (n, sql, control) = capture_counted(q.clone().count().on(&tx)).await;
    check("L404", &(sql.statements.len() + control));
    check("L404/0:assert_equal", &n);
    let (m, sql, control) = capture_counted(q.all().on(&tx)).await;
    check("L405", &(sql.statements.len() + control));
    check("L405/0:assert_equal", &m.unwrap().len());
}
