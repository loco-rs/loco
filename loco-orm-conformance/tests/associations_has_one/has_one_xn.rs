//! `associations/has_one_associations_test.rb` rows taken over in the sprint (unit XN, D1970).
use crate::common::gap;
use loco_orm_conformance::ar::assoc::e4::PostAuthor;
use loco_orm_conformance::ar::assoc::f1::Post;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

#[tokio::test]
async fn associations__has_one_associations__test_has_one_loading_for_new_record() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Post::new()
        .set(Post::author_id, Some(Id::new(42)))
        .set(Post::title, "foo")
        .set(Post::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Author.new(id: 42)`: an owner that is not stored, whose key is the one the post refers to.
    let author = PostAuthor::new().set(PostAuthor::id, Id::new(42));
    let found = author
        .related(PostAuthor::post)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L775", &found);
}

/// `SpecialCar`: `has_one :special_bulb` (a `Bulb`, whose `belongs_to :car, touch: true`).
#[model(table_name = "cars")]
#[has_one(special_bulb: SpecialBulb, foreign_key = car_id)]
pub struct SpecialCar {
    pub id: Id<SpecialCar>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table_name = "bulbs")]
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let car = SpecialCar::new()
        .set(SpecialCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `car.build_special_bulb` twice: a built record is not stored, so nothing touches the car. The first
    // build reads the stored bulb to take it out; Rails holds the built one then, so the second has
    // no stored record to take out and is the plain `build`.
    let ((), sql) = capture(async {
        car.assoc(SpecialCar::special_bulb)
            .build_replacing(SpecialBulb::new())
            .on(&tx)
            .await
            .unwrap();
        car.assoc(SpecialCar::special_bulb)
            .build(SpecialBulb::new());
    })
    .await;
    check("L989", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_assignment_dont_trigger_save_on_change_of_same_object(
) {
    use loco_orm::write::tracked::Tracked;
    use loco_orm_conformance::ar::assoc::xi::{XiPirate as Pirate, XiShip as Ship};
    use loco_orm_conformance::oracle::check_held;
    // On the pool: the assignment opens its own transaction, whose two statements Rails counts.
    let cx = Cx::isolated(&["pirates", "ships", "parrots"]).await;
    let tx = cx.db().clone();
    let pirate = Pirate::new()
        .set(
            Pirate::catchphrase,
            "Don' botharrr talkin' like one, savvy?",
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `ship = pirate.build_ship(name: "old name"); ship.save!`, then `ship.name = "new name"` (changed in place).
    let ship = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "old name"))
        .on(&tx)
        .await
        .unwrap();
    let mut ship = Tracked::new(ship);
    ship.name = Some("new name".to_owned());
    check_held("L737", &["assert_predicate"], ship.changed());
    // `pirate.ship = ship`: one `UPDATE` of the name, none for `pirate_id`.
    let (done, sql, control) =
        capture_counted(pirate.assoc(Pirate::ship).set_tracked(&mut ship).on(&tx)).await;
    done.unwrap();
    check("L738", &(sql.statements.len() + control));
    let stored = pirate.related(Pirate::ship).first().on(&tx).await.unwrap();
    check("L743", &stored.unwrap().name);
}

#[tokio::test]
async fn associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_create_wont_cache_association_so_fetching_after_transaction_commit_works(
) {
    use loco_orm::{Graph, Sibling};
    use loco_orm_conformance::ar::assoc::g2::{TouchChef, TouchDesigner};
    // On the pool: the save opens its own transaction, whose two statements Rails counts.
    let cx = Cx::isolated(&[]).await;
    let tx = cx.db();
    // `chef = Chef.create(employable: DrinkDesignerWithPolymorphicTouchChef.new)`, then `employable = chef.employable`: the
    // designer the save wrote, held without a read.
    let employable = Sibling::<TouchDesigner>::new();
    let ((chef, back), sql, control) = Box::pin(capture_counted(async {
        let designer = Graph::create(TouchDesigner::new()).saved_into(&employable);
        let chef = Graph::create(TouchChef::new())
            .belongs_to_morph(TouchChef::employable, designer)
            .save()
            .on(tx)
            .await
            .unwrap();
        let designer = employable.get().unwrap();
        let back = designer.related(TouchDesigner::chef).first().on(tx).await;
        (chef, back.unwrap().unwrap())
    }))
    .await;
    // `assert_equal chef, employable.chef`, inside the counted block.
    if (back.id, &back.employable) != (chef.id, &chef.employable) {
        panic!("the designer's chef is the one created: {chef:?} {back:?}");
    }
    check("L814", &(sql.statements.len() + control));
}

#[tokio::test]
async fn associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed(
) {
    use loco_orm::Graph;
    use loco_orm_conformance::ar::assoc::g2::{TouchChef, TouchDesigner};
    if gap("touch-reads-the-record") {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `DrinkDesignerWithPolymorphicTouchChef.create(chef: Chef.new)`, then `designer = ...last; designer.update(name: "foo")`.
    Graph::create(TouchDesigner::new())
        .has_one(TouchDesigner::chef, TouchChef::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    let designer = TouchDesigner::query()
        .order(TouchDesigner::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The chef was stamped long ago; the update of the designer touches it though nothing loaded it (Rails reads it first, five
    // statements with the savepoint; the touch here is one `UPDATE` by the designer's key).
    loco_orm::raw::execute("UPDATE chefs SET updated_at = '2000-01-01 00:00:00'")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let (updated, sql) = capture(
        designer
            .change()
            .set(TouchDesigner::name, "foo")
            .update()
            .on(&tx),
    )
    .await;
    updated.unwrap();
    let chef = TouchChef::query().first().on(&tx).await.unwrap().unwrap();
    let touched = chef.updated_at.and_utc().timestamp() > 1_000_000_000;
    check("L826", &touched.then(|| sql.statements.len() + 2));
}

/// `Firm`: `has_one :account`.
#[model(table_name = "companies")]
#[has_one(account: NewFirmAccount, foreign_key = firm_id)]
pub struct NewFirm {
    pub id: Id<NewFirm>,
    pub name: Option<String>,
}

#[model(table_name = "accounts")]
pub struct NewFirmAccount {
    pub id: Id<NewFirmAccount>,
    pub firm_id: Option<Id<NewFirm>>,
}

/// `Firm.new.create_account`: the owner has no key yet, so nothing is written.
#[tokio::test]
async fn associations__has_one_associations__test_create_when_parent_is_new_raises() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let created = NewFirm::new()
        .related(NewFirm::account)
        .create(NewFirmAccount::new())
        .on(&tx)
        .await;
    check_err("L415", &created);
    // Rails' sentence, and then the model and the association.
    let message = created.unwrap_err().to_string();
    loco_orm_conformance::oracle::check_held(
        "L419",
        &["assert_equal"],
        message.starts_with("You cannot call create unless the parent is saved"),
    );
    loco_orm_conformance::oracle::unchecked("L420", &["assert_equal"], "an error holds no record");
}
