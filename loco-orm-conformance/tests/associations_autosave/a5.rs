//! `autosave_association_test.rb`, the rows deferred before unit A5 (D164).
//!
//! A built child is a create shape attached to a `Graph`; a stored record that changed is
//! `Graph::update(..)`; `mark_for_destruction` is `Destroy(record)`; `<<` on a new owner is
//! `Graph::create(owner).has_many(..)`. `Graph::habtm` attaches a record to a
//! `has_and_belongs_to_many` (D164). Nothing is loaded implicitly, so a row that asserts "no
//! queries" is `na`. Whole-record values carry sequence ids and are not compared: the ports
//! check the scalar lines.
#![allow(non_snake_case)]
use crate::habtm::each_habtm_class;
use loco_orm::Destroyed;
use loco_orm_conformance::ar::assoc::a5::*;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::oracle::{check_held, known_gap};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

const BELONGS_TO: &[&str] = &["companies", "posts", "tags", "taggings"];
const HAS_MANY: &[&str] = &["companies", "developers"];

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

macro_rules! client {
    ($name:expr) => {
        Client::new()
            .set(Client::type_, "Client")
            .set(Client::name, $name)
    };
}

async fn firms(tx: &Transaction<'_>) -> i64 {
    Firm::query()
        .filter(Firm::type_.eq("Firm"))
        .count()
        .on(tx)
        .await
        .unwrap() as i64
}

async fn clients(tx: &Transaction<'_>) -> i64 {
    Client::query()
        .filter(Client::type_.eq("Client"))
        .count()
        .on(tx)
        .await
        .unwrap() as i64
}

async fn pirate(tx: &Transaction<'_>) -> Pirate {
    Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap()
}

// ---- default belongs_to ------------------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_save_parent_but_not_invalid_child_2() {
    let cx = Cx::new(BELONGS_TO).await;
    let tx = cx.tx().await;
    let before = firms(&tx).await;
    let graph = || {
        Graph::create(client!("Joe (the Plumber)"))
            .belongs_to(Client::firm, Firm::new().set(Firm::type_, "Firm"))
    };
    check(
        "L391",
        &Graph::create(client!("Joe (the Plumber)"))
            .validate()
            .is_ok(),
    );
    check(
        "L394",
        &Graph::create(Firm::new().set(Firm::type_, "Firm"))
            .validate()
            .is_err(),
    );
    check("L396", &graph().save().on(&tx).await.is_ok());
    check("L397", &(firms(&tx).await == before));
}

#[tokio::test]
async fn autosave_association__test_save_fails_for_invalid_belongs_to() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = AuditLog::new()
        .set(AuditLog::message, " ")
        .set(AuditLog::developer_id, Id::new(0))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = || Graph::of(&log).belongs_to(AuditLog::developer, Developer::new());
    check("L405", &Graph::create(Developer::new()).validate().is_err());
    check("L406", &graph().validate().is_err());
    check("L407", &graph().save().on(&tx).await.is_ok());
    let errors = graph().validate().unwrap_err();
    check(
        "L408",
        &errors
            .on_relation(AuditLog::developer)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn autosave_association__test_save_succeeds_for_invalid_belongs_to_with_validate_false() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let log = AuditLog::new()
        .set(AuditLog::message, " ")
        .set(AuditLog::developer_id, Id::new(0))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = || Graph::of(&log).belongs_to(AuditLog::unvalidated_developer, Developer::new());
    check("L416", &Graph::create(Developer::new()).validate().is_err());
    check("L417", &graph().validate().is_ok());
    check("L418", &graph().save().on(&tx).await.is_ok());
}

#[tokio::test]
async fn autosave_association__test_store_two_association_with_one_save() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // The two customers have a name here, so that swapped keys are seen.
    let order = Graph::create(Order::new())
        .belongs_to(
            Order::billing,
            Customer::new().set(Customer::name, "customer1"),
        )
        .belongs_to(
            Order::shipping,
            Customer::new().set(Customer::name, "customer2"),
        )
        .save_saved()
        .on(&tx)
        .await;
    check("L456", &order.is_ok());
    let order = order.unwrap();
    let named =
        |c: Option<&Customer>, name: &str| c.is_some_and(|c| c.name.as_deref() == Some(name));
    let equal = &["assert_equal"];
    check_held(
        "L457",
        equal,
        named(order.parent(Order::billing), "customer1"),
    );
    check_held(
        "L458",
        equal,
        named(order.parent(Order::shipping), "customer2"),
    );
    let stored = Order::find(order.id).on(&tx).await.unwrap();
    let billing = stored.related(Order::billing).first().on(&tx).await;
    check_held("L462", equal, named(billing.unwrap().as_ref(), "customer1"));
    let shipping = stored.related(Order::shipping).first().on(&tx).await;
    check_held(
        "L463",
        equal,
        named(shipping.unwrap().as_ref(), "customer2"),
    );
    check("L465", &Order::query().count().on(&tx).await.unwrap());
    check("L466", &Customer::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_validation_does_not_validate_stale_association_target() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let valid = Developer::new()
        .set(Developer::name, "Dude")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `auditlog.developer = invalid`, then `auditlog.developer_id = valid.id`.
    let auditlog = Graph::create(AuditLog::new().set(AuditLog::message, "foo"))
        .belongs_to(AuditLog::developer, Developer::new())
        .set(AuditLog::developer_id, valid.id);
    check("L552", &auditlog.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_validation_does_not_validate_non_dirty_association_target() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mouse = Mouse::new()
        .set(Mouse::name, "Will")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Squeak::new()
        .set(Squeak::mouse_id, mouse.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `mouse.name = nil; mouse.save! validate: false`
    let mouse = mouse
        .change()
        .set(Mouse::name, None::<String>)
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    let squeak = Squeak::query().last().on(&tx).await.unwrap().unwrap();
    check("L564", &Graph::of(&squeak).validate().is_ok());
    // `squeak.mouse` loads the parent, which is stored invalid and has no change.
    let loaded = squeak.related(Squeak::mouse).first().on(&tx).await.unwrap();
    check(
        "L565",
        &loaded
            .as_ref()
            .is_some_and(|m| m.id == mouse.id && m.name.is_none()),
    );
    let with_mouse = Graph::of(&squeak).belongs_to(Squeak::mouse, Graph::of(&loaded.unwrap()));
    check("L566", &with_mouse.validate().is_ok());
}

// ---- accepts_nested_attributes on a has_many (molecules) -----------------------------------------

#[tokio::test]
async fn autosave_association__test_invalid_adding_with_nested_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let graph = || {
        Graph::create(Molecule::new())
            .has_many(
                Molecule::electrons,
                Electron::new().set(Electron::name, "electron"),
            )
            .has_many(Molecule::electrons, Electron::new())
    };
    check("L591", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L592",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    check("L593", &graph().save().on(&tx).await.is_ok());
}

#[tokio::test]
async fn autosave_association__test_errors_should_be_indexed_when_global_flag_is_set() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let graph = Graph::create(Molecule::new())
        .has_many(
            Molecule::electrons,
            Electron::new().set(Electron::name, "electron"),
        )
        .has_many(Molecule::electrons, Electron::new());
    check("L621", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L622",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    // `ActiveRecord.index_nested_attribute_errors = true`, for this validation only.
    loco_orm::set_index_nested_attribute_errors(true);
    let invalid = graph.validate();
    loco_orm::set_index_nested_attribute_errors(false);
    check("L623", &invalid.is_err());
    let errors = invalid.unwrap_err();
    check(
        "L624",
        &errors
            .on_assoc_at(Molecule::electrons, 1, Electron::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    check(
        "L625",
        &errors
            .on_assoc(Molecule::electrons, Electron::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

fn error_details<'a>(
    kinds: impl Iterator<Item = &'a loco_orm::error::ErrorKind>,
) -> serde_json::Value {
    serde_json::Value::Array(
        kinds
            .map(|k| serde_json::json!({ ":error": { "__sym": k.code() } }))
            .collect(),
    )
}

#[tokio::test]
async fn autosave_association__test_errors_details_should_be_set() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let graph = Graph::create(Molecule::new())
        .has_many(
            Molecule::electrons,
            Electron::new().set(Electron::name, "electron"),
        )
        .has_many(Molecule::electrons, Electron::new());
    check("L637", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L638",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    let invalid = graph.validate();
    check("L639", &invalid.is_err());
    let errors = invalid.unwrap_err();
    check(
        "L640",
        &error_details(errors.kinds_on_assoc(Molecule::electrons, Electron::name)),
    );
}

#[tokio::test]
async fn autosave_association__test_errors_details_should_be_indexed_when_global_flag_is_set() {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let graph = Graph::create(Molecule::new())
        .has_many(
            Molecule::electrons,
            Electron::new().set(Electron::name, "electron"),
        )
        .has_many(Molecule::electrons, Electron::new());
    check("L797", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L798",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    // `ActiveRecord.index_nested_attribute_errors = true`, for this validation only.
    loco_orm::set_index_nested_attribute_errors(true);
    let invalid = graph.validate();
    loco_orm::set_index_nested_attribute_errors(false);
    check("L799", &invalid.is_err());
    let errors = invalid.unwrap_err();
    check(
        "L800",
        &error_details(errors.kinds_on_assoc_at(Molecule::electrons, 1, Electron::name)),
    );
    check(
        "L801",
        &error_details(errors.kinds_on_assoc(Molecule::electrons, Electron::name)),
    );
}

#[tokio::test]
async fn autosave_association__test_valid_adding_with_nested_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let graph = Graph::create(Molecule::new()).has_many(
        Molecule::electrons,
        Electron::new().set(Electron::name, "electron"),
    );
    check(
        "L813",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    let molecule = graph.save().on(&tx).await;
    check("L814", &molecule.is_ok());
    check(
        "L815",
        &molecule
            .unwrap()
            .related(Molecule::electrons)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

// ---- default has_many --------------------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_invalid_adding() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let before = clients(&tx).await;
    let graph = || Graph::of(&firm).has_many(Firm::clients_of_firm, Client::new());
    // `<<` answers false: the new client is not saved.
    let clients_of_firm = firm.assoc(Firm::clients_of_firm);
    let added = clients_of_firm.create(Client::new()).on(&tx).await;
    check("L824", &added.ok().map(|_| 1_i64));
    check("L825", &(clients(&tx).await == before));
    check("L826", &graph().validate().is_err());
    check("L827", &graph().save().on(&tx).await.is_ok());
    check("L828", &(clients(&tx).await == before));
}

#[tokio::test]
async fn autosave_association__test_invalid_adding_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let (firms_before, clients_before) = (firms(&tx).await, clients(&tx).await);
    let graph = || {
        Graph::create(
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "A New Firm, Inc"),
        )
        .has_many(Firm::clients_of_firm, Client::new())
        .has_many(Firm::clients_of_firm, client!("Apple"))
    };
    check("L834", &(clients(&tx).await == clients_before));
    check("L835", &Graph::create(Client::new()).validate().is_err());
    check("L836", &graph().validate().is_err());
    check("L837", &graph().save().on(&tx).await.is_ok());
    check("L838", &(clients(&tx).await == clients_before));
    check("L839", &(firms(&tx).await == firms_before));
}

#[tokio::test]
async fn autosave_association__test_invalid_adding_with_validate_false() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let before = clients(&tx).await;
    let graph = || Graph::of(&firm).has_many(Firm::unvalidated_clients_of_firm, Client::new());
    // The firm is valid with the invalid client in its target.
    check("L859", &graph().validate().is_ok());
    check("L860", &Graph::create(Client::new()).validate().is_err());
    check("L861", &graph().save().on(&tx).await.is_ok());
    // The invalid client is attempted and left out.
    check("L862", &(clients(&tx).await == before));
}

#[tokio::test]
async fn autosave_association__test_valid_adding_with_validate_false() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let before = clients(&tx).await;
    check("L871", &Graph::of(&firm).validate().is_ok());
    check("L872", &Graph::create(client!("Apple")).validate().is_ok());
    check("L873", &(clients(&tx).await == before));
    let graph = Graph::of(&firm).has_many(Firm::unvalidated_clients_of_firm, client!("Apple"));
    check("L877", &graph.save().on(&tx).await.is_ok());
    check("L878", &(clients(&tx).await == before + 1));
    check("L879", &clients(&tx).await);
}

#[tokio::test]
async fn autosave_association__test_invalid_build() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let before = clients(&tx).await;
    let graph = || Graph::of(&firm).has_many(Firm::clients_of_firm, Client::new());
    let built = graph();
    let targets = built.targets(Firm::clients_of_firm);
    check(
        "L941",
        &(clients(&tx).await == before && targets.last().is_some_and(|c| c.new_record())),
    );
    check("L942", &built.validate().is_err());
    // `clients_of_firm.last` is the built client: the only one attached, new and without a name.
    check_held(
        "L943",
        &["assert_equal"],
        targets.len() == 1
            && targets
                .last()
                .is_some_and(|c| c.new_record() && c.get(Client::name).is_none()),
    );
    check("L944", &graph().save().on(&tx).await.is_ok());
    check("L945", &(clients(&tx).await == before));
    check(
        "L946",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_adding_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let clients_before = clients(&tx).await;
    let graph = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "A New Firm, Inc"),
    )
    .has_many(Firm::clients_of_firm, client!("Natural Company"));
    check("L957", &graph.attached(Firm::clients_of_firm));
    let graph = graph.has_many(Firm::clients_of_firm, client!("Apple"));
    check("L959", &graph.attached(Firm::clients_of_firm));
    check("L961", &firms(&tx).await);
    check("L962", &clients(&tx).await);
    let saved = graph.save().on(&tx).await;
    check("L963", &saved.is_ok());
    let firm = saved.unwrap();
    check("L964", &Firm::find(firm.id).on(&tx).await.is_ok());
    let apple = Client::query()
        .filter(Client::name.eq("Apple"))
        .last()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L965",
        &(apple.is_some() && clients(&tx).await > clients_before),
    );
    let owner = apple.unwrap().related(Client::firm).first().on(&tx).await;
    check_held(
        "L966",
        &["assert_equal"],
        owner
            .unwrap()
            .is_some_and(|f| f.id == firm.id && f.name.as_deref() == Some("A New Firm, Inc")),
    );
    check("L967", &firms(&tx).await);
    check("L968", &clients(&tx).await);
    let rows = firm
        .related(Firm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L970", &rows.len());
    check(
        "L971",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_build_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let (graph, sql, control) = capture_counted(async {
        Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
            .has_many(Firm::clients_of_firm, client!("Another Client"))
    })
    .await;
    check("L1033", &(sql.statements.len() + control));
    // Only the built client is held: the stored ones were not read.
    check("L1034", &(graph.attached(Firm::clients_of_firm) == 1));
    let (saved, sql, control) = capture_counted(graph.save().on(&tx)).await;
    check("L1037", &(sql.statements.len() + control));
    let firm = saved.expect("saved");
    let rows = firm
        .related(Firm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1038",
        &rows
            .iter()
            .any(|c| c.name.as_deref() == Some("Another Client")),
    );
    check("L1039", &rows.len());
}

#[tokio::test]
async fn autosave_association__test_build_many_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let (graph, sql, control) = capture_counted(async {
        Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
            .has_many(Firm::clients_of_firm, client!("Another Client"))
            .has_many(Firm::clients_of_firm, client!("Another Client II"))
    })
    .await;
    check("L1045", &(sql.statements.len() + control));
    let (saved, sql, control) = capture_counted(graph.save().on(&tx)).await;
    check("L1048", &(sql.statements.len() + control));
    let firm = saved.expect("saved");
    let rows = firm
        .related(Firm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1049", &rows.len());
}

#[tokio::test]
async fn autosave_association__test_build_via_block_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    // `build { |client| client.name = .. }`: a shape is set before it is attached, so there is no
    // block to call. That the block is given the built client is not checked.
    let (graph, sql, control) = capture_counted(async {
        Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
            .has_many(Firm::clients_of_firm, client!("Another Client"))
    })
    .await;
    check("L1055", &(sql.statements.len() + control));
    // Only the built client is held: the stored ones were not read.
    check("L1056", &(graph.attached(Firm::clients_of_firm) == 1));
    let (saved, sql, control) = capture_counted(graph.save().on(&tx)).await;
    check("L1059", &(sql.statements.len() + control));
    let firm = saved.expect("saved");
    let rows = firm
        .related(Firm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1060",
        &rows
            .iter()
            .any(|c| c.name.as_deref() == Some("Another Client")),
    );
    check("L1061", &rows.len());
}

#[tokio::test]
async fn autosave_association__test_build_many_via_block_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    // `build([{ name: .. }, { name: .. }]) { |client| client.name = "changed" }`: each shape is
    // renamed before it is attached. That a block is given both clients is not checked.
    let [one, two] = ["Another Client", "Another Client II"]
        .map(|name| client!(name).set(Client::name, "changed"));
    let (graph, sql, control) = capture_counted(async {
        Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
            .has_many(Firm::clients_of_firm, one)
            .has_many(Firm::clients_of_firm, two)
    })
    .await;
    check("L1067", &(sql.statements.len() + control));
    let (saved, sql, control) = capture_counted(graph.save().on(&tx)).await;
    check("L1074", &(sql.statements.len() + control));
    let firm = saved.expect("saved");
    let rows = firm
        .related(Firm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1075", &rows.len());
}

#[tokio::test]
async fn autosave_association__test_replace_on_new_object() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    // `firm.clients = [companies(:second_client), Client.new("New Client")]` on a new firm.
    let second = Client::find(3).on(&tx).await.unwrap();
    let graph = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "New Firm"),
    )
    .has_many(Firm::clients, Graph::update(second.change()))
    .has_many(Firm::clients, client!("New Client"));
    let firm = graph.save().on(&tx).await;
    check("L1081", &firm.is_ok());
    let firm = firm.unwrap();
    let rows = firm.related(Firm::clients).all().on(&tx).await.unwrap();
    check("L1083", &rows.len());
    let new_client = Client::query()
        .filter(Client::name.eq("New Client"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("New Client");
    check_held(
        "L1084",
        &["assert_includes"],
        rows.iter().any(|c| c.id == new_client.id),
    );
}

#[tokio::test]
async fn autosave_association__test_replace_on_duplicated_object() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let stored = Firm::new()
        .set(Firm::type_, "Firm")
        .set(Firm::name, "New Firm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let second = Client::find(3).on(&tx).await.unwrap();
    // `Firm.create!(..).dup` is a new record with the same attributes.
    let graph = Graph::create(Firm::new_from(&stored))
        .has_many(Firm::clients, Graph::update(second.change()))
        .has_many(Firm::clients, client!("New Client"));
    let firm = graph.save().on(&tx).await;
    check("L1090", &firm.is_ok());
    let firm = firm.unwrap();
    let rows = firm.related(Firm::clients).all().on(&tx).await.unwrap();
    check("L1092", &rows.len());
    let new_client = Client::query()
        .filter(Client::name.eq("New Client"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("New Client");
    check_held(
        "L1093",
        &["assert_includes"],
        rows.iter().any(|c| c.id == new_client.id),
    );
}

// ---- autosave on a new record can be disabled per relationship ---------------------------------

#[tokio::test]
async fn autosave_association__test_autosave_new_record_on_belongs_to_can_be_disabled_per_relationship(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = firms(&tx).await;
    let account = || Account::new().set(Account::credit_limit, 1000);
    check("L1108", &(firms(&tx).await == before));
    Graph::create(account())
        .belongs_to(
            Account::firm,
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "some firm"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1112", &(firms(&tx).await == before + 1));
    check("L1117", &(firms(&tx).await == before + 1));
    Graph::create(account())
        .belongs_to(
            Account::unautosaved_firm,
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "some firm"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1121", &(firms(&tx).await == before + 1));
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_on_has_one_can_be_disabled_per_relationship(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = Account::query().count().on(&tx).await.unwrap();
    let firm = || {
        Graph::create(
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "some firm"),
        )
    };
    check(
        "L1128",
        &(Account::query().count().on(&tx).await.unwrap() == before),
    );
    firm()
        .has_one(
            Firm::account,
            Account::new().set(Account::credit_limit, 1000),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1132",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
    firm()
        .has_one(
            Firm::unautosaved_account,
            Account::new().set(Account::credit_limit, 1000),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1139",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
    check(
        "L1143",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_on_has_many_can_be_disabled_per_relationship(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = Account::query().count().on(&tx).await.unwrap();
    let firm = || {
        Graph::create(
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "some firm"),
        )
    };
    check(
        "L1150",
        &(Account::query().count().on(&tx).await.unwrap() == before),
    );
    firm()
        .has_many(
            Firm::accounts,
            Account::new().set(Account::credit_limit, 1000),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1154",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
    check(
        "L1159",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
    firm()
        .has_many(
            Firm::unautosaved_accounts,
            Account::new().set(Account::credit_limit, 1000),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1163",
        &(Account::query().count().on(&tx).await.unwrap() == before + 1),
    );
}

// ---- validation of the associated records ------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_associations() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let bird = Bird::new()
        .set(Bird::name, "birds_1")
        .set(Bird::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2233", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).has_many(
        Pirate::birds,
        Graph::update(bird.change().set(Bird::name, "")),
    );
    check("L2236", &graph.validate().is_err());
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_associations_with_validate_true()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .set(Ship::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2293", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).has_one(
        Pirate::ship,
        Graph::update(ship.change().set(Ship::name, "")),
    );
    check("L2295", &graph.validate().is_err());
}

#[tokio::test]
async fn autosave_association__test_should_not_automatically_add_validate_associations_without_validate_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .set(Ship::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2299", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).has_one(
        Pirate::non_validated_ship,
        Graph::update(ship.change().set(Ship::name, "")),
    );
    check("L2301", &graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_associations_with_validate_true_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    check("L2312", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).belongs_to(Pirate::parrot, Parrot::new().set(Parrot::name, ""));
    check("L2314", &graph.validate().is_err());
}

#[tokio::test]
async fn autosave_association__test_should_not_automatically_validate_associations_without_validate_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    check("L2318", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).belongs_to(
        Pirate::non_validated_parrot,
        Parrot::new().set(Parrot::name, ""),
    );
    check("L2320", &graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_associations_with_validate_true_3(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    check("L2338", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).habtm(Pirate::parrots, Parrot::new().set(Parrot::name, ""));
    check("L2341", &graph.validate().is_err());
}

#[tokio::test]
async fn autosave_association__test_should_not_automatically_validate_associations_without_validate_true_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    check("L2345", &Graph::of(&pirate).validate().is_ok());
    let graph = Graph::of(&pirate).habtm(
        Pirate::non_validated_parrots,
        Parrot::new().set(Parrot::name, ""),
    );
    check("L2348", &graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_merge_errors_on_the_associated_models_onto_the_parent_even_if_it_is_not_valid_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // Both children are blank: one message for the two.
    macro_rules! merged {
        ($Child:ty, $rel:expr, $catchphrase:expr, $graph:expr) => {{
            let errors = $graph.validate();
            check("L2086", &errors.is_err());
            let errors = errors.unwrap_err();
            check(
                "L2087",
                &errors
                    .on_assoc($rel, <$Child>::name)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
            check("L2088", &(errors.on($catchphrase).count() > 0));
        }};
    }
    let pirate = pirate(&tx).await;
    let mut birds = Vec::new();
    for name in ["Posideons Killer", "Killer bandita Dionne"] {
        let bird = Bird::new()
            .set(Bird::name, name)
            .set(Bird::pirate_id, pirate.id);
        birds.push(bird.create().on(&tx).await.unwrap());
    }
    let blank = |b: &Bird| Graph::update(b.clone().change().set(Bird::name, ""));
    merged!(
        Bird,
        Pirate::birds,
        Pirate::catchphrase,
        Graph::update(pirate.change().set(Pirate::catchphrase, None::<String>))
            .has_many(Pirate::birds, blank(&birds[0]))
            .has_many(Pirate::birds, blank(&birds[1]))
    );
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let blank = |p: &$Parrot| Graph::update(p.clone().change().set(<$Parrot>::name, ""));
            merged!(
                $Parrot,
                $rel,
                <$Pirate>::catchphrase,
                Graph::update(pirate.change().set(<$Pirate>::catchphrase, None::<String>))
                    .habtm_loaded($rel, blank(&parrots[0]))
                    .habtm_loaded($rel, blank(&parrots[1]))
            );
        }};
    }
    each_habtm_class!(habtm);
}

/// `Pirate` with the ship that has both rules.
#[model(table_name = "pirates")]
#[has_one(ship: FormattedShip, foreign_key = pirate_id, autosave)]
pub struct FormattedPirate {
    pub id: Id<FormattedPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}

#[tokio::test]
async fn autosave_association__test_should_not_ignore_different_error_messages_on_the_same_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Ship.validates_format_of :name, with: /\w/` next to the presence rule.
    let ship = FormattedShip::new()
        .set(FormattedShip::name, "Nights Dirty Lightning")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let pirate = FormattedPirate::new()
        .set(FormattedPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let invalid = Graph::update(
        pirate
            .change()
            .set(FormattedPirate::catchphrase, None::<String>),
    )
    .has_one(
        FormattedPirate::ship,
        Graph::update(ship.change().set(FormattedShip::name, "")),
    )
    .validate();
    check("L1733", &invalid.is_err());
    check(
        "L1734",
        &invalid
            .unwrap_err()
            .on_assoc(FormattedPirate::ship, FormattedShip::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

// ---- destroy as part of autosave -----------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_has_many_if_destroyed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let bird = Bird::new()
        .set(Bird::name, "birds_1")
        .set(Bird::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let invalid = Graph::of(&pirate).has_many(
        Pirate::birds,
        Graph::update(bird.clone().change().set(Bird::name, "")),
    );
    check("L1388", &invalid.validate().is_err());
    // `birds.each(&:destroy)`: the destroyed bird, still blank, stays in the collection.
    bird.clone().destroy().on(&tx).await.unwrap();
    let blank = Bird {
        name: Some(String::new()),
        ..bird
    };
    let graph = Graph::of(&pirate).has_many(Pirate::birds, Destroyed(blank));
    check("L1391", &graph.validate().is_ok());
}

#[tokio::test]
#[allow(
    clippy::match_wildcard_for_single_variants,
    reason = "the wildcard stands for every other dialect; test code"
)]
async fn autosave_association__test_should_not_resave_destroyed_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // Rails' pirate is the one the run reached (19 on SQLite, 20 on PostgreSQL): its id is in the
    // recorded statement.
    let rails_id = match Dialect::current() {
        Dialect::Postgres => 20,
        _ => 19,
    };
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .set(Pirate::id, Id::<Pirate>::new(rails_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    pirate
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
    // `@pirate.birds.first.destroy`, then `@pirate.save!`: the destroyed child is not written back.
    let first = pirate
        .related(Pirate::birds)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    first.clone().destroy().on(&tx).await.unwrap();
    // The destroyed bird, renamed in memory, is still in the collection that is saved.
    let first = Bird {
        name: Some("renamed".to_owned()),
        ..first
    };
    Graph::of(&pirate)
        .has_many(Pirate::birds, Destroyed(first))
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `assert_empty @pirate.reload.birds` records the unloaded relation's SQL (Rails L1366).
    let pirate = Pirate::find(pirate.id).on(&tx).await.unwrap();
    let (rows, sql) = capture(pirate.related(Pirate::birds).all().on(&tx)).await;
    check_relation_sql("L1366", &sql);
    if !rows.unwrap().is_empty() {
        panic!("a destroyed bird was written back by the owner's save");
    }
}

#[tokio::test]
async fn autosave_association__test_should_save_changed_child_objects_if_parent_is_saved() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .set(Ship::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let parrot = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "Posideons Killer"))
        .on(&tx)
        .await
        .unwrap();
    // `@parrot.name = "NewName"; @ship.save`: the ship saves its pirate, the pirate its parrots.
    Graph::of(&ship)
        .belongs_to(
            Ship::pirate,
            Graph::of(&pirate).habtm(
                Pirate::parrots,
                Graph::update(parrot.clone().change().set(Parrot::name, "NewName")),
            ),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1342",
        &Parrot::find(parrot.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn autosave_association__test_should_destroy_habtm_as_part_of_the_save_transaction_if_they_were_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let first = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_0"))
        .on(&tx)
        .await
        .unwrap();
    let second = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_1"))
        .on(&tx)
        .await
        .unwrap();
    let held = Graph::of(&pirate)
        .habtm(Pirate::parrots, Graph::of(&first))
        .habtm(Pirate::parrots, Graph::of(&second));
    check(
        "L1485",
        &held
            .targets(Pirate::parrots)
            .iter()
            .any(|p| p.marked_for_destruction()),
    );
    let before = Parrot::query().count().on(&tx).await.unwrap();
    let marked = Graph::of(&pirate)
        .habtm(Pirate::parrots, Destroy(first))
        .habtm(Pirate::parrots, Destroy(second));
    marked.save().on(&tx).await.unwrap();
    // `assert_no_difference "Parrot.count"`: the join rows go, the parrots stay.
    check(
        "L1488",
        &(Parrot::query().count().on(&tx).await.unwrap() as i64 - before as i64),
    );
    let left = pirate.related(Pirate::parrots).all().on(&tx).await.unwrap();
    check_held("L1492", &["assert_empty"], left.is_empty());
    let joined = pirate
        .related(Pirate::parrots)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check_held("L1495", &["assert_empty"], joined == 0);
}

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_habtm_if_marked_for_destruction() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let first = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_0"))
        .on(&tx)
        .await
        .unwrap();
    let second = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_1"))
        .on(&tx)
        .await
        .unwrap();
    let renamed = || {
        Graph::of(&pirate)
            .habtm(
                Pirate::parrots,
                Graph::update(first.clone().change().set(Parrot::name, "")),
            )
            .habtm(
                Pirate::parrots,
                Graph::update(second.clone().change().set(Parrot::name, "")),
            )
    };
    check("L1502", &renamed().validate().is_err());
    // The parrots are still blank when they are marked: validated, either would stop the save.
    let blank =
        |p: &Parrot| Graph::update(p.clone().change().set(Parrot::name, "")).mark_for_destruction();
    let saved = Graph::of(&pirate)
        .habtm(Pirate::parrots, blank(&first))
        .habtm(Pirate::parrots, blank(&second))
        .save()
        .on(&tx)
        .await;
    check("L1506", &i64::from(saved.is_err()));
    check("L1507", &i64::from(saved.is_err()));
    let left = pirate.related(Pirate::parrots).all().on(&tx).await.unwrap();
    check_held("L1512", &["assert_empty"], left.is_empty());
}

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_habtm_if_destroyed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let parrot = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_1"))
        .on(&tx)
        .await
        .unwrap();
    let invalid = Graph::of(&pirate).habtm(
        Pirate::parrots,
        Graph::update(parrot.clone().change().set(Parrot::name, "")),
    );
    check("L1519", &invalid.validate().is_err());
    // `parrots.each(&:destroy)`: the destroyed parrot, still blank, stays in the collection.
    parrot.clone().destroy().on(&tx).await.unwrap();
    let blank = Parrot {
        name: Some(String::new()),
        ..parrot
    };
    let graph = Graph::of(&pirate).habtm(Pirate::parrots, Destroyed(blank));
    check("L1522", &graph.validate().is_ok());
}

#[tokio::test]
async fn autosave_association__test_should_be_valid_on_habtm_if_persisted_and_unchanged() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let parrot = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_1"))
        .on(&tx)
        .await
        .unwrap();
    // `parrot.update_column(:name, "")`: stored without validation.
    let parrot = parrot
        .clone()
        .change()
        .set(Parrot::name, "")
        .skip_validation()
        .update()
        .on(&tx)
        .await
        .unwrap();
    let parrot = Parrot::find(parrot.id).on(&tx).await.unwrap();
    check("L1529", &Graph::of(&parrot).validate().is_err());
    // The unchanged stored parrot is not validated again.
    let graph = Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr"))
        .habtm(Pirate::parrots, Graph::of(&parrot));
    graph.save().on(&tx).await.unwrap();
}

#[tokio::test]
async fn autosave_association__test_should_update_children_when_autosave_is_true_and_parent_is_new_but_child_is_not(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let parrot = Parrot::new()
        .set(Parrot::name, "Polly")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Graph::create(Pirate::new().set(Pirate::catchphrase, "Arrrr"))
        .habtm(
            Pirate::parrots,
            Graph::update(parrot.clone().change().set(Parrot::name, "Squawky")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2040",
        &Parrot::find(parrot.id).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn autosave_association__test_should_not_update_children_when_parent_creation_with_no_reason()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let parrot = Parrot::new()
        .set(Parrot::name, "Polly")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2045", &parrot.updated_count);
    // `parrot_ids: [parrot.id]` links the stored parrot and writes nothing to it.
    Graph::create(Pirate::new().set(Pirate::catchphrase, "Arrrr"))
        .set_ids(Pirate::parrots, [parrot.id])
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2048",
        &Parrot::find(parrot.id).on(&tx).await.unwrap().updated_count,
    );
}

/// `PostWithAfterCreateCallback`: `has_many :comments`, `has_and_belongs_to_many :categories` and
/// `after_create { update_attribute(:author_id, comments.first.id) }`.
#[model(table_name = "posts", callbacks)]
#[has_many(comments: AfterCreateComment, foreign_key = post_id)]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct AfterCreatePost {
    pub id: Id<AfterCreatePost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "comments")]
pub struct AfterCreateComment {
    pub id: Id<AfterCreateComment>,
    pub post_id: Id<AfterCreatePost>,
    pub body: String,
}

impl Callbacks for AfterCreatePost {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.autosave(Self::comments);
    }

    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            let first = self.related(Self::comments).first().on(db).await?;
            if let Some(comment) = first {
                self.clone()
                    .change()
                    .set(Self::author_id, comment.id.into_inner())
                    .update_in_hook()
                    .on(db)
                    .await?;
            }
        }
        Ok(())
    }
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_with_after_create_callback_and_habtm_association(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = Graph::create(
        AfterCreatePost::new()
            .set(AfterCreatePost::title, "Captain Murphy")
            .set(AfterCreatePost::body, "is back"),
    )
    .has_many(
        AfterCreatePost::comments,
        AfterCreateComment::new().set(AfterCreateComment::body, "foo"),
    )
    .habtm(
        AfterCreatePost::categories,
        Category::new().set(Category::name, "bar"),
    )
    .save()
    .on(&tx)
    .await
    .unwrap();
    // The `after_create` ran, with the comment and the category in the same save.
    AfterCreatePost::find(post.id)
        .on(&tx)
        .await
        .unwrap()
        .author_id
        .expect("the callback writes the author");
    check(
        "L1180",
        &post
            .related(AfterCreatePost::categories)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_should_save_with_non_nullable_foreign_keys() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `child = parent.comments.build; child.save!`: the unsaved parent is saved first.
    let comment = Graph::create(Comment::new().set(Comment::body, "..."))
        .belongs_to(
            Comment::post,
            Post::new().set(Post::title, "foo").set(Post::body, "..."),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L2006", &Post::find(comment.post_id).on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_autosave_with_touch_should_not_raise_system_stack_error() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let invoice = Invoice::new().create().on(&tx).await.unwrap();
    let item = invoice
        .assoc(Invoice::line_items)
        .create(LineItem::new().set(LineItem::amount, 10))
        .on(&tx)
        .await;
    check("L2386", &item.unwrap());
}

#[tokio::test]
async fn autosave_association__test_store_association_with_a_polymorphic_relationship() {
    let cx = Cx::new(BELONGS_TO).await;
    let tx = cx.tx().await;
    let tag = Tag::find(2).on(&tx).await.unwrap();
    let post = Post::find(2).on(&tx).await.unwrap();
    tag.assoc(Tag::tagging)
        .create(Tagging::new().set(Tagging::taggable, TaggingTaggable::Post(post.id)))
        .on(&tx)
        .await
        .unwrap();
    check("L534", &Tagging::query().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn autosave_association__test_assign_ids() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    // `firm.client_ids = [first_client.id, second_client.id]` on a new firm.
    let firm = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "Apple"),
    )
    .set_ids(Firm::clients, [Id::new(2), Id::new(3)])
    .save()
    .on(&tx)
    .await
    .unwrap();
    let rows = firm.related(Firm::clients).all().on(&tx).await.unwrap();
    check("L979", &rows.len());
    check_held(
        "L980",
        &["assert_includes"],
        rows.iter().any(|c| c.id == Id::new(3)),
    );
}

#[tokio::test]
async fn autosave_association__test_rollbacks_whole_transaction_and_raises_activerecord_recordinvalid_when_associations_fail_to_save_due_to_uniqueness_validation_failure(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = || {
        Graph::create(Author::new().set(Author::name, "DHH"))
            .has_many(
                Author::published_books,
                PublishedBook::new()
                    .set(PublishedBook::name, "Rework")
                    .set(PublishedBook::isbn, "1234"),
            )
            .has_many(
                Author::published_books,
                PublishedBook::new()
                    .set(PublishedBook::name, "Remote")
                    .set(PublishedBook::isbn, "1234"),
            )
    };
    let books = PublishedBook::query().count().on(&tx).await.unwrap() as i64;
    let before = Author::query().count().on(&tx).await.unwrap() as i64;
    // `save!` raises RecordInvalid: the whole transaction is rolled back.
    let error = author().save().on(&tx).await.unwrap_err();
    check_held(
        "L2243/0:assert",
        &["assert"],
        matches!(error, Error::Validation(_)),
    );
    check("L2243/1:assert_equal", &error.to_string());
    check(
        "L2243",
        &(Author::query().count().on(&tx).await.unwrap() as i64 - before
            + PublishedBook::query().count().on(&tx).await.unwrap() as i64
            - books),
    );
    check("L2253", &Author::query().count().on(&tx).await.unwrap());
    check(
        "L2254",
        &PublishedBook::query().count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_rollbacks_whole_transaction_when_associations_fail_to_save_due_to_uniqueness_validation_failure(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = Graph::create(Author::new().set(Author::name, "DHH"))
        .has_many(
            Author::published_books,
            PublishedBook::new()
                .set(PublishedBook::name, "Rework")
                .set(PublishedBook::isbn, "1234"),
        )
        .has_many(
            Author::published_books,
            PublishedBook::new()
                .set(PublishedBook::name, "Remote")
                .set(PublishedBook::isbn, "1234"),
        );
    let books = PublishedBook::query().count().on(&tx).await.unwrap() as i64;
    let before = Author::query().count().on(&tx).await.unwrap() as i64;
    let saved = author.save().on(&tx).await;
    // `save` returns false: the rule failed, not the database.
    check("L2261/0:refute", &saved.is_ok());
    check_held(
        "L2261/1:assert",
        &["assert"],
        matches!(saved, Err(Error::Validation(_))),
    );
    check(
        "L2261",
        &(Author::query().count().on(&tx).await.unwrap() as i64 - before
            + PublishedBook::query().count().on(&tx).await.unwrap() as i64
            - books),
    );
    check("L2271", &Author::query().count().on(&tx).await.unwrap());
    check(
        "L2272",
        &PublishedBook::query().count().on(&tx).await.unwrap(),
    );
}

// ---- rows that were gaps before the review ----------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_foreign_key_attribute_is_not_set_unless_changed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Eye.create!(iris_with_read_only_foreign_key_attributes: { color: "honey" })`
    let eye = Graph::create(Eye::new())
        .has_one(Eye::iris, Iris::new().set(Iris::color, "honey"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let iris = eye
        .related(Eye::iris)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `eye.update!(override_..: true)` sets the iris colour: the readonly key is not written.
    let saved = Graph::of(&eye)
        .has_one(
            Eye::iris,
            Graph::update(iris.change().set(Iris::color, "blue")),
        )
        .save()
        .on(&tx);
    let (saved, sql) = capture(saved).await;
    check("L380", &saved.is_ok());
    // `eye_id` is `attr_readonly`: the update that writes the colour must not name it.
    let updates = sql.statements.iter().filter(|s| s.contains("UPDATE"));
    let updates: Vec<_> = updates.collect();
    if !matches!(updates[..], [one] if one.contains("color") && !one.contains("eye_id")) {
        panic!("one update, of the colour and not of the read-only key: {updates:?}");
    }
}

#[tokio::test]
async fn autosave_association__test_parent_should_not_get_saved_with_duplicate_children_records() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let replies = || Reply::query().count();
    let unique = || {
        SillyUniqueReply::query()
            .filter(SillyUniqueReply::type_.eq("SillyUniqueReply"))
            .count()
    };
    let before = replies().on(&tx).await.unwrap() as i64;
    let unique_before = unique().on(&tx).await.unwrap() as i64;
    let same = || {
        SillyUniqueReply::new()
            .set(SillyUniqueReply::type_, "SillyUniqueReply")
            .set(SillyUniqueReply::content, "Best content")
    };
    let saved = Graph::create(Reply::new().set(Reply::type_, "Reply"))
        .has_many(Reply::silly_unique_replies, same())
        .has_many(Reply::silly_unique_replies, same())
        .index_errors()
        .save()
        .on(&tx)
        .await;
    check("L919/0:refute", &saved.is_ok());
    // The second one is taken: the parent is not saved either.
    let errors = match saved {
        Err(Error::Validation(errors)) => errors,
        other => panic!("not a validation error: {:?}", other.err()),
    };
    check(
        "L919/2:assert_equal",
        &errors
            .on_relation(Reply::silly_unique_replies)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    let of = |at: usize| {
        errors
            .of_child(Reply::silly_unique_replies, at)
            .map(|child| child.on(SillyUniqueReply::content).to_vec())
            .unwrap_or_default()
    };
    check_held(
        "L919/4:assert_empty",
        &["assert_empty"],
        errors.of_child(Reply::silly_unique_replies, 0).is_none(),
    );
    check("L919/7:assert_equal", &of(1));
    check(
        "L919/10:assert_equal",
        &(unique().on(&tx).await.unwrap() as i64 - unique_before),
    );
    check(
        "L919/13:assert_equal",
        &(replies().on(&tx).await.unwrap() as i64 - before),
    );
}

#[tokio::test]
async fn autosave_association__test_adding_unsavable_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (firms_before, clients_before) = (firms(&tx).await, clients(&tx).await);
    let graph = || {
        Graph::create(
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "A New Firm, Inc"),
        )
        .has_many(
            Firm::unsavable_clients,
            UnsavableClient::new()
                .set(UnsavableClient::type_, "Client")
                .set(UnsavableClient::name, "Apple")
                .set(UnsavableClient::description, THROW_ON_SAVE),
        )
    };
    check(
        "L847",
        &Graph::create(UnsavableClient::new().set(UnsavableClient::name, "Apple"))
            .validate()
            .is_ok(),
    );
    check("L848", &graph().validate().is_ok());
    check("L849", &graph().save().on(&tx).await.is_ok());
    check("L850", &(firms(&tx).await == firms_before));
    check("L851", &(clients(&tx).await == clients_before));
}

/// A pirate's treasure with one estimate stored invalid (`estimate.update_columns(price: "not a
/// number")`: a negative price stands for it, see `a5::is_a_number`).
async fn treasure_with_invalid_estimate(tx: &Transaction<'_>) -> (PirateTreasure, PriceEstimate) {
    let pirate = pirate(tx).await;
    let treasure = pirate
        .assoc(Pirate::treasures)
        .create(PirateTreasure::new().set(PirateTreasure::name, "gold"))
        .on(tx)
        .await
        .unwrap();
    let estimate = treasure
        .assoc(PirateTreasure::price_estimates)
        .create(PriceEstimate::new().set(PriceEstimate::price, 1))
        .on(tx)
        .await
        .unwrap();
    let estimate = estimate
        .change()
        .set(PriceEstimate::price, -1)
        .skip_validation()
        .update()
        .on(tx)
        .await
        .unwrap();
    (treasure, estimate)
}

#[tokio::test]
async fn autosave_association__test_should_be_invalid_on_habtm_when_any_record_in_the_association_chain_is_invalid_and_was_changed(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (treasure, estimate) = treasure_with_invalid_estimate(&tx).await;
    check("L1541", &Graph::of(&estimate).validate().is_err());
    let graph = || {
        Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr")).has_many(
            Pirate::treasures,
            Graph::of(&treasure).has_many(
                PirateTreasure::price_estimates,
                Graph::update(estimate.clone().change().set(PriceEstimate::price, -2)),
            ),
        )
    };
    check_err("L1550", &graph().save().on(&tx).await);
    check("L1553", &graph().validate().unwrap_err().full_messages());
}

#[tokio::test]
async fn autosave_association__test_should_be_invalid_on_habtm_when_any_record_in_the_association_chain_is_invalid_and_was_changed_with_autosave(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (treasure, estimate) = treasure_with_invalid_estimate(&tx).await;
    check("L1570", &Graph::of(&estimate).validate().is_err());
    // Rails declares `great_treasures` on an anonymous subclass of `Pirate`; here it is a relation of
    // `Pirate` itself, so that the subclass inherits the validation is not checked.
    let graph = || {
        Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr")).has_many(
            Pirate::great_treasures,
            Graph::of(&treasure).has_many(
                PirateTreasure::price_estimates,
                Graph::update(estimate.clone().change().set(PriceEstimate::price, -2)),
            ),
        )
    };
    check_err("L1579", &graph().save().on(&tx).await);
    check("L1582", &graph().validate().unwrap_err().full_messages());
}

#[tokio::test]
async fn autosave_association__test_should_be_valid_on_habtm_when_any_record_in_the_association_chain_is_invalid_but_was_not_changed(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (treasure, estimate) = treasure_with_invalid_estimate(&tx).await;
    check("L1590", &Graph::of(&estimate).validate().is_err());
    let saved = Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr"))
        .has_many(
            Pirate::treasures,
            Graph::of(&treasure).has_many(PirateTreasure::price_estimates, Graph::of(&estimate)),
        )
        .save()
        .on(&tx)
        .await;
    check("L1598", &saved.is_ok());
}

/// `client.build_firm(name: "Apple"); client.save!; assert_no_queries { client.firm }`: the saved
/// graph keeps the parent it built (`Saved::parent`, D205), so reading it sends nothing.
#[tokio::test]
async fn autosave_association__test_build_and_then_save_parent_should_not_reload_target() {
    let cx = Cx::new(BELONGS_TO).await;
    let tx = cx.tx().await;
    let client = Client::query()
        .filter(Client::type_.eq("Client"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let saved = Graph::of(&client)
        .belongs_to(
            Client::firm,
            Firm::new()
                .set(Firm::type_, "Firm")
                .set(Firm::name, "Apple"),
        )
        .save_saved()
        .on(&tx)
        .await
        .unwrap();
    let (firm, sql) = capture(async { saved.parent(Client::firm).cloned() }).await;
    check("L541", &sql.statements.len());
    // The parent held is the one built, stored under the client's key.
    let stored = Firm::query().filter(Firm::name.eq("Apple")).first();
    let apple = stored.on(&tx).await.unwrap().map(|f| f.id);
    check_held(
        "L541/0:assert_equal",
        &["assert_equal"],
        firm.is_some_and(|f| f.name.as_deref() == Some("Apple") && Some(f.id) == apple)
            && saved.client_of == apple,
    );
}

/// `@pirate.parrots.each(&:mark_for_destruction); @pirate.save`, then a second `save` inside
/// `assert_no_queries`: the destroyed parrot is still held and nothing is sent for it again.
#[tokio::test]
async fn autosave_association__test_a_child_marked_for_destruction_should_not_be_destroyed_twice_while_saving_habtm(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let pirate = pirate(&tx).await;
    let parrot = pirate
        .assoc(Pirate::parrots)
        .create(Parrot::new().set(Parrot::name, "parrots_1"))
        .on(&tx)
        .await
        .unwrap();
    let first = Graph::of(&pirate)
        .habtm(Pirate::parrots, Destroy(parrot.clone()))
        .save()
        .on(&tx)
        .await;
    check("L1607", &first.is_ok());
    let saved = first.unwrap();
    let left = saved
        .related(Pirate::parrots)
        .count()
        .on(&tx)
        .await
        .unwrap();
    // The save destroyed the marked parrot: the second one has nothing left to destroy.
    if left != 0 {
        panic!("{left} parrots survived the first save");
    }
    let held = Graph::of(&saved).habtm(Pirate::parrots, Destroyed(parrot));
    let (second, sql) = capture(held.save().on(&tx)).await;
    second.unwrap();
    check("L1610", &sql.statements.len());
}

/// `tagging.reset_tag; assert_no_queries { tagging.save! }`: a graph with nothing attached and
/// nothing changed sends no statement, and nothing is loaded to find out.
#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_model_2() {
    let cx = Cx::new(BELONGS_TO).await;
    let tx = cx.tx().await;
    let tagging = Tagging::find(1).on(&tx).await.unwrap();
    let (saved, sql) = capture(Graph::of(&tagging).save().on(&tx)).await;
    saved.unwrap();
    check("L578", &sql.statements.len());
}
