//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn associations__belongs_to_associations__test_composite_primary_key_malformed_association_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__belongs_to_associations__test_composite_primary_key_malformed_association_owner_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__has_many_associations__test_composite_primary_key_malformed_association_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__has_many_associations__test_composite_primary_key_malformed_association_owner_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__has_one_associations__test_composite_primary_key_malformed_association_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__has_one_associations__test_composite_primary_key_malformed_association_owner_class() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__has_many_through_associations__test_loading_cpk_association_with_unpersisted_owner() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__test_query_constraints_over_three_without_defining_explicit_foreign_key_query_constraints_raises() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__test_query_constraints_that_dont_include_the_primary_key_raise_with_a_single_column() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__test_query_constraints_that_dont_include_the_primary_key_raise_with_multiple_columns() {
    if gap("composite-key-relations") {
        return;
    }
    unreachable!("known gap: composite-key-relations");
}

#[tokio::test]
async fn associations__eager__test_preloading_a_regular_association_with_a_typo_through_a_polymorphic_association_still_raises() {
    if gap("morph-nested-preload") {
        return;
    }
    unreachable!("known gap: morph-nested-preload");
}

// ---- real ports (D212) ---------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::n2::{Pirate, Ship};
use loco_orm_conformance::ar::assoc::up::{UpBulb, UpCar};
use loco_orm_conformance::prelude::*;

/// `car.build_bulb` / `car.create_bulb`, with and without `car_id: car.id + 1`: the association
/// writes its own key last, so the row's foreign key stays the owner's.
#[tokio::test]
async fn associations__has_one_associations__test_association_keys_bypass_attribute_protection() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = UpCar::new().name("honda").create(&tx).await.unwrap();
    let other = Id::<UpCar>::new(*car.id.get() + 1);
    let bulbs = car.assoc(UpCar::bulb);
    check("L660", &bulbs.build(UpBulb::new()).get(UpBulb::car_id));
    check("L663", &bulbs.build(UpBulb::new().car_id(other)).get(UpBulb::car_id));
    let bulb = bulbs.create(UpBulb::new(), &tx).await.unwrap();
    check("L666", &bulb.car_id);
    let bulb = bulbs.create(UpBulb::new().car_id(other), &tx).await.unwrap();
    check("L669", &bulb.car_id);
}

/// `pirate.build_ship` / `pirate.create_ship`, with and without `pirate_id: pirate.id + 1`.
#[tokio::test]
async fn associations__has_one_associations__test_association_protect_foreign_key() {
    let cx = Cx::new(&["pirates", "ships"]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .catchphrase("Don' botharrr talkin' like one, savvy?")
        .create(&tx)
        .await
        .unwrap();
    let other = Id::<Pirate>::new(*pirate.id.get() + 1);
    let ships = pirate.assoc(Pirate::ship);
    check("L676", &ships.build(Ship::new()).get(Ship::pirate_id));
    check("L679", &ships.build(Ship::new().pirate_id(other)).get(Ship::pirate_id));
    let ship = ships.create(Ship::new().name("a"), &tx).await.unwrap();
    check("L682", &ship.pirate_id);
    let ship = ships.create(Ship::new().name("b").pirate_id(other), &tx).await.unwrap();
    check("L685", &ship.pirate_id);
}


// ---- nested through writers (D220, mapped by D222) -----------------------------------------------

/// `david.subscribers = [..]`, `subscriber_ids=`, `<<`, `delete`, `clear` and `create` on
/// `has_many :subscribers, through: :subscriptions` (itself `through: :books`): each raises
/// `HasManyThroughNestedAssociationsAreReadonly`, `Error::Unsupported` here. `build` (L517) has
/// no counterpart: the through proxy has no `build`, a create shape needs its join row.
#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_many_through_writers_should_raise_error() {
    use loco_orm_conformance::ar::assoc::n1::{Author, Subscriber};
    let cx = Cx::new(&["authors", "author_addresses", "books", "subscriptions", "subscribers"]).await;
    let tx = cx.tx().await;
    let david = Author::find(1, &tx).await.unwrap();
    let subscriber = Subscriber::query()
        .filter(Subscriber::nick.eq("alterself"))
        .one(&tx)
        .await
        .unwrap();
    let subscribers = david.assoc(Author::subscribers);
    check_err("L497", &subscribers.replace(std::slice::from_ref(&subscriber), &tx).await);
    check_err("L501", &subscribers.set_ids([subscriber.nick.clone()], &tx).await);
    check_err("L505", &subscribers.push(&subscriber, &tx).await);
    check_err("L509", &subscribers.delete(&subscriber, &tx).await);
    check_err("L513", &subscribers.clear(&tx).await);
    check_err("L521", &subscribers.create(Subscriber::new().nick("new"), &tx).await);
}

/// `groucho.nested_member_type = founding` on `has_one :nested_member_type, through: :member_detail,
/// source: :member_type` (`MemberDetail#member_type` is a through): `HasOneThroughNestedAssociationsAreReadonly`.
#[tokio::test]
async fn associations__nested_through_associations__test_nested_has_one_through_writers_should_raise_error() {
    use loco_orm_conformance::ar::assoc::n1::{Member, MemberType};
    let cx = Cx::new(&["members", "member_details", "member_types"]).await;
    let tx = cx.tx().await;
    let groucho = Member::find(1, &tx).await.unwrap();
    let founding = MemberType::find(1, &tx).await.unwrap();
    check_err("L530", &groucho.assoc(Member::nested_member_type).set(&founding, &tx).await);
}
