//! `autosave_association_test.rb`, unit I3 (D186).
//!
//! `order.billing = order.shipping = Customer.new` (one new object in two relations) is
//! `Graph::belongs_to_both(Order::billing, Order::shipping, Customer::new())`: the customer is
//! saved once and its key is both foreign keys.

use loco_orm_conformance::ar::assoc::i3::shared::{Customer, Order};
use loco_orm_conformance::prelude::*;

/// `order.billing` and `order.shipping`, read from the database.
async fn parents(order: &Order, tx: &Transaction<'_>) -> (Result<Customer>, Result<Customer>) {
    (
        order.related(Order::billing).sole().on(tx).await,
        order.related(Order::shipping).sole().on(tx).await,
    )
}

/// `assert order.save`: the order is stored.
async fn persisted(order: &Order, tx: &Transaction<'_>) -> Result<bool> {
    Order::query()
        .filter(Order::id.eq(order.id))
        .exists()
        .on(tx)
        .await
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (orders, customers) = (
        Order::query().count().on(&tx).await.unwrap(),
        Customer::query().count().on(&tx).await.unwrap(),
    );
    let order = Graph::create(Order::new())
        .belongs_to_both(Order::billing, Order::shipping, Customer::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L475", &persisted(&order, &tx).await);
    let (billing, shipping) = parents(&order, &tx).await;
    check("L476", &billing);
    check("L477", &shipping);
    let order = Order::find(order.id).on(&tx).await.unwrap();
    let (billing, shipping) = parents(&order, &tx).await;
    check("L481", &billing);
    check("L482", &shipping);
    check(
        "L484",
        &(Order::query().count().on(&tx).await.unwrap() - orders),
    );
    check(
        "L485",
        &(Customer::query().count().on(&tx).await.unwrap() - customers),
    );
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save_in_existing_object(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (orders, customers) = (
        Order::query().count().on(&tx).await.unwrap(),
        Customer::query().count().on(&tx).await.unwrap(),
    );
    let order = Order::new().create().on(&tx).await.unwrap();
    let order = Graph::of(&order)
        .belongs_to_both(Order::billing, Order::shipping, Customer::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L494", &persisted(&order, &tx).await);
    let (billing, shipping) = parents(&order, &tx).await;
    check("L495", &billing);
    check("L496", &shipping);
    let order = Order::find(order.id).on(&tx).await.unwrap();
    let (billing, shipping) = parents(&order, &tx).await;
    check("L500", &billing);
    check("L501", &shipping);
    check(
        "L503",
        &(Order::query().count().on(&tx).await.unwrap() - orders),
    );
    check(
        "L504",
        &(Customer::query().count().on(&tx).await.unwrap() - customers),
    );
}

#[tokio::test]
async fn autosave_association__test_store_association_in_two_relations_with_one_save_in_existing_object_with_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (orders, customers) = (
        Order::query().count().on(&tx).await.unwrap(),
        Customer::query().count().on(&tx).await.unwrap(),
    );
    let order = Order::new().create().on(&tx).await.unwrap();
    let order = Graph::of(&order)
        .belongs_to_both(Order::billing, Order::shipping, Customer::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L513", &persisted(&order, &tx).await);
    let (billing, shipping) = parents(&Order::find(order.id).on(&tx).await.unwrap(), &tx).await;
    check("L514", &billing);
    check("L515", &shipping);
    // A second new customer replaces the first in both relations.
    let order = Order::find(order.id).on(&tx).await.unwrap();
    let order = Graph::of(&order)
        .belongs_to_both(Order::billing, Order::shipping, Customer::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L521", &persisted(&order, &tx).await);
    let (billing, shipping) = parents(&Order::find(order.id).on(&tx).await.unwrap(), &tx).await;
    check("L524", &billing);
    check("L525", &shipping);
    check(
        "L527",
        &(Order::query().count().on(&tx).await.unwrap() - orders),
    );
    check(
        "L528",
        &(Customer::query().count().on(&tx).await.unwrap() - customers),
    );
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_parent_autosaves_polymorphic_child_with_inverse_of(
) {
    use loco_orm_conformance::ar::assoc::i3::chef::{take_chef, PolyChef, PolyDesigner};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_chef();
    // `DrinkDesigner.create!(chef: ChefWithPolymorphicInverseOf.new)`
    Graph::create(PolyDesigner::new())
        .has_one(PolyDesigner::chef, PolyChef::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    for (line, n) in ["L339", "L340", "L341", "L342", "L343", "L344"]
        .into_iter()
        .zip(take_chef())
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_polymorphic_child_with_inverse_of_autosaves_parent(
) {
    use loco_orm_conformance::ar::assoc::i3::chef::{take_chef, PolyChef, PolyDesigner};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    take_chef();
    // `ChefWithPolymorphicInverseOf.create!(employable: DrinkDesigner.new)`
    Graph::create(PolyChef::new())
        .belongs_to_morph(PolyChef::employable, PolyDesigner::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    for (line, n) in ["L370", "L371", "L372", "L373", "L374", "L375"]
        .into_iter()
        .zip(take_chef())
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_autosave_does_not_pass_through_non_custom_validation_contexts()
{
    use loco_orm_conformance::ar::assoc::i3::cool::{CoolPerson, CoolReference};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let person = CoolPerson::new()
        .set(CoolPerson::first_name, "cool")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `u.first_name = "nah"`: the person is stored, so `on: :create` does not apply to it.
    let renamed = || Graph::update(person.clone().change().set(CoolPerson::first_name, "nah"));
    // Rails' `assert_predicate u, :valid?` records the boolean itself, so the port checks `is_ok()` of the validation.
    check("L94", &renamed().validate().is_ok());
    // `reference.new(person: u)` is validated in the reference's `:create` context, which
    // autosave does not hand on to the person.
    let reference =
        Graph::create(CoolReference::new()).belongs_to(CoolReference::person, renamed());
    // `assert_predicate r, :valid?`: the same boolean.
    check("L96", &reference.validate().is_ok());
}
