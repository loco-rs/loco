//! `nested_attributes_test.rb`: nested attributes naming a record by a key that is not an integer
//! (`@ship.stub(:id, "ABC1X")`, D2539). Rails stubs `id` to answer a string; here the record's key
//! is text, on tables the test creates.
use loco_orm::raw;
use loco_orm_conformance::ar::assoc::xf::*;
use loco_orm_conformance::prelude::*;

async fn tables(cx: &Cx) {
    for ddl in [
        "CREATE TABLE xf_s_parents (code varchar(255) PRIMARY KEY, name varchar(255))",
        "CREATE TABLE xf_s_kids (code varchar(255) PRIMARY KEY, name varchar(255), parent_code varchar(255))",
    ] {
        raw::execute(ddl).run().on(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn nested_attributes__test_should_modify_an_existing_record_if_there_is_a_matching_composite_id(
) {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    let parent = XfSParent::new()
        .set(XfSParent::code, "P1".to_owned())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let kid = XfSKid::new()
        .set(XfSKid::code, "ABC1X".to_owned())
        .set(XfSKid::name, "Nights Dirty Lightning")
        .set(XfSKid::parent_code, parent.code.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `@ship.stub(:id, "ABC1X") { @pirate.ship_attributes = { id: @ship.id, name: .. } }`
    let params: XfSKidParams =
        serde_json::from_str(r#"{"id": "ABC1X", "name": "Davy Jones Gold Dagger"}"#).unwrap();
    Graph::of(&parent)
        .nested(XfSParent::kid, params)
        .save()
        .on(cx.db())
        .await
        .unwrap();
    let current = XfSKid::find(kid.code.clone()).on(cx.db()).await.unwrap();
    check("L331", &current.name);
}

#[tokio::test]
async fn nested_attributes__test_should_modify_an_existing_record_if_there_is_a_matching_composite_id_2(
) {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    let parent = XfSParent::new()
        .set(XfSParent::code, "ABC1X".to_owned())
        .set(XfSParent::name, "Aye")
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let kid = XfSKid::new()
        .set(XfSKid::code, "K1".to_owned())
        .set(XfSKid::name, "Nights Dirty Lightning")
        .set(XfSKid::parent_code, parent.code.clone())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    // `@pirate.stub(:id, "ABC1X") { @ship.pirate_attributes = { id: @pirate.id, catchphrase: "Arr" } }`
    let params: XfSParentParams =
        serde_json::from_str(r#"{"id": "ABC1X", "name": "Arr"}"#).unwrap();
    Graph::of(&kid)
        .nested(XfSKid::parent, params)
        .save()
        .on(cx.db())
        .await
        .unwrap();
    let current = XfSParent::find(parent.code.clone())
        .on(cx.db())
        .await
        .unwrap();
    check("L532", &current.name);
}

#[tokio::test]
async fn nested_attributes__test_should_take_a_hash_with_composite_id_keys_and_assign_the_attributes_to_the_associated_models(
) {
    let cx = Cx::isolated(&[]).await;
    tables(&cx).await;
    let parent = XfSParent::new()
        .set(XfSParent::code, "P1".to_owned())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    for (code, name) in [
        ("ABC1X", "Posideons Killer"),
        ("ABC2X", "Killer bandita Dionne"),
    ] {
        XfSKid::new()
            .set(XfSKid::code, code.to_owned())
            .set(XfSKid::name, name)
            .set(XfSKid::parent_code, parent.code.clone())
            .create()
            .on(cx.db())
            .await
            .unwrap();
    }
    // `@child_1.stub(:id, "ABC1X") { @child_2.stub(:id, "ABC2X") { @pirate.attributes = { .. } } }`
    let params: NestedMany<XfSKidParams> = serde_json::from_str(
        r#"[{"id": "ABC1X", "name": "Grace OMalley"}, {"id": "ABC2X", "name": "Privateers Greed"}]"#,
    )
    .unwrap();
    Graph::of(&parent)
        .nested(XfSParent::kids, params)
        .save()
        .on(cx.db())
        .await
        .unwrap();
    let mut names = Vec::new();
    for code in ["ABC1X", "ABC2X"] {
        names.push(
            XfSKid::find(code.to_owned())
                .on(cx.db())
                .await
                .unwrap()
                .name,
        );
    }
    check("L733", &names);
}
