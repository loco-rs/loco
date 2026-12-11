//! `fixtures_test.rb` `MultipleFixtureConnectionsTest` (D2932): a base whose shard has a writing role only has no reading
//! connection to retrieve. A shard registered with `connect_writing_only` is Rails' `two: { writing: :default }`.
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

#[tokio::test]
async fn fixtures__test_only_existing_connections_are_replaced() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["dogs"]).await;
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .connect_writing_only(BASE, ShardKey("two"), cx.db().clone());
    let scope = Scope::new()
        .on(&[BASE])
        .connected_to(Role::Reading, ShardKey("two"));
    check_err("L1747", &reg.route(BASE, &scope).map(|_| ()));
}

#[tokio::test]
async fn fixtures__test_only_existing_connections_are_restored() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["dogs"]).await;
    // After the shared pools are torn down only the writing connection is left.
    let reg = Registry::new().connect_writing_only(BASE, ShardKey::DEFAULT, cx.db().clone());
    let scope = Scope::new().role(Role::Reading);
    check_err("L1758", &reg.route(BASE, &scope).map(|_| ()));
}
