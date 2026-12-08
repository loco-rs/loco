use loco_orm_conformance::prelude::*;

#[model(table = "topics")]
pub struct JTopic {
    pub id: Id<JTopic>,
    pub content: Option<Json<String>>,
}

#[tokio::test]
async fn serialized_attribute__test_serialized_string_attribute() {
    let cx = Cx::new(&["topics", "posts"]).await;
    let tx = cx.tx().await;
    let t = JTopic::new().content(Json("Yes".to_owned())).create(&tx).await.unwrap();
    let t = JTopic::find(t.id, &tx).await.unwrap();
    check("L188", &t.content);
}
