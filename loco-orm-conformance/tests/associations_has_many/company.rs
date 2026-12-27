//! `Firm < Company` and `Client < Company` (`models/company.rb`): two classes of the table `companies`, with the
//! associations of `Firm` that `has_many_associations_test.rb` reads.
//!
//! `has_many` without a `foreign_key:` is over `firm_id`; `clients_of_firm` names its inverse, `Client#firm`, so it is
//! over that one's `client_of`.
use loco_orm::prelude::*;
use std::cell::RefCell;

/// The class names stored in `companies.type`.
#[db_enum]
pub enum CompanyType {
    #[stored("Firm")]
    Firm,
    #[stored("Agency")]
    Agency,
    #[stored("DependentFirm")]
    DependentFirm,
    #[stored("ExclusivelyDependentFirm")]
    ExclusivelyDependentFirm,
    #[stored("Client")]
    Client,
    #[stored("SpecialClient")]
    SpecialClient,
    #[stored("LargeClient")]
    LargeClient,
    #[stored("VerySpecialClient")]
    VerySpecialClient,
}

/// `Firm`, with its subclass `Agency`.
#[model(table_name = "companies", sti(column = type_, kinds = [CompanyType::Firm, CompanyType::Agency]))]
#[has_many(clients: Client, foreign_key = firm_id, dependent = delete, scope = |q| q.order(Client::id))]
#[has_many(plain_clients: Client, foreign_key = firm_id)]
#[has_many(clients_sorted_desc: Client, foreign_key = firm_id, scope = |q| q.order(Client::id.desc()))]
#[has_many(clients_ordered_by_name: Client, foreign_key = firm_id, scope = |q| q.order(Client::name))]
#[has_many(limited_clients: Client, foreign_key = firm_id, scope = |q| q.limit(1))]
#[has_many(clients_like_ms: Client, foreign_key = firm_id,
    scope = |q| q.filter(Client::name.eq("Microsoft")).order(Client::id))]
#[has_many(clients_like_ms_with_hash_conditions: Client, foreign_key = firm_id,
    scope = |q| q.filter(Client::name.eq("Microsoft")).order(Client::id))]
#[has_many(clients_of_firm: Client, foreign_key = client_of, scope = |q| q.order(Client::id))]
#[has_many(dependent_clients_of_firm: Client, foreign_key = client_of, dependent = delete,
    scope = |q| q.order(Client::id))]
#[has_many(exclusively_dependent_clients_of_firm: Client, foreign_key = client_of, dependent = delete_all,
    scope = |q| q.order(Client::id))]
#[has_many(clients_using_primary_key: Client, foreign_key = firm_name, primary_key = name)]
#[has_many(clients_using_primary_key_with_delete_all: Client, foreign_key = firm_name, primary_key = name,
    dependent = delete_all)]
#[has_one(account: Account, foreign_key = firm_id, dependent = delete)]
#[has_many(accounts: Account, foreign_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: CompanyType,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
loco_orm_conformance::ser_model!(Firm);

/// `Client`, with its subclasses; `before_destroy` records the id under the firm.
#[model(
    table_name = "companies",
    callbacks,
    sti(column = type_, kinds = [
        CompanyType::Client,
        CompanyType::SpecialClient,
        CompanyType::LargeClient,
        CompanyType::VerySpecialClient,
    ])
)]
#[belongs_to(firm: Firm, foreign_key = client_of)]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: CompanyType,
    pub firm_id: Option<Id<Firm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<Firm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
loco_orm_conformance::ser_model!(Client);

thread_local! {
    static DESTROYED: RefCell<Vec<(i64, i64)>> = const { RefCell::new(Vec::new()) };
}

/// `Client.destroyed_client_ids[firm_id]`.
pub fn destroyed_client_ids(firm: i64) -> Vec<i64> {
    DESTROYED.with(|d| {
        let of_firm = |(f, id): &(i64, i64)| (*f == firm).then_some(*id);
        d.borrow().iter().filter_map(of_firm).collect()
    })
}

impl Callbacks for Client {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|client| {
            if let Some(firm) = client.client_of {
                DESTROYED.with(|d| d.borrow_mut().push((*firm.get(), *client.id.get())));
            }
            Ok(())
        });
    }
}

/// `Account` (`account.rb`).
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
    pub credit_limit: Option<i32>,
}
loco_orm_conformance::ser_model!(Account);

/// `companies(:first_firm)`.
pub async fn first_firm(db: &impl Executor) -> Firm {
    Firm::find(1).on(db).await.unwrap()
}

/// `companies(:another_firm)`.
pub async fn another_firm(db: &impl Executor) -> Firm {
    Firm::find(4).on(db).await.unwrap()
}

/// `Firm.first`.
pub async fn firm_first(db: &impl Executor) -> Firm {
    Firm::query().first().on(db).await.unwrap().unwrap()
}
