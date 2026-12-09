//! Unit RR (D219): the `alias_attribute` rows of `calculations_test.rb` and `relation/where_test.rb`,
//! and the virtual-attribute rows of `relation/select_test.rb` / `relation_test.rb`.
//!
//! `alias_attribute :available_credit, :credit_limit` is a second const of the column
//! (`AliasedAccount::available_credit`, guide §68): the SQL names the real column.
use loco_orm_conformance::ar::assoc::q3::{AliasedAccount, AliasedTopic};
use loco_orm_conformance::ar::ms::MsCompany;
use loco_orm_conformance::ar::rr::{EnsureRoundTrip, ReadonlyP, RrCastPost};
use loco_orm::types::Attr;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::{known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

const ACCOUNTS: &[&str] = &["companies", "accounts", "topics"];

#[tokio::test]
async fn calculations__test_should_resolve_aliased_attributes() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Account.sum(:available_credit)`
    let total = AliasedAccount::query()
        .sum(AliasedAccount::available_credit, &tx)
        .await;
    check("L91", &total);
}

#[tokio::test]
async fn calculations__test_count_with_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Account.count(:available_credit)`: the rows whose `credit_limit` is not NULL.
    let counted = AliasedAccount::query()
        .select(count_of(AliasedAccount::available_credit))
        .one(&tx)
        .await;
    check("L719", &counted);
}

#[tokio::test]
async fn calculations__test_pluck_on_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Topic.order(:id).pluck(:heading).first`
    let first = AliasedTopic::query()
        .order_by(AliasedTopic::id)
        .select(AliasedTopic::heading)
        .first(&tx)
        .await;
    check("L1007", &first);
}

#[tokio::test]
async fn relation__where__test_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    // `Topic.where(heading: ..)` and `Topic.where(title: ..)`: the same statement.
    let by_alias = AliasedTopic::filter(AliasedTopic::heading.eq("The First Topic"));
    let by_column = AliasedTopic::filter(AliasedTopic::title.eq("The First Topic"));
    check("L370#0", &by_alias.to_sql_inline(tx.dialect()));
    check("L370#0", &by_column.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    let companies = MsCompany::query()
        .order_by(MsCompany::id.asc())
        .limit(3)
        .load(&tx)
        .await
        .unwrap();
    // `assert_queries_count(0) { companies.pluck(:new_name) }`
    let (names, sql) = capture(async { companies.pluck(MsCompany::new_name) }).await;
    check("L1414/0:assert_equal", &names.unwrap());
    check("L1414/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_aliased_attribute() {
    let cx = Cx::new(ACCOUNTS).await;
    let tx = cx.tx().await;
    let companies = MsCompany::query()
        .order_by(MsCompany::id.asc())
        .limit(3)
        .load(&tx)
        .await
        .unwrap();
    // `assert_no_queries { companies.pick(:new_name) }`
    let (name, sql) = capture(async { companies.pick(MsCompany::new_name) }).await;
    check("L1471/0:assert_equal", &name.unwrap());
    check("L1471/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn relation__select__test_aliased_select_using_as_with_joins_and_includes() {
    if gap("string-select-alias") {
        return;
    }
    unreachable!("known gap: string-select-alias");
}

#[tokio::test]
async fn relation__select__test_aliased_select_not_using_as_with_joins_and_includes() {
    if gap("string-select-alias") {
        return;
    }
    unreachable!("known gap: string-select-alias");
}

#[tokio::test]
async fn relation__test_update_all_goes_through_normal_type_casting() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `UpdateAllTestModel.update_all(body: "value from user", type: nil)` then
    // `UpdateAllTestModel.first.body`: the value is cast, then serialized by the user type;
    // the read deserializes it.
    let (first, sql) = capture(async {
        RrCastPost::query()
            .all_rows()
            .change()
            .body(Attr::<EnsureRoundTrip>::cast("value from user").unwrap().unwrap())
            .type_(None)
            .update_all(&tx)
            .await
            .unwrap();
        RrCastPost::query().order_by(RrCastPost::id).first(&tx).await
    })
    .await;
    check("L446", &first.unwrap().and_then(|p| p.body).map(|b| b.0));
    check_sql("L446", &sql);
}

#[tokio::test]
async fn relations__test_find_with_readonly_option() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    // `Developer.all.readonly.each { |d| assert_predicate d, :readonly? }`
    let frozen = Developer::query()
        .order_by(Developer::id)
        .readonly()
        .all(&tx)
        .await
        .unwrap();
    for (at, developer) in frozen.iter().enumerate() {
        check(&format!("L619#{at}"), &developer.readonly_p());
    }
}
