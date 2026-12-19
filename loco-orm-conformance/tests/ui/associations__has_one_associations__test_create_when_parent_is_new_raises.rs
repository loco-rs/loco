// has_one_associations_test.rb:413 `Firm.new.create_account` raises `RecordNotSaved` ("You cannot call create unless the parent is saved"). A writer is reached from a stored
// record with a key: a `NewFirm` builder has no `assoc`.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_one(account: Account)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "accounts")]
#[belongs_to(firm: Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
}

async fn create(db: &Db) -> Result<Account> {
    Firm::new().assoc(Firm::account).create(Account::new(), db).await
}

fn main() {}
// probe-expects: E0599
