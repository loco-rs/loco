//! `relations_test.rb` rows that were ruled `na(R09)` and have an observable after all (D3625).
use loco_orm_conformance::ar::Account;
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
    check("L2419", &open().all(&tx).await.unwrap());
    check("L2420", &available().all(&tx).await.unwrap());
}
