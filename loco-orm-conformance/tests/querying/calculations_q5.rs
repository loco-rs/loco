//! `calculations_test.rb`: unit Q5 (D172).

use loco_orm_conformance::ar::assoc::q5b::{CompanyN, ContractN};
use loco_orm_conformance::ar::assoc::{Account, Company, Contract};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

/// `Account.where("companies.name != 'Summit'").references(:companies).includes(:firm)`: a
/// left join, because the condition reads the included table.
fn not_summit() -> Query<Account, (Account, loco_orm::scope::Opt<Company>)> {
    Account::query()
        .left_joins(Account::firm)
        .filter(Company::name.ne("Summit"))
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_field_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let max = not_summit()
        .select(max(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L148", &max);
    // `assert_async_equal` records the async flag, then the value; the value is the same call.
    check("L149#1", &max);
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_arel_attribute_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let max = not_summit()
        .select(max(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L153", &max);
}

/// `Company.create!(name: "test", contracts: [Contract.new(developer_id: 7)])`.
async fn company_with_contract(tx: &Transaction<'_>) {
    let company = CompanyN::new()
        .set(CompanyN::name, "test")
        .create()
        .on(tx)
        .await
        .unwrap();
    ContractN::new()
        .set(ContractN::company_id, company.id)
        .set(ContractN::developer_id, 7)
        .create()
        .on(tx)
        .await
        .unwrap();
}

fn with_contracts() -> Query<CompanyN, (CompanyN, loco_orm::scope::Opt<ContractN>)> {
    CompanyN::query().left_joins(CompanyN::contracts)
}

#[tokio::test]
async fn calculations__test_maximum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let max = with_contracts()
        .select(max(ContractN::developer_id))
        .one()
        .on(&tx)
        .await;
    check("L868", &max);
}

#[tokio::test]
async fn calculations__test_minimum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let min = with_contracts()
        .select(min(ContractN::developer_id))
        .one()
        .on(&tx)
        .await;
    check("L874", &min);
}

#[tokio::test]
async fn calculations__test_sum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let total = with_contracts()
        .select(sum(ContractN::developer_id))
        .one()
        .on(&tx)
        .await;
    check("L880", &total);
}

#[tokio::test]
async fn calculations__test_pluck_in_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::query().first().on(&tx).await.unwrap().unwrap();
    Contract::new()
        .set(Contract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let plucked = company
        .related(Company::contracts)
        .select(Contract::id)
        .all()
        .on(&tx)
        .await;
    check("L1003", &plucked);
}

#[tokio::test]
async fn calculations__test_should_count_scoped_select() {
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
    let n = Account::query()
        .select(count_of(Account::credit_limit))
        .one()
        .on(&tx)
        .await;
    check("L657", &n);
}
