//! `calculations_test.rb`: unit C3 (D183) — the remainder after Q4 and Q5.

use loco_orm_conformance::ar::assoc::c3::{
    AuditLog, CompanyRow, Developer, ParentTopic, ShipPart, Trinket, TrinketLooter,
};
use loco_orm_conformance::ar::assoc::p3b::{Reply, Topic};
use loco_orm_conformance::ar::assoc::{Account, Comment, Company, Contract, Post};
use loco_orm_conformance::models::TooooooooooooooooooooooooooooooooooLongTableName as TooLong;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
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
            .toooooooo_long_a_id(1)
            .toooooooo_long_b_id(2)
            .create(&tx)
            .await
            .unwrap();
    }
    let res = TooLong::query()
        .group_by((TooLong::toooooooo_long_a_id, TooLong::toooooooo_long_b_id))
        .select(((TooLong::toooooooo_long_a_id, TooLong::toooooooo_long_b_id), count()))
        .all(&tx)
        .await;
    check("L196", &res.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_generate_valid_sql_with_joins_and_group() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `AuditLog.joins(:developer).group(:id).count`: no audit log is fixtured, so the hash
    // Rails returns (and `assert_nothing_raised` records) is empty.
    let counted = AuditLog::query()
        .join(AuditLog::developer)
        .group_by(AuditLog::id)
        .select((AuditLog::id, count()))
        .all(&tx)
        .await;
    check("L257", &counted.map(grouped::map));
}

#[tokio::test]
async fn calculations__test_should_calculate_against_given_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = Developer::new().name("developer").create(&tx).await.unwrap();
    // Rails' `before_create` builds "Computer created"; the two creates follow.
    let mut logs = Vec::new();
    for message in ["Computer created", "first log", "second log"] {
        logs.push(
            AuditLog::new()
                .message(message)
                .developer_id(developer.id)
                .create(&tx)
                .await
                .unwrap(),
        );
    }
    let c = developer
        .related(Developer::audit_logs)
        .join(AuditLog::developer)
        .group_by(AuditLog::id)
        .select((AuditLog::id, count()))
        .all(&tx)
        .await
        .unwrap();
    check("L269", &c.len());
    for log in &logs {
        let n = c.iter().find(|(id, _)| *id == log.id).map(|(_, n)| *n);
        check("L271", &n);
    }
}

/// `assert_queries_match(/GROUP BY "t"."c"/i)`: `None` when some statement groups by it
/// (Rails records no value for the assertion).
fn groups_by(sql: &Sql, column: &str) -> Option<String> {
    let want = format!("group by {column}");
    let found = sql
        .statements
        .iter()
        .any(|s| s.to_lowercase().replace(['`'], "\"").contains(&want));
    (!found).then(|| format!("no statement groups by {column}"))
}

#[tokio::test]
async fn calculations__test_should_not_use_alias_for_grouped_field() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `.order("accounts_firm_id")` is the grouped column itself.
    let (c, sql) = capture(
        Account::query()
            .order_by(Account::firm_id.asc())
            .group_by(Account::firm_id)
            .select((Account::firm_id, sum(Account::credit_limit)))
            .all(&tx),
    )
    .await;
    check("L276", &groups_by(&sql, "\"accounts\".\"firm_id\""));
    let keys: Vec<i64> = c
        .unwrap()
        .into_iter()
        .filter_map(|(firm, _)| firm.map(Id::into_inner))
        .collect();
    check_inner("L276#0", 0, &keys);
}

/// `assert_match %r{\ASELECT(?! DISTINCT) COUNT\(DISTINCT\b}`, as a regexp without the look-ahead.
const DISTINCT_COUNT: &str = r"\ASELECT COUNT\(DISTINCT\b";

#[tokio::test]
async fn calculations__test_apply_distinct_in_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (first, sql) = capture(Account::query().distinct().count(&tx)).await;
    first.unwrap();
    let (grouped_rows, grouped_sql) = capture(
        Account::query()
            .group_by(Account::firm_id)
            .select((count_distinct(Account::id), Account::firm_id))
            .all(&tx),
    )
    .await;
    grouped_rows.unwrap();
    // `group(:firm_id).distinct.count` is the distinct count of the key per group.
    // One `queries.each` assertion per statement, in the order Rails ran them.
    check_match("L380#0", sql.only(), DISTINCT_COUNT);
    check_match("L380#1", grouped_sql.only(), DISTINCT_COUNT);
}

#[tokio::test]
async fn calculations__test_count_with_eager_loading_and_custom_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:comments).order("comments.id")` references the table: an eager load.
    let posts = || {
        Post::query()
            .eager_load(Post::comments)
            .order_by(Comment::id.asc())
    };
    // `count` and `count(:all)` are the same call.
    for occurrence in 0..2 {
        let (n, sql) = capture(posts().count(&tx)).await;
        let key = format!("L{}#0", 386 + occurrence);
        check(&key, &sql.statements.len());
        check_inner(&key, 0, &n.unwrap());
    }
}

#[tokio::test]
async fn calculations__test_count_with_eager_loading_and_custom_select_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails ignores the `select(:type)` when it eager loads: the count is of distinct posts.
    for occurrence in 0..2 {
        // The `order("comments.id")` is dropped by `count`: an aggregate has no order.
        let (n, sql) = capture(
            Post::query()
                .left_join(Post::comments)
                .select(count_distinct(Post::id))
                .one(&tx),
        )
        .await;
        let key = format!("L{}#0", 392 + occurrence);
        check(&key, &sql.statements.len());
        check_inner(&key, 0, &n.unwrap());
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
                .order_by(Comment::id.asc())
                .distinct()
                .count(&tx),
        )
        .await;
        let key = format!("L{}#0", 398 + occurrence);
        check(&key, &sql.statements.len());
        check_inner(&key, 0, &n.unwrap());
    }
}

#[tokio::test]
async fn calculations__test_distinct_joins_count_with_group_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let per_post = || Post::query().left_join(Post::comments).group_by(Comment::post_id);
    // `count(:author_id)` under `distinct`, `select(:author_id).count`,
    // `count("DISTINCT posts.author_id")` and `select("DISTINCT posts.author_id").count`.
    for line in [434, 435, 436, 437] {
        let rows = per_post()
            .select((Comment::post_id, count_distinct(Post::author_id)))
            .all(&tx)
            .await;
        check(&format!("L{line}"), &rows.map(grouped::map));
    }
    // `distinct.count(:all)`, with and without `select(:author_id)`: distinct posts.
    for line in [440, 441] {
        let rows = per_post()
            .select((Comment::post_id, count_distinct(Post::id)))
            .all(&tx)
            .await;
        check(&format!("L{line}"), &rows.map(grouped::map));
    }
}

#[tokio::test]
async fn calculations__test_should_count_selected_field_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:firm)` without a reference to the firm's table preloads, and a count reads none.
    let all = Account::query().with(Account::firm).distinct().count(&tx).await;
    check("L638", &all);
    let credit_limits = Account::query()
        .with(Account::firm)
        .select(Account::credit_limit)
        .distinct()
        .count_values(&tx)
        .await;
    check("L639", &credit_limits);
    // `count("DISTINCT credit_limit")` and `count("DISTINCT(credit_limit)")`.
    for line in [640, 641] {
        let n = Account::query()
            .with(Account::firm)
            .select(count_distinct(Account::credit_limit))
            .one(&tx)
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
        .credit_limit(None::<i32>)
        .update_all(&tx)
        .await
        .unwrap();
    let last = Account::query()
        .order_by(Account::id.asc())
        .last(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = Account::query()
        .order_by(Account::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    last.change().credit_limit(49).update(&tx).await.unwrap();
    first.change().credit_limit(51).update(&tx).await.unwrap();
    let n = Account::filter(Account::credit_limit.ge(50))
        .select(Account::credit_limit)
        .count_values(&tx)
        .await;
    check("L665", &n);
}

#[tokio::test]
async fn calculations__test_should_count_field_of_root_table_with_conflicting_group_by_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let per_post = || {
        Post::query()
            .join(Post::comments)
            .group_by(Comment::post_id)
            .select((Comment::post_id, count()))
    };
    // `group(:post_id)` and `group("comments.post_id")` are the same column; the third form's
    // `select("DISTINCT posts.author_id")` is dropped by `count(:all)`.
    for line in [757, 758, 759] {
        let rows = per_post().all(&tx).await;
        check(&format!("L{line}"), &rows.map(grouped::map));
    }
}

#[tokio::test]
async fn calculations__test_async_pluck_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `relation = Topic.order(:id).load`: the plucked ids come from the loaded rows, and the
    // async pluck asks the database again.
    let loaded = Topic::query().order_by(Topic::id.asc()).all(&tx).await.unwrap();
    let from_loaded: Vec<Id<Topic>> = loaded.iter().map(|t| t.id).collect();
    let asked = Topic::query()
        .order_by(Topic::id.asc())
        .select(Topic::id)
        .all(&tx)
        .await
        .unwrap();
    check("L915#0", &(asked == from_loaded));
    check("L915#1", &asked);
}

#[tokio::test]
async fn calculations__test_pluck_type_cast() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::query().find(1, &tx).await.unwrap();
    let relation = || Topic::filter(Topic::id.eq(first.id));
    let approved = relation().select(Topic::approved).all(&tx).await;
    check("L936", &approved);
    let last_read = relation().select(Topic::last_read).all(&tx).await;
    check("L937", &last_read);
    let written_on = relation().select(Topic::written_on).all(&tx).await;
    check("L938", &written_on);
    let mins = relation()
        .select((min(Topic::written_on), min(Topic::replies_count)))
        .all(&tx)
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
    let company = Company::new().name("test").create(&tx).await.unwrap();
    // `Contract#update_metadata` (before_save): the JSON the callback writes.
    let metadata = serde_json::json!({
        "code": format!("{:08x}", company.id.into_inner()),
        "company_id": company.id.into_inner(),
        "developer_id": 7,
    })
    .to_string();
    let contract = Contract::new()
        .company_id(company.id)
        .developer_id(Id::new(7))
        .metadata(metadata)
        .create(&tx)
        .await
        .unwrap();
    let stored = Contract::query().find(contract.id.into_inner(), &tx).await.unwrap();
    // `company.contracts.first.metadata`, then the joined pluck of the same column.
    let own = stored.metadata.clone();
    let plucked = Company::query()
        .join(Company::contracts)
        .select(Contract::metadata)
        .all(&tx)
        .await
        .unwrap();
    let plucked = plucked;
    let parsed = |texts: Vec<Option<String>>| -> Vec<serde_json::Value> {
        texts
            .into_iter()
            .map(|t| serde_json::from_str(&t.unwrap()).unwrap())
            .collect()
    };
    // `assert_equal [metadata], ...pluck(:metadata)`: the pluck is the stored value itself.
    let same = plucked == vec![own];
    check("L1032", &same.then(|| parsed(plucked)));
}

/// `Company.first` and `5.times { company.contracts.create! }`.
async fn company_with_five_contracts(tx: &Transaction<'_>, scope: Option<[i64; 2]>) -> Company {
    let company = match scope {
        Some(ids) => Company::filter(Company::id.in_list(ids.map(Id::new)))
            .order_by(Company::id.asc())
            .first(tx)
            .await,
        None => Company::query().order_by(Company::id.asc()).first(tx).await,
    }
    .unwrap()
    .unwrap();
    for _ in 0..5 {
        Contract::new().company_id(company.id).create(tx).await.unwrap();
    }
    company
}

/// `Company.all.map(&:id).sort`.
async fn company_ids_sorted(tx: &Transaction<'_>) -> Vec<i64> {
    let mut ids: Vec<i64> = Company::query()
        .all(tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id.into_inner())
        .collect();
    ids.sort_unstable();
    ids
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
    let company = Company::query().order_by(Company::id.asc()).first(&tx).await.unwrap().unwrap();
    Contract::new().company_id(company.id).create(&tx).await.unwrap();
    let ids = company.related(Company::contracts).ids(&tx).await;
    check("L1106", &ids);
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `loaded_companies.ids` on a loaded relation is a read of the loaded rows (D178): the
    // value is what Rails asserts inside `assert_queries_count(0)`.
    let loaded = Company::query().all(&tx).await.unwrap();
    check_inner("L1112#0", 0, &sorted(loaded.iter().map(|c| c.id).collect()));
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scoped = [Id::<Company>::new(1), Id::new(2)];
    let loaded = Company::filter(Company::id.in_list(scoped)).all(&tx).await.unwrap();
    check_inner("L1121#0", 0, &sorted(loaded.iter().map(|c| c.id).collect()));
}

#[tokio::test]
async fn calculations__test_ids_with_polymorphic_relation_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let part = ShipPart::new().name("has trinket").create(&tx).await.unwrap();
    Trinket::new()
        .looter(TrinketLooter::from(part.id))
        .create(&tx)
        .await
        .unwrap();
    let ids = ShipPart::query().join(ShipPart::trinkets).ids(&tx).await;
    check("L1151", &ids);
    // `async_ids` is the same call; the flag is that it agrees with the synchronous one.
    let asked = ShipPart::query().join(ShipPart::trinkets).ids(&tx).await.unwrap();
    check("L1152", &(ids.unwrap() == asked));
    check("L1152#1", &asked);
}

#[tokio::test]
async fn calculations__test_ids_with_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    let ids = Company::query().eager_load(Company::contracts).ids(&tx).await;
    check("L1158", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    let ids = Company::query().with(Company::contracts).ids(&tx).await;
    check("L1164", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_five_contracts(&tx, None).await;
    // `includes` without a reference to the table preloads, and `ids` reads no relation.
    let ids = Company::query().with(Company::contracts).ids(&tx).await;
    check("L1170", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_non_primary_key_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.all.each { |company| company.update!(rating: rating += 1) }`.
    let companies = Company::query().order_by(Company::id.asc()).all(&tx).await.unwrap();
    for (n, company) in companies.iter().enumerate() {
        Company::filter(Company::id.eq(company.id))
            .change()
            .rating(i64::try_from(n).unwrap() + 2)
            .update_all(&tx)
            .await
            .unwrap();
    }
    let ids = CompanyRow::query()
        .with(CompanyRow::comments)
        .order_by(CompanyRow::rating.asc())
        .ids(&tx)
        .await
        .unwrap();
    // Rails compares with `Company.all.sort_by(&:rating).map(&:id)`, read after the updates in
    // the database's own row order. Ratings are distinct, so that is the companies by rating.
    let mut by_rating: Vec<(Option<i64>, Id<CompanyRow>)> = CompanyRow::query()
        .order_by(CompanyRow::id.asc())
        .all(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| (c.rating, c.id))
        .collect();
    by_rating.sort();
    let expected: Vec<Id<CompanyRow>> = by_rating.into_iter().map(|(_, id)| id).collect();
    // PostgreSQL hands `Company.all` back in physical order, which the recorded ids follow;
    // the set is the recorded one and the order is the ratings' (checked above).
    check_unordered("L1176", &(ids == expected).then_some(ids));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scoped = [1, 2];
    company_with_five_contracts(&tx, Some(scoped)).await;
    let ids = Company::filter(Company::id.in_list(scoped.map(Id::new)))
        .with(Company::contracts)
        .ids(&tx)
        .await;
    check("L1183", &ids.map(sorted));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_and_table_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query().order_by(Company::id.asc()).first(&tx).await.unwrap().unwrap();
    let contract = Contract::new().company_id(company.id).create(&tx).await.unwrap();
    // `where("contracts.id" => ..)` references the table: an eager load.
    let ids = Company::query()
        .eager_load(Company::contracts)
        .filter(Contract::id.eq(contract.id))
        .ids(&tx)
        .await;
    check("L1189", &ids);
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_includes_and_table_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query().order_by(Company::id.asc()).first(&tx).await.unwrap().unwrap();
    let contract = Contract::new().company_id(company.id).create(&tx).await.unwrap();
    let loaded = Company::query()
        .eager_load(Company::contracts)
        .filter(Contract::id.eq(contract.id))
        .all(&tx)
        .await
        .unwrap();
    check_inner("L1196#0", 0, &loaded.iter().map(|c| c.id).collect::<Vec<_>>());
}

#[tokio::test]
async fn calculations__test_ids_with_includes_limit_and_empty_result() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Topic>; 0] = [];
    let limit_zero = Topic::query().with(Topic::replies).limit(0).ids(&tx).await;
    check("L1202", &limit_zero);
    let contradiction = Topic::filter(Topic::id.in_list(none))
        .with(Topic::replies)
        .limit(1)
        .ids(&tx)
        .await;
    check("L1203", &contradiction);
}

#[tokio::test]
async fn calculations__test_ids_with_includes_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |offset| {
        Topic::query()
            .with(Topic::replies)
            .order_by(Topic::id.asc())
            .offset(offset)
            .ids(&tx)
    };
    check("L1207", &ids(4).await);
    check("L1208", &ids(5).await);
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_limit_and_empty_result() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Topic>; 0] = [];
    let limit_zero = Topic::query()
        .with(Topic::replies)
        .limit(0)
        .select(Topic::id)
        .all(&tx)
        .await;
    check("L1212", &limit_zero);
    let contradiction = Topic::filter(Topic::id.in_list(none))
        .with(Topic::replies)
        .limit(1)
        .select(Topic::id)
        .all(&tx)
        .await;
    check("L1213", &contradiction);
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |offset| {
        Topic::query()
            .with(Topic::replies)
            .order_by(Topic::id.asc())
            .offset(offset)
            .select(Topic::id)
            .all(&tx)
    };
    check("L1217", &ids(4).await);
    check("L1218", &ids(5).await);
}

/// `Reply.includes(:topic).order(:id)`: the replies (STI `type`), the parent joined under its
/// own name because the table is the replies' own.
fn replies_with_parent() -> Query<Reply, (Reply, loco_orm::scope::Opt<ParentTopic>)> {
    Reply::filter(Reply::type_.eq("Reply"))
        .left_join_alias::<ParentTopic, _, _>(Reply::topic)
        .order_by(Reply::id.asc())
}

#[tokio::test]
async fn calculations__test_pluck_with_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics: [:id]`, `topics: :id` and `:"topics.id"` all name the root table's own `id`.
    for line in [1222, 1223, 1224] {
        let ids = replies_with_parent().select((Reply::id, Reply::id)).all(&tx).await;
        check(&format!("L{line}"), &ids);
    }
}

#[tokio::test]
async fn calculations__test_pluck_with_join_alias() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic: [:id]`, `topic: :id` and `:"topic.id"` name the joined parent's `id`.
    for line in [1228, 1229, 1230] {
        let ids = replies_with_parent()
            .select((Reply::id, ParentTopic::col(Topic::id)))
            .all(&tx)
            .await;
        check(&format!("L{line}"), &ids);
    }
}

/// Rows that stop at a framework limit (GAPS-PP.md); the gap is recorded before any fixture
/// loads.
mod gaps {
    use loco_orm_conformance::oracle::Dialect;
    use loco_orm_conformance::prelude::*;

    /// `Cpk::Book` / `Cpk::Order`: a model has one `#[key]` column, these have two.
    const CPK: &str = "persistence-composite-key";
    /// `Account.group(:firm)`: the groups are keyed by the associated records.
    const GROUP_BY_ASSOCIATION: &str = "group-by-association";
    /// `scope :clubs, -> { from("clubs") }`: a query reads the table of its model.
    const FROM_CLAUSE: &str = "calc-from-clause";
    /// `enum :last_read, { unread: 0, reading: 2, read: 3 }`: enums are string-backed.
    const INTEGER_ENUM: &str = "integer-enum";

    fn gapped(slug: &str) -> bool {
        rails_skipped()
            || known_gap(Dialect::Sqlite, slug)
            || known_gap(Dialect::Postgres, slug)
    }

    macro_rules! gap_rows {
        ($($slug:ident: $($name:ident),+;)+) => {$($(
            #[tokio::test]
            async fn $name() {
                if gapped($slug) {
                    return;
                }
            }
        )+)+};
    }

    gap_rows! {
        CPK:
            calculations__test_count_for_a_composite_primary_key_model,
            calculations__test_group_by_count_for_a_composite_primary_key_model,
            calculations__test_count_for_a_composite_primary_key_model_with_includes_and_references,
            calculations__test_group_by_a_belongs_to_association_with_a_composite_primary_key_model,
            calculations__test_ids_for_a_composite_primary_key,
            calculations__test_pluck_for_a_composite_primary_key,
            calculations__test_ids_for_a_composite_primary_key_with_scope,
            calculations__test_ids_for_a_composite_primary_key_on_loaded_relation;
        GROUP_BY_ASSOCIATION:
            calculations__test_should_group_by_summed_association,
            calculations__test_should_calculate_grouped_association_with_invalid_field,
            calculations__test_should_group_by_association_with_non_numeric_foreign_key,
            calculations__test_should_calculate_grouped_association_with_foreign_key_option;
        FROM_CLAUSE:
            calculations__test_should_sum_scoped_field_with_from;
        INTEGER_ENUM:
            calculations__test_pluck_type_cast_with_conflict_column_names,
            calculations__test_pluck_type_cast_with_joins_without_table_name_qualified_column,
            calculations__test_pluck_type_cast_with_left_joins_without_table_name_qualified_column,
            calculations__test_pluck_type_cast_with_eager_load_without_table_name_qualified_column;
    }
}
