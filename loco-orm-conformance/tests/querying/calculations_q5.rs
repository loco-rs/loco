//! `calculations_test.rb`: unit Q5 (D172).

use loco_orm_conformance::ar::assoc::q5b::{CompanyN, ContractN};
use loco_orm_conformance::ar::assoc::{Account, Company, Contract};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

/// `Account.where("companies.name != 'Summit'").references(:companies).includes(:firm)`: a
/// left join, because the condition reads the included table.
macro_rules! not_summit {
    () => {
        Account::query()
            .eager_load(Account::firm)
            .filter(Company::name.ne("Summit"))
    };
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_field_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let greatest = not_summit!().maximum(Account::credit_limit).on(&tx).await;
    check("L148", &greatest);
    let promise = not_summit!().maximum_async(Account::credit_limit).on(&tx);
    check_async("L149", promise.await).await;
}

#[tokio::test]
async fn calculations__test_should_get_maximum_of_arel_attribute_with_include() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let greatest = not_summit!().maximum(Account::credit_limit).on(&tx).await;
    check("L153", &greatest);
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

#[tokio::test]
async fn calculations__test_maximum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let greatest = CompanyN::query()
        .eager_load(CompanyN::contracts)
        .maximum(ContractN::developer_id)
        .on(&tx)
        .await;
    check("L868", &greatest);
}

#[tokio::test]
async fn calculations__test_minimum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let least = CompanyN::query()
        .eager_load(CompanyN::contracts)
        .minimum(ContractN::developer_id)
        .on(&tx)
        .await;
    check("L874", &least);
}

#[tokio::test]
async fn calculations__test_sum_with_not_auto_table_name_prefix_if_column_included() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    company_with_contract(&tx).await;
    let total = CompanyN::query()
        .eager_load(CompanyN::contracts)
        .sum(ContractN::developer_id)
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
        .select(Account::credit_limit)
        .count_values()
        .on(&tx)
        .await;
    check("L657", &n);
}
