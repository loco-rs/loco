//! `calculations_test.rb` rows left at na(R03) whose string only spells a typed query (unit XP,
//! D3504): `group("accounts.id")` is `group(Account::id)`; the `"a" * max_identifier_length`
//! column is a schema column (64 `a`s on SQLite, 63 on PostgreSQL), so it has a model per
//! dialect; `pluck(Arel.sql("DISTINCT name"))` is a select of `sql::raw_expr`.

use loco_orm::sql::{count, raw_expr, sum};
/// `accounts` without the long column, whose name differs between the databases.
use loco_orm_conformance::ar::Account as ShortAccount;
use loco_orm_conformance::grouped;
use loco_orm_conformance::models::{Account, Company};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::oracle::{self, check_held};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["accounts", "companies"];

/// The statement count of a block, or an impossible count when its values are not Rails'.
const fn counted(sql: &Sql, values_hold: bool) -> usize {
    if values_hold {
        sql.statements.len()
    } else {
        usize::MAX
    }
}

#[tokio::test]
async fn calculations__test_should_count_with_group_by_qualified_name_on_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let accounts = || Account::query().group(Account::id);
    let counts = || accounts().select((Account::id, count())).all().on(&tx);
    unchecked(
        "L61",
        &["refute_predicate"],
        "a query holds no rows, so it is never loaded",
    );
    check("L62", &counts().await.map(grouped::map));
    // `accounts.load` reads one row per group. A grouped query is not read as records, so the ungrouped rows are
    // loaded (`id` is the key, a group each); `accounts.count` is a read of its own either way.
    let loaded = ShortAccount::query().load().on(&tx).await.unwrap();
    check_held(
        "L66",
        &["assert_predicate"],
        loaded.loaded() && loaded.size() == 6,
    );
    check("L67", &counts().await.map(grouped::map));
}

/// `accounts` with the column `"a" * max_identifier_length` as SQLite names it.
#[model(table_name = "accounts")]
pub struct LongSqlite {
    pub id: Id<LongSqlite>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
    pub aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: Option<i32>,
}

/// The same on PostgreSQL (63 characters).
#[model(table_name = "accounts")]
pub struct LongPostgres {
    pub id: Id<LongPostgres>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
    pub aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: Option<i32>,
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_with_longer_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Account.update_all("#{field} = credit_limit")`, then `group(:firm_id).sum(field)`.
    let sums: Vec<(Option<i64>, Option<i64>)> = match oracle::Dialect::current() {
        oracle::Dialect::Sqlite => {
            LongSqlite::query()
                .all_rows()
                .change()
                .set(
                    LongSqlite::aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,
                    LongSqlite::credit_limit,
                )
                .update_all()
                .on(&tx)
                .await
                .unwrap();
            LongSqlite::query()
                .group(LongSqlite::firm_id)
                .select((LongSqlite::firm_id, sum(LongSqlite::aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)))
                .all().on(&tx)
                .await
                .unwrap()
        }
        oracle::Dialect::Postgres => {
            LongPostgres::query()
                .all_rows()
                .change()
                .set(
                    LongPostgres::aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa,
                    LongPostgres::credit_limit,
                )
                .update_all()
                .on(&tx)
                .await
                .unwrap();
            LongPostgres::query()
                .group(LongPostgres::firm_id)
                .select((LongPostgres::firm_id, sum(LongPostgres::aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa)))
                .all().on(&tx)
                .await
                .unwrap()
        }
    };
    let of = |firm: i64| {
        sums.iter()
            .find(|(f, _)| *f == Some(firm))
            .and_then(|(_, s)| *s)
    };
    check("L543", &of(1));
    check("L544", &of(6));
    check("L545", &of(2));
}

/// `Company.order(:name).limit(3)` read with `DISTINCT name` as its select list.
macro_rules! distinct_names {
    () => {
        Company::query()
            .order(Company::name.asc())
            .limit(3)
            .select(raw_expr::<String>("DISTINCT name"))
    };
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_sql_fragment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _companies = Company::query()
        .order(Company::name.asc())
        .limit(3)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // Rails sends a statement for a fragment, loaded or not; here the loaded rows are asked for columns only, so
    // the fragment is asked of the query.
    let (names, sql) = capture(distinct_names!().all().on(&tx)).await;
    let names = names.unwrap();
    let want = ["37signals", "Apex", "Ex Nihilo"];
    let held = names.iter().map(|n| n.as_deref().unwrap_or("")).eq(want);
    check("L1406", &counted(&sql, held));
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_sql_fragment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _companies = Company::query()
        .order(Company::name.asc())
        .limit(3)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // Rails sends a statement for a fragment, loaded or not; here the loaded rows are asked for columns only, so
    // the fragment is asked of the query.
    let (name, sql) = capture(distinct_names!().first().on(&tx)).await;
    let held = name.unwrap().flatten().as_deref() == Some("37signals");
    check("L1463", &counted(&sql, held));
}

#[tokio::test]
async fn calculations__test_count_on_invalid_columns_raises() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Account.select("credit_limit, firm_name").count`: the select text is counted as given,
    // `COUNT(credit_limit, firm_name)`, which the database refuses.
    let counted = loco_orm_conformance::ar::Account::query()
        .select(raw_expr::<String>("credit_limit, firm_name"))
        .count()
        .on(&tx)
        .await;
    check_err("L365", &counted);
    let sql = counted
        .as_ref()
        .err()
        .and_then(|e| e.statement())
        .unwrap_or_default()
        .to_owned();
    oracle::check_match("L369", &sql, "(?i)accounts");
    oracle::check_match("L370", &sql, "credit_limit, firm_name");
}
