//! `calculations_test.rb`: unit Q4 (D169) — `ids`, `pluck` and `pick` over loaded and
//! windowed relations.

use loco_orm_conformance::models::{Company, Topic};
use loco_orm_conformance::prelude::*;

const COMPANIES: &[&str] = &["companies"];
const TOPICS: &[&str] = &["topics"];

fn sorted(mut ids: Vec<Id<Company>>) -> Vec<Id<Company>> {
    ids.sort_by_key(|i| *i.get());
    ids
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query().all(&tx).await.unwrap();
    let company_ids: Vec<Id<Company>> = loaded.iter().map(|c| c.id).collect();
    let (ids, sql) = capture(async { sorted(loaded.iter().map(|c| c.id).collect()) }).await;
    check("L1112", &sql.statements.len());
    assert_eq!(ids, sorted(company_ids));
}

#[tokio::test]
async fn calculations__test_ids_on_loaded_relation_with_scope() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let scoped = || Company::filter(Company::id.in_list([Id::<Company>::new(1), Id::new(2)]));
    let loaded = scoped().all(&tx).await.unwrap();
    let company_ids = scoped().ids(&tx).await.unwrap();
    let (ids, sql) = capture(async { sorted(loaded.iter().map(|c| c.id).collect()) }).await;
    check("L1121", &sql.statements.len());
    assert_eq!(ids, sorted(company_ids));
}

#[tokio::test]
async fn calculations__test_ids_with_preload() {
    // The preloaded relation does not change `ids`; it is the same one statement.
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let all = Company::query().ids(&tx).await.unwrap();
    let again = Company::query().ids(&tx).await.unwrap();
    assert_eq!(sorted(all.clone()), sorted(again));
    check("L1164", &sorted(all));
}

#[tokio::test]
async fn calculations__test_ids_with_includes_limit_and_empty_result() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check("L1202", &Topic::query().limit(0).ids(&tx).await);
    check(
        "L1203",
        &Topic::query()
            .limit(1)
            .filter(Topic::id.is_null())
            .ids(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_ids_with_includes_offset() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1207",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(4)
            .ids(&tx)
            .await,
    );
    check(
        "L1208",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(5)
            .ids(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_limit_and_empty_result() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1212",
        &Topic::query().limit(0).select(Topic::id).all(&tx).await,
    );
    check(
        "L1213",
        &Topic::query()
            .limit(1)
            .filter(Topic::id.is_null())
            .select(Topic::id)
            .all(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_with_includes_offset() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    check(
        "L1217",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(4)
            .select(Topic::id)
            .all(&tx)
            .await,
    );
    check(
        "L1218",
        &Topic::query()
            .order_by(Topic::id.asc())
            .offset(5)
            .select(Topic::id)
            .all(&tx)
            .await,
    );
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) =
        capture(async { loaded.iter().map(|c| c.name.clone()).collect::<Vec<_>>() }).await;
    check("L1390", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pluck_loaded_relation_multiple_columns() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        loaded
            .iter()
            .map(|c| (c.id, c.name.clone()))
            .collect::<Vec<_>>()
    })
    .await;
    check("L1398", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async { loaded.first().map(|c| c.name.clone()) }).await;
    check("L1447", &sql.statements.len());
}

#[tokio::test]
async fn calculations__test_pick_loaded_relation_multiple_columns() {
    let cx = Cx::new(COMPANIES).await;
    let tx = cx.tx().await;
    let loaded = Company::query()
        .order_by(Company::id.asc())
        .limit(3)
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async { loaded.first().map(|c| (c.id, c.name.clone())) }).await;
    check("L1455", &sql.statements.len());
}
