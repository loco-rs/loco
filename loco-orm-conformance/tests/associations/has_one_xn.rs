//! `associations/has_one_associations_test.rb` rows taken over in the sprint (unit XN, D1970).
use loco_orm_conformance::ar::assoc::e4::PostAuthor;
use loco_orm_conformance::ar::assoc::f1::Post;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__has_one_associations__test_has_one_loading_for_new_record() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Post::new()
        .author_id(Some(Id::new(42)))
        .title("foo")
        .body("bar")
        .create(&tx)
        .await
        .unwrap();
    // `Author.new(id: 42)`: an owner that is not stored, whose key is the one the post refers to.
    let author = PostAuthor {
        id: Id::new(42),
        name: String::new(),
    };
    let found = author
        .related(PostAuthor::post)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L775", &found);
}

/// `SpecialCar`: `has_one :special_bulb` (a `Bulb`, whose `belongs_to :car, touch: true`).
#[model(table = "cars")]
#[has_one(special_bulb: SpecialBulb, foreign_key = car_id)]
pub struct SpecialCar {
    pub id: Id<SpecialCar>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table = "bulbs")]
#[belongs_to(car: SpecialCar, foreign_key = car_id, touch)]
pub struct SpecialBulb {
    #[column(name = "ID")]
    pub id: Id<SpecialBulb>,
    pub car_id: Option<Id<SpecialCar>>,
    pub name: Option<String>,
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_nonpersisted_built_associations_doesnt_update_parent(
) {
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let car = SpecialCar::new().name("honda").create(&tx).await.unwrap();
    // `car.build_special_bulb` twice: a built record is not stored, so nothing touches the car.
    let (_, sql) = capture(async {
        car.assoc(SpecialCar::special_bulb)
            .build(SpecialBulb::new());
        car.assoc(SpecialCar::special_bulb)
            .build(SpecialBulb::new());
    })
    .await;
    check_held(
        "L989",
        &["assert_queries_count"],
        sql.statements.iter().all(|s| !s.contains("UPDATE")),
    );
}
