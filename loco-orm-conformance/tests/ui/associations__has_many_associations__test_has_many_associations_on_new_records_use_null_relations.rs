// has_many_associations_test.rb:2784 `Post.new.comments` answers a null relation without a query. A `NewFirm<State>` builder has no `clients`: an association is read from a stored record that was loaded with it, so a new record has nothing to query.

use loco_orm::prelude::*;

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Option<i64>,
}

#[model(table_name = "firms")]
#[has_many(clients: Client, foreign_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
}

fn read() {
    let _ = Firm::new().clients();
}

fn main() {}

// probe-expects: E0599
