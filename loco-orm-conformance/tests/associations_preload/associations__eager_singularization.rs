//! `associations/eager_singularization_test.rb` (unit HY, D242): `includes(:octopus)` and the
//! like must not singularise an association name twice. The tables are the test's own (Rails'
//! `setup` creates them, `teardown` drops them); the habtm row is in `associations_hc.rs`.

use loco_orm_conformance::ar::assoc::hy::{Bus, Octopus, SingCrisis, Virus};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `setup`: every table of the test, then the block, then `teardown`.
#[allow(
    clippy::match_wildcard_for_single_variants,
    reason = "the wildcard stands for every other dialect; test code"
)]
async fn with_tables(cx: &Cx) {
    let key = match Dialect::current() {
        Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY AUTOINCREMENT NOT NULL",
    };
    for sql in [
        format!("CREATE TABLE viri (id {key}, octopus_id integer, species varchar)"),
        format!("CREATE TABLE octopi (id {key}, species varchar)"),
        format!("CREATE TABLE passes (id {key}, bus_id integer, rides integer)"),
        format!("CREATE TABLE buses (id {key}, name varchar)"),
        format!("CREATE TABLE crises (id {key}, name varchar)"),
        format!("CREATE TABLE successes (id {key}, name varchar)"),
        format!("CREATE TABLE analyses (id {key}, crisis_id integer, success_id integer)"),
        format!("CREATE TABLE dresses (id {key}, crisis_id integer)"),
        format!("CREATE TABLE compresses (id {key}, dress_id integer)"),
    ] {
        loco_orm::raw::execute(&sql)
            .run()
            .on(cx.db())
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_belongs_to() {
    let cx = Cx::isolated(&[]).await;
    with_tables(&cx).await;
    // `Virus.all.merge!(includes: :octopus).to_a`.
    let loaded = Virus::query()
        .includes(Virus::octopus)
        .all()
        .on(cx.db())
        .await;
    let loaded = loaded.map(|rows| rows.iter().map(|r| *r.id.get()).collect::<Vec<i64>>());
    check("L108", &loaded);
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_one() {
    let cx = Cx::isolated(&[]).await;
    with_tables(&cx).await;
    // `Octopus.all.merge!(includes: :virus).to_a`.
    let loaded = Octopus::query()
        .includes(Octopus::virus)
        .all()
        .on(cx.db())
        .await;
    let loaded = loaded.map(|rows| rows.iter().map(|r| *r.id.get()).collect::<Vec<i64>>());
    check("L114", &loaded);
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_many() {
    let cx = Cx::isolated(&[]).await;
    with_tables(&cx).await;
    // `Bus.all.merge!(includes: :passes).to_a`.
    let loaded = Bus::query().includes(Bus::passes).all().on(cx.db()).await;
    let loaded = loaded.map(|rows| rows.iter().map(|r| *r.id.get()).collect::<Vec<i64>>());
    check("L120", &loaded);
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_many_through_belongs_to(
) {
    let cx = Cx::isolated(&[]).await;
    with_tables(&cx).await;
    // `Crisis.all.merge!(includes: :successes).to_a`: through `analyses`, whose source is a
    // `belongs_to`.
    let loaded = SingCrisis::query()
        .includes(SingCrisis::successes)
        .all()
        .on(cx.db())
        .await;
    let loaded = loaded.map(|rows| rows.iter().map(|r| *r.id.get()).collect::<Vec<i64>>());
    check("L133", &loaded);
}

#[tokio::test]
async fn associations__eager_singularization__test_eager_no_extra_singularization_has_many_through_has_many(
) {
    let cx = Cx::isolated(&[]).await;
    with_tables(&cx).await;
    // `Crisis.all.merge!(includes: :compresses).to_a`: through `dresses`, whose source is a
    // `has_many`.
    let loaded = SingCrisis::query()
        .includes(SingCrisis::compresses)
        .all()
        .on(cx.db())
        .await;
    let loaded = loaded.map(|rows| rows.iter().map(|r| *r.id.get()).collect::<Vec<i64>>());
    check("L139", &loaded);
}
