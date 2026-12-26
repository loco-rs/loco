//! `calculations_test.rb`: rows whose string argument is incidental (D575 R03 re-triage), ported
//! with typed columns and aggregates.

use loco_orm::__private::{arithmetic, Arith};
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::{Company, Post, Topic};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts", "topics"];

/// `grouped` result of `select((key, aggregate))`, looked up by Rails' inspected key.
macro_rules! at {
    ($c:expr, $k:expr) => {
        $c.as_ref().ok().and_then(|v| v.get($k)).cloned()
    };
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_with_conditions_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::filter(Account::firm_id.gt(1))
        .group(Account::firm_id)
        .having(sum(Account::credit_limit).gt(60))
        .select((Account::firm_id, sum(Account::credit_limit)))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L523", &at!(c, "1"));
    check("L524", &at!(c, "6"));
    check("L525", &at!(c, "2"));
}

#[tokio::test]
async fn calculations__test_should_group_by_fields_with_table_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L532", &at!(c, "1"));
    check("L533", &at!(c, "6"));
    check("L534", &at!(c, "2"));
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_having_condition_from_select() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `select("MIN(credit_limit) AS min_credit_limit")` + `having("min_credit_limit > 50")`:
    // the aggregate is named in the condition.
    let c = Account::query()
        .group(Account::firm_id)
        .having(min(Account::credit_limit).gt(50))
        .select((Account::firm_id, sum(Account::credit_limit)))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L483", &at!(c, "1"));
    check("L484", &at!(c, "2"));
    check("L485", &at!(c, "9"));
}

#[tokio::test]
async fn calculations__test_should_sum_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let doubled = arithmetic(Account::credit_limit, Arith::Mul, 2);
    let total = Account::query().select(sum(doubled)).one().on(&tx).await;
    check("L796", &total);
}

#[tokio::test]
async fn calculations__test_sum_expression_returns_zero_when_no_records_to_sum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where("1 = 2")`: a condition no row satisfies.
    let doubled = arithmetic(Account::credit_limit, Arith::Mul, 2);
    let total = Account::filter(Account::id.in_list(Vec::<Id<Account>>::new()))
        .select(sum(doubled))
        .one()
        .on(&tx)
        .await
        .map(std::option::Option::unwrap_or_default);
    check("L800", &total);
}

#[tokio::test]
async fn calculations__test_should_count_manual_select_with_count_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(Account::firm_id).distinct();
    // `count(:all)` counts the rows, the one without a firm among them.
    check("L673", &q.size().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_should_count_with_manual_distinct_select_and_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Account::query().select(Account::firm_id).distinct();
    check("L677", &q.count_values().on(&tx).await);
}

#[tokio::test]
async fn calculations__test_should_count_manual_select_with_group_with_count_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let actual = Account::query()
        .group(Account::firm_id)
        .select((Account::firm_id, count()))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L683", &actual);
}

#[tokio::test]
async fn calculations__test_pluck_with_qualified_column_name() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let ids = Topic::query()
        .order(Topic::id)
        .select(Topic::id)
        .all()
        .on(&tx)
        .await;
    check("L1016", &ids);
}

#[tokio::test]
async fn calculations__test_should_order_by_grouped_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Account::query()
        .group(Account::firm_id)
        .select((Account::firm_id, sum(Account::credit_limit)))
        .order(Account::firm_id.asc())
        .all()
        .on(&tx)
        .await
        .map(|r| r.into_iter().filter_map(|(k, _)| k).collect::<Vec<_>>());
    check("L284", &rows);
}

#[tokio::test]
async fn calculations__test_should_order_by_calculation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = || {
        Account::query()
            .group(Account::firm_id)
            .select((Account::firm_id, sum(Account::credit_limit)))
            .order(sum(Account::credit_limit).desc())
            .order(Account::firm_id.asc())
            .all()
            .on(&tx)
    };
    let values = rows()
        .await
        .map(|r| r.into_iter().map(|(_, v)| v).collect::<Vec<_>>());
    check("L289", &values);
    let keys = rows()
        .await
        .map(|r| r.into_iter().filter_map(|(k, _)| k).collect::<Vec<_>>());
    check("L290", &keys);
}

#[tokio::test]
async fn calculations__test_pluck_with_selection_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut distinct = Account::query()
        .select(Account::credit_limit)
        .distinct()
        .all()
        .on(&tx)
        .await;
    if let Ok(v) = distinct.as_mut() {
        v.sort();
    }
    check("L1036", &distinct);
    check("L1037", &distinct);
    check("L1038", &distinct);
    let total = Account::query()
        .select(sum_distinct(Account::credit_limit))
        .all()
        .on(&tx)
        .await;
    check("L1039", &total);
}

#[tokio::test]
async fn calculations__test_pluck_with_hash_argument() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .order(Topic::id)
        .limit(3)
        .select((Topic::id, Topic::title))
        .all()
        .on(&tx)
        .await;
    for l in ["L1048", "L1049", "L1050", "L1051"] {
        check(l, &rows);
    }
}

#[tokio::test]
async fn calculations__test_pluck_with_multiple_columns_and_selection_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Account::query()
        .order(Account::id)
        .select((Account::id, Account::credit_limit))
        .all()
        .on(&tx)
        .await;
    check("L1284", &rows);
}

#[tokio::test]
async fn calculations__test_pluck_with_line_endings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Account::query()
        .order(Account::id)
        .select((Account::id, Account::credit_limit))
        .all()
        .on(&tx)
        .await;
    check("L1289", &rows);
}

#[tokio::test]
async fn calculations__test_pluck_functions_with_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .order(Topic::id)
        .select((
            coalesce(Topic::id, Id::<Topic>::new(0)),
            coalesce(Topic::title, "untitled"),
        ))
        .all()
        .on(&tx)
        .await;
    check("L1334", &rows);
}

#[tokio::test]
async fn calculations__test_pluck_functions_without_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .order(Topic::id)
        .select((
            coalesce(Topic::id, Id::<Topic>::new(0)),
            coalesce(Topic::title, "untitled"),
        ))
        .all()
        .on(&tx)
        .await;
    check("L1353", &rows);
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
        .map(|rows| grouped::map(rows.into_iter().map(|(a, t, n)| ((a, t), n))));
    check(
        "L201",
        &at!(c, "[\"Carl\", \"The Third Topic of the day\"]"),
    );
    check("L202", &at!(c, "[\"Mary\", \"Reply\"]"));
    check("L203", &at!(c, "[\"David\", \"The First Topic\"]"));
    check("L204", &at!(c, "[\"Carl\", \"Reply\"]"));
}

async fn grouped_by_upper_type(lines: [&str; 4]) {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let c = Company::query()
        .group(upper(Company::type_))
        .select((upper(Company::type_), count()))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check(lines[0], &at!(c, "nil"));
    check(lines[1], &at!(c, "DEPENDENTFIRM"));
    check(lines[2], &at!(c, "CLIENT"));
    check(lines[3], &at!(c, "FIRM"));
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_by_function() {
    grouped_by_upper_type(["L587", "L588", "L589", "L590"]).await;
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_by_function_with_table_alias() {
    grouped_by_upper_type(["L595", "L596", "L597", "L598"]).await;
}

#[tokio::test]
async fn calculations__test_distinct_count_with_group_by_and_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order("1 DESC")` is the first selected column, the count.
    let c = Account::query()
        .group(Account::firm_id)
        .select((Account::firm_id, count()))
        .distinct()
        .order(count().desc())
        .limit(1)
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L445", &c.ok());
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_through_association_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `companies(:rails_core).companies` is the companies whose `client_of` is the firm (id 6).
    let c = Company::filter(Company::client_of.eq(6))
        .group(Company::name)
        .having(sum(Company::id.raw()).gt(7))
        .select((Company::name, sum(Company::id.raw())))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L633", &at!(c, "Leetsoft"));
    check("L634", &at!(c, "Jadedpixel"));
}

#[tokio::test]
async fn calculations__test_should_count_manual_select_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let n = Account::query()
        .select(Account::id)
        .distinct()
        .count_values()
        .on(&tx)
        .await;
    check("L669", &n);
}

#[tokio::test]
async fn calculations__test_group_by_with_quoted_count_and_order_by_alias() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let c = Post::query()
        .group(Post::type_)
        .select((Post::type_, count_of(Post::id)))
        .order(count_of(Post::id).asc())
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L1260", &c.ok());
}
