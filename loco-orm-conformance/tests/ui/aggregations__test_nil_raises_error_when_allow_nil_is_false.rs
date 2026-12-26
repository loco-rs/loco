// aggregations_test.rb:96 `customers(:david).balance = nil` raises NoMethodError (`composed_of :balance` has
// `allow_nil: false`). Assigning nil is `compose_none`, which exists only for an aggregate that is `ComposedNil`;
// `Money` is only `ComposedWrite`.

use loco_orm::prelude::*;
use loco_orm::{AggregateInfo, Composed, ComposedWrite, Part};

#[model(table_name = "customers")]
pub struct Customer {
    pub id: Id<Customer>,
    #[column(default)]
    pub balance: Option<i32>,
}

pub struct Money {
    pub amount: i32,
}

impl Composed<Customer> for Money {
    fn matches(&self) -> Cond<Customer> {
        Customer::balance.eq(self.amount)
    }
    fn blank() -> Cond<Customer> {
        Customer::balance.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        row.balance.map(|amount| Self { amount })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("balance").map(Customer::balance, "amount")
    }
}

impl ComposedWrite<Customer> for Money {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::balance, self.amount)]
    }
}

async fn assign_nil(db: &Db, customer: Customer) {
    let _ = customer.change().compose_none::<Money>().update().on(db).await;
}

fn main() {}
