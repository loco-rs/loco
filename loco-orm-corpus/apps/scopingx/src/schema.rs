//! Migrations and models, written from the guide alone: a default scope that reaches every query
//! (`all_queries`), a plain default scope that sets an attribute on create, an association over it.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("tenant_id");
            t.integer("balance");
        });
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("tickets", |t| {
            t.id();
            t.big_integer("owner_id");
            t.string("title").limit(20);
            t.boolean("open");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_scopingx", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

/// `default_scope(all_queries: true) { where(tenant_id: 1) }`.
fn tenant_one(q: Query<Account>) -> Query<Account> {
    q.filter(Account::tenant_id.eq(1))
}

#[model(default_scope_all_queries = tenant_one)]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub tenant_id: i32,
    pub balance: i32,
}

#[model]
#[has_many(tickets: Ticket, foreign_key = owner_id)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

/// `default_scope { where(open: true) }`.
fn only_open(q: Query<Ticket>) -> Query<Ticket> {
    q.filter(Ticket::open.eq(true))
}

#[model(default_scope = only_open)]
#[belongs_to(owner: Owner)]
pub struct Ticket {
    pub id: Id<Ticket>,
    pub owner_id: Id<Owner>,
    pub title: String,
    pub open: bool,
}

/// `scope :everything, -> { unscope(where: :open) }` and `scope :closed, -> { unscope(where: :open).where(open: false) }`.
pub trait TicketScopes: Sized {
    fn everything(self) -> Self;
    fn closed(self) -> Self;
}

impl<L> TicketScopes for Query<Ticket, Ticket, L> {
    fn everything(self) -> Self {
        self.unscope(Ticket::open)
    }
    fn closed(self) -> Self {
        self.unscope(Ticket::open).filter(Ticket::open.eq(false))
    }
}
