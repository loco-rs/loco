//! `persistence_test.rb` rows left at na(R03) (unit XP, D3506): `update_all(col: Arel.sql(..))` is a
//! typed changeset whose value is `sql::raw_expr`.

use loco_orm::sql::raw_expr;
use loco_orm_conformance::models::People;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn persistence__test_update_all_with_custom_sql_as_value() {
    let cx = Cx::new(&["people", "cars"]).await;
    let tx = cx.tx().await;
    let michael = People::query()
        .filter(People::first_name.eq("Michael"))
        .take()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    michael
        .clone()
        .change()
        .set(People::cars_count, 0)
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `Person.update_all(cars_count: Arel.sql("select count(*) from cars where cars.person_id = people.id"))`
    People::query()
        .all_rows()
        .change()
        .set(
            People::cars_count,
            raw_expr::<i32>("select count(*) from cars where cars.person_id = people.id"),
        )
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = People::find(michael.id).on(&tx).await.unwrap();
    check("L998", &reloaded.cars_count);
}

// ---- D3506 coordinator rulings --------------------------------------------------------------

use loco_orm::Partial;
use loco_orm_conformance::models::Post;

#[tokio::test]
async fn persistence__test_instantiate_creates_a_new_instance() {
    // A `Partial` is of the model it is asked for: that the `type` picks the class is not checked, only
    // that it is there.
    let _cx = Cx::new(&[]).await;
    // `Post.instantiate("title" => "appropriate documentation", "type" => "SpecialPost")`: a
    // record from a typed row, no query; it carries only the two columns.
    let post: Partial<Post> = Partial::instantiate(
        Post::new()
            .set(Post::title, "appropriate documentation")
            .set(Post::type_, Some("SpecialPost".to_owned())),
    );
    check("L1593", &post.get(Post::title).ok());
    // `assert_instance_of SpecialPost, post`: the STI class the `type` value names.
    let class = post.get(Post::type_).ok().flatten().unwrap_or_default();
    check("L1594", &serde_json::json!({ "__class": class }));
    // `body` was not initialized: `MissingAttributeError`.
    check_err("L1597", &post.get(Post::body));
}

/// `Post.select("posts.*, 1 as wibble")`, read as its own shape.
#[loco_orm::projection(Post)]
pub struct WithWibble {
    pub id: Id<Post>,
    pub title: String,
    #[select(raw_expr::<i64>("1"))]
    pub wibble: Option<i64>,
}

#[tokio::test]
async fn persistence__test_reload_removes_custom_selects() {
    // A row with an extra column is of another type than the model and has no `reload`: the find that
    // replaces it cannot hold `wibble`.
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.desc())
        .select_as::<WithWibble>()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1605", &post.wibble);
    // `post.reload[:wibble]` is nil: the reload is the model, whose columns hold no `wibble`.
    let reloaded = Post::find(post.id).on(&tx).await.unwrap();
    let wibble = <Post as loco_orm::model::Model>::COLUMNS
        .iter()
        .find(|c| c.name == "wibble")
        .map(|_| reloaded.id);
    check("L1606", &wibble);
}

// ---- rows that hold an attribute that is no column --------------------------------------------

use loco_orm_conformance::models::Topic;

#[tokio::test]
async fn persistence__test_create_columns_not_equal_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.instantiate("title" => "Another New Topic", "does_not_exist" => "test")`: a row with a column the model
    // has not. Of two columns with one name the last is read, so the row has this title.
    let topic = loco_orm::raw::query::<Topic>(
        "SELECT topics.*, 'Another New Topic' AS title, 'test' AS does_not_exist \
         FROM topics WHERE topics.id = 1",
    )
    .one()
    .on(&tx)
    .await
    .unwrap();
    // `topic.dup`, then `save`
    let saved = Topic::new_from(&topic).create_saved().on(&tx).await;
    check("L738", &saved.is_ok());
    let saved = saved.unwrap();
    check("L739", &saved.persisted());
    let reloaded = Topic::find(saved.into_record().id).on(&tx).await.unwrap();
    check("L740", &reloaded.title);
}

#[tokio::test]
async fn persistence__test_update_columns_not_equal_attributes() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::new()
        .set(Topic::title, "Still another topic")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Topic.instantiate(topic.attributes.merge("does_not_exist" => "test"))`
    let topic_reloaded = loco_orm::raw::query::<Topic>(
        "SELECT topics.*, 'test' AS does_not_exist FROM topics \
         WHERE topics.title = 'Still another topic'",
    )
    .one()
    .on(&tx)
    .await
    .unwrap();
    assert_eq!(topic_reloaded.id, topic.id);
    let saved = topic_reloaded
        .change()
        .set(Topic::title, "A New Topic")
        .update_saved()
        .on(&tx)
        .await;
    check("L786", &saved.is_ok());
    let saved = saved.unwrap();
    check("L787", &saved.persisted());
    let reloaded = Topic::find(saved.into_record().id).on(&tx).await.unwrap();
    check("L788", &reloaded.title);
}
