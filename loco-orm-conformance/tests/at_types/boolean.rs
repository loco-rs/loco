//! `boolean_test.rb`. A boolean column is `bool` / `Option<bool>`; the string casts
//! (`""`, `"0"`, `"1"`, `"false"`, `:off`) are assignment casting (R04).
use loco_orm_conformance::models::Boolean;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn boolean__test_boolean() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b_nil = Boolean::new()
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let b_false = Boolean::new()
        .set(Boolean::value, false)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let b_true = Boolean::new()
        .set(Boolean::value, true)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));

    let nil = Boolean::find(b_nil.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let falsy = Boolean::find(b_false.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let truthy = Boolean::find(b_true.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L12", &nil.value);
    // `value?` is false for nil and false alike; `refute_predicate` records that it held.
    check("L13", &!falsy.value.unwrap_or(false));
    check("L14", &truthy.value.unwrap_or(false));
}
