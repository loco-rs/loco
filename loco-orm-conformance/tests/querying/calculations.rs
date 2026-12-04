//! `calculations_test.rb`.

use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::{Book, NumericData};
use loco_orm_conformance::prelude::*;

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

#[tokio::test]
async fn calculations__test_should_sum_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails: Account.where("firm_id = 6").sum(:credit_limit). loco-orm has no raw
    // SQL condition, so the statement differs (`= ?` vs `(firm_id = 6)`): value only.
    let q = Account::filter(Account::firm_id.eq(6)).select(sum(Account::credit_limit));
    let sum = q.all(&tx).await.map(|v| v.into_iter().next().flatten());
    check("L496", &sum);
}

#[tokio::test]
async fn calculations__test_should_count_manual_with_count_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Account::query().count(&tx)).await;
    check("L687", &n);
    check_sql("L687", &sql);
}

#[tokio::test]
async fn calculations__test_count_with_column_parameter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(count_of(Account::firm_id));
    let (n, sql) = capture(q.all(&tx)).await;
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
        .order_by(Account::credit_limit.asc());
    let (limits, sql) = capture(q.all(&tx)).await;
    check("L997", &limits);
    check_sql("L997", &sql);
}

#[tokio::test]
async fn calculations__test_should_sum_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_async_equal` (the `async_sum` half) is the same call: `await` is the only form.
    let (sum, sql) = capture(Account::query().select(sum(Account::credit_limit)).one(&tx)).await;
    check("L35", &sum);
    check_sql("L35", &sql);
}

#[tokio::test]
async fn calculations__test_should_sum_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A typed column marker is the Arel attribute: there is no second spelling.
    let (sum, sql) = capture(Account::query().select(sum(Account::credit_limit)).one(&tx)).await;
    check("L40", &sum);
    check_sql("L40", &sql);
}

#[tokio::test]
async fn calculations__test_should_sum_with_qualified_name_on_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `loaded?` has no counterpart: a query is never loaded, `all` returns the rows.
    // The qualified string name is the typed column.
    let total = || Account::query().select(sum(Account::credit_limit));
    let (before, sql) = capture(total().one(&tx)).await;
    check("L48", &before);
    check_sql("L48", &sql);
    let loaded = Account::query().all(&tx).await;
    drop(loaded.unwrap());
    let (after, sql) = capture(total().one(&tx)).await;
    check("L53", &after);
    check_sql("L53", &sql);
}

#[tokio::test]
async fn calculations__test_should_average_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(Account::query().select(avg(Account::credit_limit)).one(&tx)).await;
    check("L71", &avg);
    check_sql("L71", &sql);
}

#[tokio::test]
async fn calculations__test_should_average_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(Account::query().select(avg(Account::credit_limit)).one(&tx)).await;
    check("L76", &avg);
    check_sql("L76", &sql);
}

#[tokio::test]
async fn calculations__test_should_average_distinct_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Account::query().all_rows().delete_all(&tx).await.unwrap();
    for limit in [50, 50, 60] {
        Account::new()
            .firm_id(1)
            .credit_limit(limit)
            .create(&tx)
            .await
            .unwrap();
    }
    // The statements before the SELECT (the inserts) are not compared: `Account` has no
    // managed `updated_at` here, so its column list is not Rails'.
    let avg = Account::filter(Account::firm_id.eq(1))
        .select(avg_distinct(Account::credit_limit))
        .one(&tx)
        .await;
    check("L86", &avg);
    // `.group(:firm_id).distinct.average`: the grouped hash (SQL differs in its aliases).
    let grouped = Account::filter(Account::firm_id.eq(1))
        .group_by(Account::firm_id)
        .select((Account::firm_id, avg_distinct(Account::credit_limit)))
        .all(&tx)
        .await;
    check("L87", &grouped.map(grouped::map));
}

/// `Account.group(:firm_id).<calc>(:credit_limit)` as a Ruby hash. The aliases of
/// the select list differ from Rails', so the SQL is not compared.
macro_rules! by_firm {
    ($tx:expr, $filter:expr, $agg:expr) => {
        Account::filter($filter)
            .group_by(Account::firm_id)
            .select((Account::firm_id, $agg))
            .all($tx)
            .await
            .map(|rows| {
                let mut rows = rows;
                rows.sort();
                rows
            })
    };
}

fn firm_keys<T>(rows: &Result<Vec<(Option<i64>, T)>>) -> Vec<Option<i64>> {
    rows.as_ref()
        .map(|r| r.iter().map(|(k, _)| *k).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn calculations__test_should_group_by_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = by_firm!(&tx, Cond::<Account>::always(), sum(Account::credit_limit));
    let keys = firm_keys(&c);
    for n in 0..3 {
        check_unordered(&format!("L169#{n}"), &keys);
    }
    check("L171#1", &c.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_group_by_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = by_firm!(&tx, Cond::<Account>::always(), sum(Account::credit_limit));
    let keys = firm_keys(&c);
    for n in 0..3 {
        check_unordered(&format!("L177#{n}"), &keys);
    }
}

#[tokio::test]
async fn calculations__test_should_group_by_multiple_fields() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Account::query()
        .group_by((Account::firm_id, Account::credit_limit))
        .select((Account::firm_id, Account::credit_limit, count()))
        .all(&tx)
        .await
        .map(|mut rows| {
            rows.sort();
            rows.into_iter()
                .map(|(firm, limit, _)| (firm, limit))
                .collect::<Vec<_>>()
        });
    for n in 0..6 {
        check_unordered(&format!("L183#{n}"), &rows);
    }
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = by_firm!(&tx, Cond::<Account>::always(), sum(Account::credit_limit));
    check("L209", &c.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_group_by_distinct_summed_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Account::query().all_rows().delete_all(&tx).await.unwrap();
    for (firm, limit) in [(1, 50), (1, 50), (1, 60)] {
        Account::new()
            .firm_id(firm)
            .credit_limit(limit)
            .create(&tx)
            .await
            .unwrap();
    }
    let one_firm = || Account::filter(Account::firm_id.eq(1));
    let total = one_firm()
        .select(sum_distinct(Account::credit_limit))
        .one(&tx)
        .await;
    check("L218", &total);
    let grouped = by_firm!(
        &tx,
        Account::firm_id.eq(1),
        sum_distinct(Account::credit_limit)
    );
    check("L219", &grouped.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_group_by_multiple_same_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `merge!(accounts).uniq!(:group)`: a group key given twice is one key here, so
    // the merged relations are the relation itself.
    let all = Cond::<Account>::always;
    let sums = by_firm!(&tx, all(), sum(Account::credit_limit));
    check("L232", &sums.map(grouped::map));
    let sums = by_firm!(&tx, all(), sum(Account::credit_limit));
    check("L233", &sums.map(grouped::map));
    let max = by_firm!(&tx, all(), max(Account::credit_limit));
    check("L243", &max.map(grouped::map));
    let min = by_firm!(&tx, all(), min(Account::credit_limit));
    check("L253", &min.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_limit_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = Account::filter(Account::firm_id.is_not_null())
        .group_by(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .order_by(Account::firm_id)
        .limit(2)
        .all(&tx)
        .await;
    check("L295", &firm_keys(&keys));
}

#[tokio::test]
async fn calculations__test_should_limit_calculation_with_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = Account::filter(Account::firm_id.is_not_null())
        .group_by(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .order_by(Account::firm_id)
        .limit(2)
        .offset(1)
        .all(&tx)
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
            .order_by(Account::id.desc())
            .limit(4)
            .select(Account::firm_id)
    };
    let (n, sql) = capture(accounts().count_values(&tx)).await;
    check("L307", &n);
    check_sql("L307", &sql);
    let (n, sql) = capture(accounts().count_values(&tx)).await;
    check("L308", &n);
    check_sql("L308", &sql);
}

#[tokio::test]
async fn calculations__test_limit_should_apply_before_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let accounts = || {
        Account::query()
            .order_by(Account::id)
            .limit(4)
            .select(Account::firm_id)
    };
    check("L314", &accounts().count_values(&tx).await);
    check("L315", &accounts().count_values(&tx).await);
}

#[tokio::test]
async fn calculations__test_limit_should_apply_before_count_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // An Arel attribute is the typed column, as everywhere in loco-orm.
    let accounts = || {
        Account::query()
            .order_by(Account::id)
            .limit(4)
            .select(Account::firm_id)
    };
    check("L322", &accounts().count_values(&tx).await);
    check("L323", &accounts().count_values(&tx).await);
}

#[tokio::test]
async fn calculations__test_count_should_shortcut_with_limit_zero() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().limit(0).count(&tx)).await;
    check("L329", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_limit_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The derived table is spelled differently, so only the statement count is
    // compared (the `LIMIT` match is on Rails' spelling of the statement).
    let (_, sql) = capture(Account::query().limit(1).count(&tx)).await;
    check("L334", &sql.statements.len());
    check_sql("L334", &sql);
}

#[tokio::test]
async fn calculations__test_offset_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().offset(1).count(&tx)).await;
    check("L340", &sql.statements.len());
    check_sql("L340", &sql);
}

#[tokio::test]
async fn calculations__test_limit_with_offset_is_kept() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().limit(1).offset(1).count(&tx)).await;
    check("L346", &sql.statements.len());
    check_sql("L346", &sql);
}

#[tokio::test]
async fn calculations__test_no_limit_no_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Account::query().count(&tx)).await;
    check("L353", &sql.statements.len());
    check_sql("L353", &sql);
}

#[tokio::test]
async fn calculations__test_no_order_by_when_counting_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Account::query()
            .order_by(Account::id.desc())
            .limit(10)
            .count(&tx),
    )
    .await;
    check("L360", &sql.statements.len());
    check_sql("L360", &sql);
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_having_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group_by(Account::firm_id)
        .having(sum(Account::credit_limit).gt(50))
        .select((Account::firm_id, sum(Account::credit_limit)))
        .all(&tx)
        .await
        .map(grouped::map);
    let at = |k: &str| c.as_ref().ok().and_then(|v| v.get(k)).cloned();
    check("L475", &at("1"));
    check("L476", &at("6"));
    check("L477", &at("2"));
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = by_firm!(&tx, Account::firm_id.gt(1), sum(Account::credit_limit)).map(grouped::map);
    let at = |k: &str| c.as_ref().ok().and_then(|v| v.get(k)).cloned();
    check("L515", &at("1"));
    check("L516", &at("6"));
    check("L517", &at("2"));
}

#[tokio::test]
async fn calculations__test_should_calculate_with_invalid_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `calculate(:count, "*")` and `calculate(:count, :all)` are `count`.
    for line in ["L549", "L550"] {
        let (n, sql) = capture(Account::query().count(&tx)).await;
        check(line, &n);
        check_sql(line, &sql);
    }
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_with_invalid_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group_by(Account::firm_id)
        .select((Account::firm_id, count()))
        .all(&tx)
        .await
        .map(grouped::map);
    let at = |k: &str| c.as_ref().ok().and_then(|v| v.get(k)).cloned();
    check("L555", &at("1"));
    check("L556", &at("6"));
    check("L557", &at("2"));
}

#[tokio::test]
async fn calculations__test_should_return_decimal_average_of_integer_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_instance_of BigDecimal` is not portable: `avg` is a `f64` by its type.
    let (avg, sql) = capture(Account::query().select(avg(Account::id.raw())).one(&tx)).await;
    check("L97", &avg);
    check_sql("L97", &sql);
}

#[tokio::test]
async fn calculations__test_should_return_integer_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_instance_of BigDecimal` is not portable: `avg` is a `f64` by its type.
    let (avg, sql) = capture(Book::query().select(avg(Book::status)).one(&tx)).await;
    check("L104", &avg);
    check_sql("L104", &sql);
}

#[tokio::test]
async fn calculations__test_should_return_float_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    NumericData::new()
        .temperature(37.5)
        .create(&tx)
        .await
        .unwrap();
    // `assert_instance_of Float` is the type of `avg`. The INSERT is not compared: loco-orm
    // reads the whole row back (`RETURNING "id", ...`), Rails reads the key.
    let avg = NumericData::query()
        .select(avg(NumericData::temperature))
        .one(&tx)
        .await;
    check("L112", &avg);
}

#[tokio::test]
async fn calculations__test_should_return_decimal_average_if_db_returns_such() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for balance in ["37.50", "37.45"] {
        let balance: Decimal = balance.parse().unwrap();
        NumericData::new()
            .bank_balance(balance)
            .create(&tx)
            .await
            .unwrap();
    }
    // `assert_instance_of BigDecimal`: `avg` is an `f64`, so the value is checked, not its class.
    let avg = NumericData::query()
        .select(avg(NumericData::bank_balance))
        .one(&tx)
        .await;
    check("L128", &avg);
}

#[tokio::test]
async fn calculations__test_should_return_nil_as_average() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (avg, sql) = capture(
        NumericData::query()
            .select(avg(NumericData::bank_balance))
            .one(&tx),
    )
    .await;
    check("L133", &avg);
    check_sql("L133", &sql);
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (max, sql) = capture(Account::query().select(max(Account::credit_limit)).one(&tx)).await;
    check("L137", &max);
    check_sql("L137", &sql);
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (max, sql) = capture(Account::query().select(max(Account::credit_limit)).one(&tx)).await;
    check("L142", &max);
    check_sql("L142", &sql);
}

#[tokio::test]
async fn calculations__test_should_get_minimum_of_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (min, sql) = capture(Account::query().select(min(Account::credit_limit)).one(&tx)).await;
    check("L157", &min);
    check_sql("L157", &sql);
}

#[tokio::test]
async fn calculations__test_should_get_minimum_of_arel_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (min, sql) = capture(Account::query().select(min(Account::credit_limit)).one(&tx)).await;
    check("L162", &min);
    check_sql("L162", &sql);
}
