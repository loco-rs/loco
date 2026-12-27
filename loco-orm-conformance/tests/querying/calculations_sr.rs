//! `calculations_test.rb`: rows whose string argument is incidental (D575 R03 re-triage), ported
//! with typed columns and aggregates.

use loco_orm::__private::{arithmetic, Arith};
use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::{assoc, Account};
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{Company, Post, Topic};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts", "topics"];

/// The alias of `MIN(credit_limit) AS min_credit_limit`.
#[model(primary_key = none)]
pub struct MinCreditLimit {
    pub min_credit_limit: Option<i32>,
}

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
    let relation = || {
        Account::filter(Account::firm_id.gt(1))
            .group(Account::firm_id)
            .having(sum(Account::credit_limit).gt(60))
    };
    let c = relation().sum(Account::credit_limit).on(&tx).await.unwrap();
    check("L523", &c.get(&Some(1)));
    check("L524", &c.get(&Some(6)));
    check("L525", &c.get(&Some(2)));
    // There is no grouped `sum_async`: `async_sum` is the grouped select, started.
    let promise = relation()
        .select((Account::firm_id, sum(Account::credit_limit)))
        .load_async()
        .on(&tx)
        .await;
    check_async("L527", promise.map(|p| p.then(grouped::map))).await;
}

#[tokio::test]
async fn calculations__test_should_group_by_fields_with_table_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await
        .unwrap();
    check("L532", &c.get(&Some(1)));
    check("L533", &c.get(&Some(6)));
    check("L534", &c.get(&Some(2)));
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_having_condition_from_select() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The condition names the alias that the select list gives.
    let c = Account::query()
        .group(Account::firm_id)
        .having(raw::condition("min_credit_limit > 50"))
        .select((
            Account::firm_id,
            sum(Account::credit_limit),
            min(Account::credit_limit).as_(MinCreditLimit::min_credit_limit),
        ))
        .all()
        .on(&tx)
        .await
        .map(|rows| grouped::map(rows.into_iter().map(|(firm, total, _)| (firm, total))));
    check("L483", &at!(c, "1"));
    check("L484", &at!(c, "2"));
    check("L485", &at!(c, "9"));
}

#[tokio::test]
async fn calculations__test_should_sum_expression() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let doubled = arithmetic(Account::credit_limit, Arith::Mul, 2);
    check("L796", &Account::query().sum(doubled).on(&tx).await);
}

#[tokio::test]
async fn calculations__test_sum_expression_returns_zero_when_no_records_to_sum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let doubled = arithmetic(Account::credit_limit, Arith::Mul, 2);
    let total = Account::filter(raw::condition("1 = 2"))
        .sum(doubled)
        .on(&tx)
        .await;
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
    // `count(:all)` drops the select list. A grouped query here is either selected from or counted, so the
    // select has its own statement, whose rows are the keys of the counts.
    let selected = Account::query()
        .group(Account::firm_id)
        .select(Account::firm_id)
        .distinct()
        .all()
        .on(&tx)
        .await
        .unwrap();
    let actual = Account::query()
        .group(Account::firm_id)
        .count()
        .on(&tx)
        .await
        .unwrap();
    let keys = selected.iter().filter(|firm| actual.contains_key(*firm));
    let same = (keys.count(), selected.len()) == (actual.len(), actual.len());
    check("L683", &same.then(|| grouped::map(actual)));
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
    for (line, text) in [
        ("L1036", "DISTINCT credit_limit"),
        ("L1037", "DISTINCT accounts.credit_limit"),
        ("L1038", "DISTINCT(credit_limit)"),
    ] {
        let mut limits = Account::query()
            .select(raw_expr::<i32>(text))
            .all()
            .on(&tx)
            .await
            .unwrap();
        limits.sort_unstable();
        check(line, &limits);
    }
    let total = Account::query()
        .select(raw_expr::<i64>("SUM(DISTINCT(credit_limit))"))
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
        // `pluck("id, credit_limit")`: a raw text is one column.
        .select((raw_expr::<i64>("id"), raw_expr::<i32>("credit_limit")))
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
        // `pluck("id, credit_limit\n")`: a raw text is one column, and the line ending is in the statement.
        .select((raw_expr::<i64>("id"), raw_expr::<i32>("credit_limit\n")))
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
            raw_expr::<i64>("COALESCE(id, 0) id"),
            raw_expr::<String>("COALESCE(title, 'untitled') title"),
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
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    // `group("UPPER(companies.#{QUOTED_TYPE})")`
    let upper_type = || raw_expr::<String>(r#"UPPER(companies."type")"#);
    let c = Company::query()
        .group(upper_type())
        .select((upper_type(), count()))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L595", &at!(c, "nil"));
    check("L596", &at!(c, "DEPENDENTFIRM"));
    check("L597", &at!(c, "CLIENT"));
    check("L598", &at!(c, "FIRM"));
}

#[tokio::test]
async fn calculations__test_distinct_count_with_group_by_and_order_and_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order("1 DESC")` is the first selected column, the distinct count of the keys.
    let c = Account::query()
        .distinct()
        .group(Account::firm_id)
        .order(count_distinct(Account::id).desc())
        .limit(1)
        .count()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L445", &c);
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_field_through_association_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rails_core = assoc::Company::find(Id::new(fixtures::companies::RAILS_CORE))
        .on(&tx)
        .await
        .unwrap();
    // `companies(:rails_core).companies.group(:name).having("sum(id) > 7").sum(:id)`
    let c = rails_core
        .related(assoc::Company::companies)
        .group(assoc::Company::name)
        .having(raw::condition("sum(id) > 7"))
        .select((assoc::Company::name, sum(assoc::Company::id.raw())))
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
    let n = assoc::Account::query()
        .includes(assoc::Account::firm)
        .select(assoc::Account::id)
        .distinct()
        .count_values()
        .on(&tx)
        .await;
    check("L669", &n);
}

/// The alias Rails gives `count("posts"."id")`.
#[model(primary_key = none)]
pub struct CountPostsId {
    pub count_posts_id: i64,
}

#[tokio::test]
async fn calculations__test_group_by_with_quoted_count_and_order_by_alias() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let c = Post::query()
        .group(Post::type_)
        .select((
            Post::type_,
            count_of(Post::id).as_(CountPostsId::count_posts_id),
        ))
        // `.order("count_posts_id")`: the alias of the count.
        .order(raw_expr::<i64>("count_posts_id"))
        .all()
        .on(&tx)
        .await
        .map(grouped::map);
    check("L1260", &c.ok());
}
