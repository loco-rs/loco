//! `relations_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3625).
use chrono::NaiveDateTime;
use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::q3::Relation;

/// `accounts`, with the 64-character column Rails' schema has.
#[model(table = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[column(name = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")]
    pub long_named: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(Account);
use loco_orm_conformance::prelude::*;

/// `scope :open, -> { where("firm_name = ?", "37signals") }`: a scope named like `Kernel#open` is an ordinary
/// scope here; `available` is the scope `open` again.
fn open() -> Query<Account> {
    Account::query().filter(Account::firm_name.eq("37signals"))
}

fn available() -> Query<Account> {
    open()
}

#[tokio::test]
async fn relations__test_relation_with_private_kernel_method() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    check(
        "L2419",
        &Relation("Account", open().all(&tx).await.unwrap()),
    );
    check(
        "L2420",
        &Relation("Account", available().all(&tx).await.unwrap()),
    );
}
