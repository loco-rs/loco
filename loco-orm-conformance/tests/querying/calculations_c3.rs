//! `calculations_test.rb`: unit C3 (D183) — the remainder after Q4 and Q5.

use loco_orm::raw;
use loco_orm_conformance::ar::assoc::c3::{
    AuditLog, CompanyRow, Developer, ParentTopic, ShipPart, Trinket, TrinketLooter,
};
use loco_orm_conformance::ar::assoc::en::{EnAuthor, EnAuthorAddress, EnBook, EnCompany, EnTopic};
use loco_orm_conformance::ar::assoc::p3b::{Reply, Topic};
use loco_orm_conformance::ar::assoc::{Account, Comment, Company, Contract, Post};
use loco_orm_conformance::int_enums::LastRead;
use loco_orm_conformance::models::TooooooooooooooooooooooooooooooooooLongTableName as TooLong;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::{check_pair_equal, unchecked};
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
async fn calculations__test_should_group_by_multiple_fields_when_table_name_is_too_long() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for _ in 0..2 {
        TooLong::new()
            .set(TooLong::toooooooo_long_a_id, 1)
            .set(TooLong::toooooooo_long_b_id, 2)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let res = TooLong::query()
        .group((TooLong::toooooooo_long_a_id, TooLong::toooooooo_long_b_id))
        .count()
        .on(&tx)
        .await;
    check("L196", &res.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_generate_valid_sql_with_joins_and_group() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // No audit log is fixtured, so the hash Rails returns (and `assert_nothing_raised`
    // records) is empty.
    let counted = AuditLog::query()
        .joins(AuditLog::developer)
        .group(AuditLog::id)
        .count()
        .on(&tx)
        .await;
    check("L257", &counted.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_calculate_against_given_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::new()
        .set(Developer::name, "developer")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Rails' `before_create` builds "Computer created"; the two creates follow.
    for message in ["Computer created", "first log", "second log"] {
        developer
            .related(Developer::audit_logs)
            .create(AuditLog::new().set(AuditLog::message, message))
            .on(&tx)
            .await
            .unwrap();
    }
    let audit_logs = || developer.related(Developer::audit_logs);
    let c = audit_logs()
        .joins(AuditLog::developer)
        .group(AuditLog::id)
        .count()
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal developer.audit_logs.count, c.size`: both sides are the recorded value.
    check("L269#0", &audit_logs().count().on(&tx).await);
    check("L269#0", &c.len());
    for log in audit_logs().all().on(&tx).await.unwrap() {
        check("L271", &c.get(&log.id));
    }
}

/// `assert_queries_match(/GROUP BY "t"."c"/i)`: `None` when some statement groups by it
/// (Rails records no value for the assertion).
fn groups_by(sql: &Sql, column: &str) -> Option<String> {
    let want = format!("group by {column}");
    let found = sql
        .statements
        .iter()
        .any(|s| s.to_lowercase().contains(&want));
    (!found).then(|| format!("no statement groups by {column}"))
}

#[tokio::test]
async fn calculations__test_should_not_use_alias_for_grouped_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `.order("accounts_firm_id")` is the grouped column itself.
    let (c, sql) = capture(
        Account::query()
            .order(Account::firm_id.asc())
            .group(Account::firm_id)
            .select((Account::firm_id, sum(Account::credit_limit)))
            .all()
            .on(&tx),
    )
    .await;
    check("L276", &groups_by(&sql, "\"accounts\".\"firm_id\""));
    let keys: Vec<i64> = c
        .unwrap()
        .into_iter()
        .filter_map(|(firm, _)| firm.map(Id::into_inner))
        .collect();
    check("L276#0/0:assert_equal", &keys);
}

/// `assert_match %r{\ASELECT(?! DISTINCT) COUNT\(DISTINCT\b}`, as a regexp without the look-ahead.
const DISTINCT_COUNT: &str = r"\ASELECT COUNT\(DISTINCT\b";

#[tokio::test]
async fn calculations__test_apply_distinct_in_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ((), sql) = capture(async {
        Account::query().distinct().count().on(&tx).await.unwrap();
        Account::query()
            .distinct()
            .group(Account::firm_id)
            .count()
            .on(&tx)
            .await
            .unwrap();
    })
    .await;
    // One `queries.each` assertion per statement.
    for statement in &sql.statements {
        // The key of a group is read before its count here, and after it in Rails.
        let counted = statement.replacen(r#""accounts"."firm_id", COUNT"#, "COUNT", 1);
        check_match("L380", &counted, DISTINCT_COUNT);
    }
}

#[tokio::test]
async fn calculations__test_count_with_eager_loading_and_custom_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:comments).order("comments.id")` references the table: an eager load.
    let posts = || {
        Post::query()
            .eager_load(Post::comments)
            .order(Comment::id.asc())
    };
    // `count` and `count(:all)` are the same call.
    for occurrence in 0..2 {
        let (n, sql) = capture(posts().count().on(&tx)).await;
        let key = format!("L{}#0", 386 + occurrence);
        check(&key, &sql.statements.len());
        // Rails sends `count(:all)` over an eager load as a derived table; Loco has the one
        // `count`, which matches the first spelling.
        if occurrence == 0 {
            check_sql(&key, &sql);
        }
        check(&format!("{key}/0:assert_equal"), &n.unwrap());
    }
}

#[tokio::test]
async fn calculations__test_count_with_eager_loading_and_custom_select_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails drops `select(:type)` and `order("comments.id")` when it counts an eager load. Here a typed
    // `select` says what the rows are and ends the eager load, so the count is asked of the eager load; a
    // `select` in front of the count is left out.
    for occurrence in 0..2 {
        let (n, sql) = capture(
            Post::query()
                .eager_load(Post::comments)
                .order(Comment::id.asc())
                .count()
                .on(&tx),
        )
        .await;
        let key = format!("L{}#0", 392 + occurrence);
        check(&key, &sql.statements.len());
        // Rails sends `count(:all)` over an eager load as a derived table; Loco has the one
        // `count`, which matches the first spelling.
        if occurrence == 0 {
            check_sql(&key, &sql);
        }
        check(&format!("{key}/0:assert_equal"), &n.unwrap());
    }
}

#[tokio::test]
async fn calculations__test_count_with_eager_loading_and_custom_order_and_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    for occurrence in 0..2 {
        let (n, sql) = capture(
            Post::query()
                .eager_load(Post::comments)
                .order(Comment::id.asc())
                .distinct()
                .count()
                .on(&tx),
        )
        .await;
        let key = format!("L{}#0", 398 + occurrence);
        check(&key, &sql.statements.len());
        // Rails sends `count(:all)` over an eager load as a derived table; Loco has the one
        // `count`, which matches the first spelling.
        if occurrence == 0 {
            check_sql(&key, &sql);
        }
        check(&format!("{key}/0:assert_equal"), &n.unwrap());
    }
}

#[tokio::test]
async fn calculations__test_distinct_joins_count_with_group_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let per_post = || {
        Post::query()
            .left_joins(Post::comments)
            .group(Comment::post_id)
    };
    // `distinct.count(:author_id)`, `distinct.select(:author_id).count`,
    // `count("DISTINCT posts.author_id")` and `select("DISTINCT posts.author_id").count`: Rails
    // turns each of the four into `COUNT(DISTINCT posts.author_id)` per group, and that is the
    // one Loco spelling of it.
    for line in [434, 435, 436, 437] {
        let rows = per_post()
            .select((Comment::post_id, count_distinct(Post::author_id)))
            .all()
            .on(&tx)
            .await;
        check(&format!("L{line}"), &rows.map(grouped::map));
    }
    // `distinct.count(:all)`, with and without `select(:author_id)`: distinct posts.
    for line in ["L440", "L441"] {
        let counts = Post::query()
            .left_joins(Post::comments)
            .distinct()
            .group(Comment::post_id)
            .count()
            .on(&tx)
            .await;
        check(line, &counts.map(grouped::map));
    }
}

#[tokio::test]
async fn calculations__test_should_count_selected_field_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:firm)` without a reference to the firm's table preloads, and a count reads none.
    let all = Account::query()
        .includes(Account::firm)
        .distinct()
        .count()
        .on(&tx)
        .await;
    check("L638", &all);
    let credit_limits = Account::query()
        .includes(Account::firm)
        .select(Account::credit_limit)
        .distinct()
        .count_values()
        .on(&tx)
        .await;
    check("L639", &credit_limits);
    // `count("DISTINCT credit_limit")` and `count("DISTINCT(credit_limit)")`.
    for line in [640, 641] {
        let n = Account::query()
            .includes(Account::firm)
            .select(count_distinct(Account::credit_limit))
            .one()
            .on(&tx)
            .await;
        check(&format!("L{line}"), &n);
    }
}

#[tokio::test]
async fn calculations__test_should_count_scoped_select_with_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Account::query()
        .all_rows()
        .change()
        .set(Account::credit_limit, None::<i32>)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let last = Account::last().on(&tx).await.required().unwrap();
    last.change()
        .set(Account::credit_limit, 49)
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let first = Account::first().on(&tx).await.required().unwrap();
    first
        .change()
        .set(Account::credit_limit, 51)
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let n = Account::query()
        .select(Account::credit_limit)
        .filter(Account::credit_limit.ge(50))
        .count_values()
        .on(&tx)
        .await;
    check("L665", &n);
}

#[tokio::test]
async fn calculations__test_should_count_field_of_root_table_with_conflicting_group_by_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `group(:post_id)` and `group("comments.post_id")` are the same column (the one Loco
    // spelling, a typed column); the third form's `select("DISTINCT posts.author_id")` is
    // dropped by `count(:all)`, so it is the same count.
    for line in ["L757", "L758", "L759"] {
        let counts = Post::query()
            .joins(Post::comments)
            .group(Comment::post_id)
            .count()
            .on(&tx)
            .await;
        check(line, &counts.map(grouped::map));
    }
}

#[tokio::test]
async fn calculations__test_async_pluck_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `relation = Topic.order(:id).load`: `pluck` reads the loaded rows, and `async_pluck` sends its own
    // statement whether or not the relation is loaded (the recorded one of L915).
    let relation = Topic::query().order(Topic::id.asc());
    let loaded = relation.clone().load().on(&tx).await.unwrap();
    let (plucked, none) = capture(async { loaded.pluck(Topic::id) }).await;
    let (promised, sql) = capture(async {
        let mut promise = relation.select(Topic::id).load_async().on(&tx).await?;
        Ok::<_, loco_orm::Error>((promise.is_async(), promise.get().await.cloned()))
    })
    .await;
    let (is_async, ids) = promised.unwrap();
    check("L915#0", &(is_async && none.statements.is_empty()));
    check("L915#1", &plucked);
    check("L915#1", &ids.unwrap());
    check_sql("L915#1", &sql);
}

#[tokio::test]
async fn calculations__test_pluck_type_cast() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::query().find(1).on(&tx).await.unwrap();
    let relation = || Topic::filter(Topic::id.eq(first.id));
    let approved = relation().select(Topic::approved).all().on(&tx).await;
    check("L936", &approved);
    let last_read = relation().select(Topic::last_read).all().on(&tx).await;
    check("L937", &last_read);
    let written_on = relation().select(Topic::written_on).all().on(&tx).await;
    check("L938", &written_on);
    let mins = relation()
        .select((min(Topic::written_on), min(Topic::replies_count)))
        .all()
        .on(&tx)
        .await;
    // SQLite hands Rails the text of `min(written_on)` (an aggregate has no declared type
    // there), which is what Rails recorded; PostgreSQL types it as a time.
    let mins = mins.map(|rows| {
        rows.into_iter()
            .map(|(at, replies)| {
                let at = at.map(|at| match OracleDialect::current() {
                    OracleDialect::Sqlite => {
                        serde_json::Value::String(at.format("%Y-%m-%d %H:%M:%S%.6f").to_string())
                    }
                    OracleDialect::Postgres => at.ser(),
                });
                (at, replies)
            })
            .collect::<Vec<_>>()
    });
    check("L939", &mins);
}

#[tokio::test]
async fn calculations__test_pluck_not_auto_table_name_prefix_if_column_joined() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::new()
        .set(Company::name, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Contract#update_metadata` (before_save): the JSON the callback writes.
    let metadata = serde_json::json!({
        "code": format!("{:08x}", company.id.into_inner()),
        "company_id": company.id.into_inner(),
        "developer_id": 7,
    })
    .to_string();
    let contract = Contract::new()
        .set(Contract::company_id, company.id)
        .set(Contract::developer_id, Id::new(7))
        .set(Contract::metadata, metadata)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = Contract::query()
        .find(contract.id.into_inner())
        .on(&tx)
        .await
        .unwrap();
    // `company.contracts.first.metadata`, then the joined pluck of the same column.
    let own = stored.metadata.clone();
    let plucked = Company::query()
        .joins(Company::contracts)
        .select(Contract::metadata)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let parsed = |texts: Vec<Option<String>>| -> Vec<serde_json::Value> {
        texts
            .into_iter()
            .map(|t| serde_json::from_str(&t.unwrap()).unwrap())
            .collect()
    };
    // `assert_equal [metadata], ...pluck(:metadata)`: the pluck is the stored value itself.
    check("L1032#0", &parsed(plucked));
    check("L1032#0", &parsed(vec![own]));
}

/// `Company.first` and `5.times { company.contracts.create! }`.
async fn company_with_five_contracts(tx: &Transaction<'_>, scope: Option<[i64; 2]>) -> Company {
    let company = match scope {
        Some(ids) => {
            Company::filter(Company::id.in_list(ids.map(Id::new)))
                .order(Company::id.asc())
                .first()
                .on(tx)
                .await
        }
        None => {
            Company::query()
                .order(Company::id.asc())
                .first()
                .on(tx)
                .await
        }
    }
    .unwrap()
    .unwrap();
    for _ in 0..5 {
        Contract::new()
            .set(Contract::company_id, company.id)
            .create()
            .on(tx)
            .await
            .unwrap();
    }
    company
}

fn sorted(ids: Vec<Id<Company>>) -> Vec<i64> {
    let mut ids: Vec<i64> = ids.into_iter().map(Id::into_inner).collect();
    ids.sort_unstable();
    ids
}

#[tokio::test]
async fn calculations__test_ids_on_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query()
        .order(Company::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    Contract::new()
        .set(Contract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ids = company.related(Company::contracts).ids().on(&tx).await;
    check("L1106", &ids);
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `loaded_companies.ids` is a pluck of the key from the loaded rows. Rails sorts both sides.
    let loaded = Company::query().load().on(&tx).await.unwrap();
    let (ids, sql) = capture(async { loaded.pluck(Company::id) }).await;
    check("L1112", &sql.statements.len());
    check("L1112#0/0:assert_equal", &sorted(ids.unwrap()));
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scoped = [Id::<Company>::new(1), Id::new(2)];
    let loaded = Company::filter(Company::id.in_list(scoped))
        .load()
        .on(&tx)
        .await
        .unwrap();
    let (ids, sql) = capture(async { loaded.pluck(Company::id) }).await;
    check("L1121", &sql.statements.len());
    check("L1121#0/0:assert_equal", &sorted(ids.unwrap()));
}

#[tokio::test]
async fn calculations__test_ids_with_polymorphic_relation_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let part = ShipPart::new()
        .set(ShipPart::name, "has trinket")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Trinket::new()
        .set(Trinket::looter, TrinketLooter::from(part.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let joined = || ShipPart::query().joins(ShipPart::trinkets);
    check("L1151", &joined().ids().on(&tx).await);
    check_async("L1152", joined().ids_async().on(&tx).await).await;
}

#[tokio::test]
async fn calculations__test_ids_with_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    let ids = Company::query()
        .eager_load(Company::contracts)
        .ids()
        .on(&tx)
        .await;
    check("L1158", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    let ids = Company::query()
        .preload(Company::contracts)
        .ids()
        .on(&tx)
        .await;
    check("L1164", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    // `includes` without a reference to the table preloads, and `ids` reads no relation.
    let ids = Company::query()
        .includes(Company::contracts)
        .ids()
        .on(&tx)
        .await;
    check("L1170", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_non_primary_key_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.all.each { |company| company.update!(rating: rating += 1) }`.
    let mut rating = 1;
    for company in Company::query().all().on(&tx).await.unwrap() {
        rating += 1;
        company
            .change()
            .set(Company::rating, rating)
            .update()
            .on(&tx)
            .await
            .unwrap();
    }
    let mut companies = CompanyRow::query().all().on(&tx).await.unwrap();
    companies.sort_by_key(|company| company.rating);
    let expected: Vec<_> = companies.iter().map(|company| company.id).collect();
    let ids = CompanyRow::query()
        .includes(CompanyRow::comments)
        .order(CompanyRow::rating)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    // The ratings follow the order `Company.all` read the rows in, which on PostgreSQL is
    // the physical one (the recorded ids are `2, 1, 3, ..`): there the set is compared with the
    // recorded one, and the order with that of the ratings.
    match OracleDialect::current() {
        OracleDialect::Sqlite => {
            check("L1176#0", &expected);
            check("L1176#0", &ids);
        }
        OracleDialect::Postgres => {
            check_unordered("L1176#0", &ids);
            check_pair_equal("L1176#0", &expected, &ids);
        }
    }
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scoped = [1, 2];
    company_with_five_contracts(&tx, Some(scoped)).await;
    let ids = Company::filter(Company::id.in_list(scoped.map(Id::new)))
        .includes(Company::contracts)
        .ids()
        .on(&tx)
        .await;
    check("L1183", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_table_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query()
        .order(Company::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let contract = Contract::new()
        .set(Contract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `where("contracts.id" => ..)` references the table: an eager load.
    let ids = Company::query()
        .eager_load(Company::contracts)
        .filter(Contract::id.eq(contract.id))
        .ids()
        .on(&tx)
        .await;
    check("L1189", &ids);
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_includes_and_table_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query()
        .order(Company::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let contract = Contract::new()
        .set(Contract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = Company::query()
        .eager_load(Company::contracts)
        .filter(Contract::id.eq(contract.id))
        .load()
        .on(&tx)
        .await
        .unwrap();
    // The rows carry their contracts, and `pluck` is for plain rows: the ids are read from the records.
    let (ids, sql) =
        capture(async { loaded.records().iter().map(|c| c.id).collect::<Vec<_>>() }).await;
    check("L1196", &sql.statements.len());
    check("L1196#0/0:assert_equal", &ids);
}

#[tokio::test]
async fn calculations__test_ids_with_includes_limit_and_empty_result() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = || Topic::query().includes(Topic::replies);
    check("L1202", &topics().limit(0).ids().on(&tx).await);
    let contradiction = topics()
        .limit(1)
        .filter(raw::condition("0 = 1"))
        .ids()
        .on(&tx)
        .await;
    check("L1203", &contradiction);
}

#[tokio::test]
async fn calculations__test_ids_with_includes_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |offset| {
        Topic::query()
            .includes(Topic::replies)
            .order(Topic::id.asc())
            .offset(offset)
            .ids()
            .on(&tx)
    };
    check("L1207", &ids(4).await);
    check("L1208", &ids(5).await);
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_limit_and_empty_result() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = || Topic::query().includes(Topic::replies);
    let limit_zero = topics().limit(0).pluck(Topic::id).on(&tx).await;
    check("L1212", &limit_zero);
    let contradiction = topics()
        .limit(1)
        .filter(raw::condition("0 = 1"))
        .pluck(Topic::id)
        .on(&tx)
        .await;
    check("L1213", &contradiction);
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |offset| {
        Topic::query()
            .includes(Topic::replies)
            .order(Topic::id.asc())
            .offset(offset)
            .select(Topic::id)
            .all()
            .on(&tx)
    };
    check("L1217", &ids(4).await);
    check("L1218", &ids(5).await);
}

/// `Reply.includes(:topic).order(:id)`: the replies (STI `type`), the parent joined under its
/// own name because the table is the replies' own.
fn replies_with_parent() -> Query<Reply, (Reply, loco_orm::scope::Opt<ParentTopic>)> {
    Reply::filter(Reply::type_.eq("Reply"))
        .left_join_alias::<ParentTopic, _, _>(Reply::topic)
        .order(Reply::id.asc())
}

#[tokio::test]
async fn calculations__test_pluck_with_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics: [:id]`, `topics: :id` and `:"topics.id"` all name the root table's own `id`; a
    // typed column has the one spelling.
    for line in [1222, 1223, 1224] {
        let ids = replies_with_parent()
            .select((Reply::id, Reply::id))
            .all()
            .on(&tx)
            .await;
        check(&format!("L{line}"), &ids);
    }
}

#[tokio::test]
async fn calculations__test_pluck_with_join_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic: [:id]`, `topic: :id` and `:"topic.id"` name the joined parent's `id`; the alias
    // column is the one typed spelling.
    for line in [1228, 1229, 1230] {
        let ids = replies_with_parent()
            .select((Reply::id, ParentTopic::col(Topic::id)))
            .all()
            .on(&tx)
            .await;
        check(&format!("L{line}"), &ids);
    }
}

use loco_orm_conformance::fixtures::companies as company_fixtures;

/// `Account.belongs_to :another_firm, class_name: "Firm", foreign_key: "firm_id"`.
#[model(table_name = "accounts")]
#[belongs_to(another_firm: Company, foreign_key = firm_id)]
pub struct AnotherFirmAccount {
    pub id: Id<AnotherFirmAccount>,
    pub firm_id: Option<Id<Company>>,
}

/// `c[companies(:label)]` of a count grouped by an association: the count of the group whose key
/// is that company.
fn counted_for(counts: &[(Option<Company>, i64)], company: &Company) -> Option<i64> {
    counts
        .iter()
        .find(|(key, _)| key.as_ref() == Some(company))
        .map(|(_, count)| *count)
}

#[tokio::test]
async fn calculations__test_should_group_by_summed_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `group(:firm).sum`: `group_by_relation` answers counts only, so the sums are by foreign key and are
    // looked up by the key of the firm; that the hash is keyed by records is left out.
    let c = Account::query()
        .group(Account::firm_id)
        .sum(Account::credit_limit)
        .on(&tx)
        .await
        .unwrap();
    for (line, label) in [
        ("L490", company_fixtures::FIRST_FIRM),
        ("L491", company_fixtures::RAILS_CORE),
        ("L492", company_fixtures::FIRST_CLIENT),
    ] {
        let firm = Company::find(Id::new(label)).on(&tx).await.unwrap();
        check(line, &c.get(&Some(firm.id)));
    }
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_association_with_invalid_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = Account::query()
        .group_by_relation(Account::firm)
        .on(&tx)
        .await
        .unwrap();
    for (line, label) in [
        ("L562", company_fixtures::FIRST_FIRM),
        ("L563", company_fixtures::RAILS_CORE),
        ("L564", company_fixtures::FIRST_CLIENT),
    ] {
        let firm = Company::find(Id::new(label)).on(&tx).await.unwrap();
        check(line, &counted_for(&c, &firm));
    }
}

#[tokio::test]
async fn calculations__test_should_calculate_grouped_association_with_foreign_key_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let c = AnotherFirmAccount::query()
        .group_by_relation(AnotherFirmAccount::another_firm)
        .on(&tx)
        .await
        .unwrap();
    for (line, label) in [
        ("L580", company_fixtures::FIRST_FIRM),
        ("L581", company_fixtures::RAILS_CORE),
        ("L582", company_fixtures::FIRST_CLIENT),
    ] {
        let firm = Company::find(Id::new(label)).on(&tx).await.unwrap();
        check(line, &counted_for(&c, &firm));
    }
}

/// `[:unread, :reading, :read]`, the names `where("books.last_read": ..)` is given.
const READ_STATES: [LastRead; 3] = [LastRead::Unread, LastRead::Reading, LastRead::Read];

#[tokio::test]
async fn calculations__test_pluck_without_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.order(:id).limit(1).pluck` reads every column, `status` (an integer enum) as
    // its name. The typed select takes eight columns a tuple, so the ten are two nested
    // tuples, flattened to Rails' one row.
    let rows = EnCompany::query()
        .order(EnCompany::id.asc())
        .limit(1)
        .select((
            (
                EnCompany::id,
                EnCompany::type_,
                EnCompany::firm_id,
                EnCompany::firm_name,
                EnCompany::name,
            ),
            (
                EnCompany::client_of,
                EnCompany::rating,
                EnCompany::account_id,
                EnCompany::description,
                EnCompany::status,
            ),
        ))
        .all()
        .on(&tx)
        .await;
    check(
        "L930",
        &rows.map(|rows| rows.iter().map(|row| flat(row.ser())).collect::<Vec<_>>()),
    );
}

/// `[[a, b], [c, d]]` as `[a, b, c, d]`: the nested tuples of a wide select as one row.
fn flat(nested: serde_json::Value) -> serde_json::Value {
    match nested {
        serde_json::Value::Array(parts) => serde_json::Value::Array(
            parts
                .into_iter()
                .flat_map(|part| match part {
                    serde_json::Value::Array(inner) => inner,
                    other => vec![other],
                })
                .collect(),
        ),
        other => other,
    }
}

#[tokio::test]
async fn calculations__test_pluck_type_cast_with_conflict_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.last_read` is a date and `books.last_read` an integer enum: each plucked
    // column keeps its own type, the second reads back as the enum's name.
    let actual = EnAuthorAddress::query()
        .joins(EnAuthorAddress::author)
        .joins(EnAuthor::topics)
        .joins(EnAuthor::books)
        .filter(EnBook::last_read.in_list(READ_STATES))
        .order(EnBook::last_read.asc())
        .select((EnTopic::last_read, EnBook::last_read))
        .all()
        .on(&tx)
        .await;
    check("L955", &actual);
}

#[tokio::test]
async fn calculations__test_pluck_type_cast_with_joins_without_table_name_qualified_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `AuthorAddress.joins(author: :books)`: the bare `format` and `last_read` are the books'.
    let actual = EnAuthorAddress::query()
        .joins(EnAuthorAddress::author)
        .joins(EnAuthor::books)
        .filter(EnBook::last_read.in_list(READ_STATES))
        .order(EnBook::last_read.asc())
        .select((EnBook::format, EnBook::last_read))
        .all()
        .on(&tx)
        .await;
    check("L980", &actual);
}

#[tokio::test]
async fn calculations__test_pluck_type_cast_with_left_joins_without_table_name_qualified_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let actual = EnAuthorAddress::query()
        .left_joins(EnAuthorAddress::author)
        .left_joins(EnAuthor::books)
        .filter(EnBook::last_read.in_list(READ_STATES))
        .order(EnBook::last_read.asc())
        .select((EnBook::format, EnBook::last_read))
        .all()
        .on(&tx)
        .await;
    check("L980", &actual);
}

#[tokio::test]
async fn calculations__test_pluck_type_cast_with_eager_load_without_table_name_qualified_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `eager_load` pluck reads the same LEFT OUTER JOINs; no records are built.
    let actual = EnAuthorAddress::query()
        .eager_load(EnAuthorAddress::author.eager_load(EnAuthor::books))
        .filter(EnBook::last_read.in_list(READ_STATES))
        .order(EnBook::last_read.asc())
        .pluck((EnBook::format, EnBook::last_read))
        .on(&tx)
        .await;
    check("L980", &actual);
}

// ---- the async rows (unit DT, D235) ------------------------------------------------------------
//
// `assert_async_equal` first asserts the result is an `ActiveRecord::Promise` (`#0`) and then its
// value (`#1`). A query is a future already (SPEC §4.8): the flag is type-guaranteed, the value
// is what the awaited query returns.

#[tokio::test]
async fn calculations__test_async_pluck_none_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut promise = Topic::query()
        .none()
        .select(Topic::id)
        .load_async()
        .on(&tx)
        .await
        .unwrap();
    check("L919#0", &promise.is_async());
    check("L919#1", promise.get().await.unwrap());
}

#[tokio::test]
async fn calculations__test_ids_async_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `loaded_companies.ids` reads the loaded rows; `async_ids` sends its own statement whether or not the
    // relation is loaded (the recorded one of L1128).
    let companies = Company::query().order(Company::id.asc());
    let loaded = companies.clone().load().on(&tx).await.unwrap();
    let (ids, none) = capture(async { loaded.pluck(Company::id) }).await;
    let (promised, sql) = capture(async {
        let mut promise = companies.ids_async().on(&tx).await?;
        Ok::<_, loco_orm::Error>((promise.is_async(), promise.get().await.cloned()))
    })
    .await;
    let (is_async, asked) = promised.unwrap();
    check("L1128#0", &(is_async && none.statements.is_empty()));
    check("L1128#1", &ids);
    check("L1128#1", &asked.unwrap());
    check_sql("L1128#1", &sql);
}

// `topics` read a second time as Rails' own join alias for `Topic.joins(:replies)`.
loco_orm::alias!(RepliesTopics = Reply as "replies_topics");

#[tokio::test]
async fn calculations__test_pluck_with_hash_argument_with_multiple_tables() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails' three spellings of the table-keyed pluck are one typed select of columns
    // from both sides of the join.
    for line in [1060, 1061, 1062] {
        let rows = Post::query()
            .joins(Post::comments)
            .order((Post::id.asc(), Comment::id.asc()))
            .limit(3)
            .select((Post::id, Comment::id, Comment::body))
            .all()
            .on(&tx)
            .await;
        check(&format!("L{line}"), &rows);
    }
}

#[tokio::test]
async fn calculations__test_pluck_with_qualified_name_on_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `pluck("topics.id", "replies.id")` before and after `topics.load`: the typed select reads
    // the same columns either way.
    let topics = Topic::query()
        .join_alias::<RepliesTopics, _, _>(Topic::replies)
        .order(Topic::id.asc());
    let pluck = || {
        topics
            .clone()
            .select((Topic::id, RepliesTopics::col(Reply::id)))
            .all()
            .on(&tx)
    };
    unchecked(
        "L1317",
        &["refute_predicate"],
        "a query holds no rows, so it is never loaded",
    );
    check("L1318", &pluck().await);
    let loaded = topics.clone().load().on(&tx).await.unwrap();
    check_held("L1322", &["assert_predicate"], loaded.loaded());
    // Rails plucks a column of a joined table with a statement, loaded or not.
    check("L1323", &pluck().await);
}

#[tokio::test]
async fn calculations__test_pluck_columns_with_same_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Topic::query()
        .join_alias::<RepliesTopics, _, _>(Topic::replies)
        .order(Topic::id.asc())
        .select((Topic::title, RepliesTopics::col(Reply::title)))
        .all()
        .on(&tx)
        .await;
    check("L1330", &rows);
}
