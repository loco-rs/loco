//! `boolean_test.rb`. A boolean column is `bool` / `Option<bool>`; the string casts
//! (`""`, `"0"`, `"1"`, `"false"`, `:off`) are assignment casting (R04).
use loco_orm_conformance::models::Boolean;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn boolean__test_boolean() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b_nil = Boolean::new()
        .set(Boolean::value, None)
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
    check("L13", &!falsy.predicate(Boolean::value));
    check("L14", &truthy.predicate(Boolean::value));
}

/// `Class.new(Boolean)`: a second model over the same table.
#[model(table_name = "booleans")]
struct SubBoolean {
    id: Id<SubBoolean>,
    value: Option<bool>,
    #[column(default)]
    has_fun: bool,
}

/// `read_attribute(:has_fun)` of a row read through either model.
#[tokio::test]
async fn boolean__test_boolean_without_questionmark() {
    use loco_orm::write::tracked::read_attribute;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b_true = Boolean::new()
        .set(Boolean::value, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let subclass = SubBoolean::find(Id::new(*b_true.id.get()))
        .on(&tx)
        .await
        .unwrap();
    let superclass = Boolean::find(b_true.id).on(&tx).await.unwrap();
    // `assert_equal`: both sides are the recorded value.
    for record in [
        read_attribute(&superclass, "has_fun"),
        read_attribute(&subclass, "has_fun"),
    ] {
        check("L23#0", &loco_orm_conformance::ser::bind(&record.unwrap()));
    }
}
