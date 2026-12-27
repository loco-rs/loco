//! `associations/has_many_associations_test.rb` rows left at na(R03) (unit XP, D3509): a raw
//! `where` on `firm.clients` is `raw::condition` on the association's query (positional and named).

use loco_orm::raw::condition;
use loco_orm_conformance::ar::assoc::a5::{Client, Firm};
use loco_orm_conformance::ar::assoc::{AsRails, Company};
use loco_orm_conformance::prelude::*;

/// The clients as `companies` rows with every column (Rails records a `Client` with all of them).
async fn rows(tx: &Transaction<'_>, clients: &[Client]) -> Vec<Company> {
    let mut out = Vec::new();
    for c in clients {
        out.push(
            Company::find(Id::new(c.id.into_inner()))
                .on(tx)
                .await
                .unwrap(),
        );
    }
    out
}

const FIXTURES: &[&str] = &["companies", "developers", "accounts"];

#[tokio::test]
async fn associations__has_many_associations__test_find_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let clients = |text: &str| firm.related(Firm::clients).filter(condition(text));
    let typed = clients("\"type\" = 'Client'").all().on(&tx).await.unwrap();
    check("L830", &i64::try_from(typed.len()).unwrap());
    let summit = clients("name = 'Summit'").all().on(&tx).await.unwrap();
    check("L831", &i64::try_from(summit.len()).unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_all_sanitized() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let clients = || firm.related(Firm::clients);
    let summit: Vec<Client> = clients()
        .filter(condition("name = 'Summit'"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let positional = clients()
        .filter(condition("name = ?").bind("Summit".to_owned()))
        .all()
        .on(&tx)
        .await
        .unwrap();
    loco_orm_conformance::oracle::check_held("L876#0", &["assert_equal"], positional == summit);
    let found = rows(&tx, &positional).await;
    check("L876#0", &found.iter().map(AsRails).collect::<Vec<_>>());
    let named = clients()
        .filter(condition("name = :name").bind_named("name", "Summit".to_owned()))
        .all()
        .on(&tx)
        .await
        .unwrap();
    loco_orm_conformance::oracle::check_held("L877#0", &["assert_equal"], named == summit);
    let found = rows(&tx, &named).await;
    check("L877#0", &found.iter().map(AsRails).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_first_sanitized() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let clients = || firm.related(Firm::clients);
    let positional = clients()
        .filter(condition("\"type\" = ?").bind("Client".to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    let found = rows(&tx, positional.as_slice()).await.pop();
    check("L890", &found.as_ref().map(AsRails));
    let named = clients()
        .filter(condition("\"type\" = :type").bind_named("type", "Client".to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    let found = rows(&tx, named.as_slice()).await.pop();
    check("L891", &found.as_ref().map(AsRails));
}
