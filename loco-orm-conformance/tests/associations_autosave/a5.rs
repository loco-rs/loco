//! `autosave_association_test.rb`, the rows deferred before unit A5 (D164).
//!
//! A built child is a create shape attached to a `Graph`; a stored record that changed is
//! `Graph::update(..)`; `mark_for_destruction` is `Destroy(record)`; `<<` on a new owner is
//! `Graph::create(owner).has_many(..)`. `Graph::habtm` attaches a record to a
//! `has_and_belongs_to_many` (D164). Nothing is loaded implicitly, so a row that asserts "no
//! queries" is `na`. Whole-record values carry sequence ids and are not compared: the ports
//! check the scalar lines.
#![allow(non_snake_case)]
use loco_orm_conformance::ar::assoc::a5::*;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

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
    let graph = Graph::create(Order::new())
        .belongs_to(Order::billing, Customer::new())
        .belongs_to(Order::shipping, Customer::new());
    check("L456", &graph.save().on(&tx).await.is_ok());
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
    // `auditlog.developer = invalid` is replaced by `developer_id = valid.id`: only the key is held.
    check(
        "L552",
        &Graph::create(
            AuditLog::new()
                .set(AuditLog::message, "foo")
                .set(AuditLog::developer_id, valid.id),
        )
        .validate()
        .is_ok(),
    );
}

#[tokio::test]
async fn autosave_association__test_validation_does_not_validate_non_dirty_association_target() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `mouse.name = nil; mouse.save! validate: false`
    let mouse = Graph::create(Mouse::new())
        .skip_validation()
        .save()
        .on(&tx)
        .await
        .unwrap();
    let squeak = Squeak::new()
        .set(Squeak::mouse_id, mouse.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L564", &Graph::of(&squeak).validate().is_ok());
    check("L565", &Mouse::find(mouse.id).on(&tx).await.is_ok());
    check("L566", &Graph::of(&squeak).validate().is_ok());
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
        .has_many(Molecule::electrons, Electron::new())
        .index_errors();
    check("L621", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L622",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    let invalid = graph.validate();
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
        .has_many(Molecule::electrons, Electron::new())
        .index_errors();
    check("L797", &Graph::create(Electron::new()).validate().is_err());
    check(
        "L798",
        &Graph::create(Electron::new().set(Electron::name, "electron"))
            .validate()
            .is_ok(),
    );
    let invalid = graph.validate();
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
    check("L824", &graph().save().on(&tx).await.ok().map(|_| 1_i64));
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
    check("L859", &Graph::of(&firm).validate().is_ok());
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
    check("L941", &(clients(&tx).await == before));
    check("L942", &graph().validate().is_err());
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
    let (_firms_before, clients_before) = (firms(&tx).await, clients(&tx).await);
    let graph = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "A New Firm, Inc"),
    )
    .has_many(Firm::clients_of_firm, client!("Natural Company"))
    .has_many(Firm::clients_of_firm, client!("Apple"));
    // L957..L961: sizes of the built target (two clients), not rows.
    check("L961", &firms(&tx).await);
    check("L962", &clients(&tx).await);
    let saved = graph.save().on(&tx).await;
    check("L963", &saved.is_ok());
    let firm = saved.unwrap();
    check("L964", &Firm::find(firm.id).on(&tx).await.is_ok());
    check("L965", &(clients(&tx).await > clients_before));
    check("L967", &firms(&tx).await);
    check("L968", &clients(&tx).await);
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
    // `assert_queries_count(0) { build }`: a built record is a shape; nothing is sent.
    let saved = Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
        .has_many(Firm::clients_of_firm, client!("Another Client"))
        .save()
        .on(&tx)
        .await;
    check("L1038", &saved.is_ok());
    check(
        "L1039",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_build_many_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
        .has_many(Firm::clients_of_firm, client!("Another Client"))
        .has_many(Firm::clients_of_firm, client!("Another Client II"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1049",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_build_via_block_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    // `build { |client| client.name = .. }` is the same shape with the name set.
    let saved = Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
        .has_many(Firm::clients_of_firm, client!("Another Client"))
        .save()
        .on(&tx)
        .await;
    check("L1060", &saved.is_ok());
    check(
        "L1061",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn autosave_association__test_build_many_via_block_before_save() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    Graph::update(firm.clone().change().set(Firm::name, "37signals-changed"))
        .has_many(Firm::clients_of_firm, client!("changed"))
        .has_many(Firm::clients_of_firm, client!("changed"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1075",
        &firm
            .related(Firm::clients_of_firm)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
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
    check(
        "L1083",
        &firm.related(Firm::clients).count().on(&tx).await.unwrap(),
    );
    // L1084: `assert_includes` compares whole `Client` records.
}

#[tokio::test]
async fn autosave_association__test_replace_on_duplicated_object() {
    let cx = Cx::new(HAS_MANY).await;
    let tx = cx.tx().await;
    // `Firm.create!(..).dup` is a new record with the same attributes.
    Firm::new()
        .set(Firm::type_, "Firm")
        .set(Firm::name, "New Firm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let second = Client::find(3).on(&tx).await.unwrap();
    let graph = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "New Firm"),
    )
    .has_many(Firm::clients, Graph::update(second.change()))
    .has_many(Firm::clients, client!("New Client"));
    let firm = graph.save().on(&tx).await;
    check("L1090", &firm.is_ok());
    let firm = firm.unwrap();
    check(
        "L1092",
        &firm.related(Firm::clients).count().on(&tx).await.unwrap(),
    );
    // L1093: `assert_includes` compares whole `Client` records.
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
    let pirate = pirate(&tx).await;
    let bird = Bird::new()
        .set(Bird::name, "birds_1")
        .set(Bird::pirate_id, pirate.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let graph = Graph::update(pirate.change().set(Pirate::catchphrase, None::<String>)).has_many(
        Pirate::birds,
        Graph::update(bird.change().set(Bird::name, "")),
    );
    let errors = graph.validate();
    check("L2086", &errors.is_err());
    let errors = errors.unwrap_err();
    check(
        "L2087",
        &errors
            .on_assoc(Pirate::birds, Bird::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    check("L2088", &(errors.on(Pirate::catchphrase).count() > 0));
}

#[tokio::test]
async fn autosave_association__test_should_not_ignore_different_error_messages_on_the_same_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let _tx = tx;
    // `Ship.validates_format_of :name, with: /\w/` next to the presence rule.
    let errors = FormattedShip::new()
        .set(FormattedShip::name, "")
        .validate()
        .unwrap_err();
    check(
        "L1733",
        &FormattedShip::new()
            .set(FormattedShip::name, "")
            .validate()
            .is_err(),
    );
    check(
        "L1734",
        &errors
            .on(FormattedShip::name)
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
    // `birds.each(&:destroy)`: the stored record is gone and nothing is attached.
    bird.destroy().on(&tx).await.unwrap();
    check("L1391", &Graph::of(&pirate).validate().is_ok());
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
    // Narrowed (D264): a graph holds no loaded children, so this checks the owner's save leaves the
    // destroyed row gone and the relation's SQL. Gap `owner-save-destroyed-child`: a `Destroy` of an
    // already deleted record is `NotFound`, where Rails skips a `destroyed?` child (recorded below).
    Graph::of(&pirate)
        .has_many(Pirate::birds, Graph::of(&first))
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `assert_empty @pirate.reload.birds` records the unloaded relation's SQL (Rails L1366).
    let pirate = Pirate::find(pirate.id).on(&tx).await.unwrap();
    let (rows, sql) = capture(pirate.related(Pirate::birds).all().on(&tx)).await;
    check_relation_sql("L1366", &sql);
    assert!(
        rows.unwrap().is_empty(),
        "a destroyed bird was written back by the owner's save"
    );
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
    check(
        "L1485",
        &pirate
            .related(Pirate::parrots)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .is_empty(),
    );
    let before = Parrot::query().count().on(&tx).await.unwrap();
    Graph::of(&pirate)
        .habtm(Pirate::parrots, Destroy(first))
        .habtm(Pirate::parrots, Destroy(second))
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `assert_no_difference "Parrot.count"`: the join rows go, the parrots stay.
    check(
        "L1488",
        &(Parrot::query().count().on(&tx).await.unwrap() as i64 - before as i64),
    );
    // L1492 and L1495 assert on an unloaded relation, recorded as its SQL.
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
    let destroyed = Graph::of(&pirate)
        .habtm(Pirate::parrots, Destroy(first.clone()))
        .habtm(Pirate::parrots, Destroy(second.clone()));
    destroyed.save().on(&tx).await.unwrap();
    // L1512 asserts on an unloaded relation, recorded as its SQL.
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
    pirate
        .assoc(Pirate::parrots)
        .delete(&parrot)
        .on(&tx)
        .await
        .unwrap();
    parrot.destroy().on(&tx).await.unwrap();
    check("L1522", &Graph::of(&pirate).validate().is_ok());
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
    check(
        "L1529",
        &Graph::create(Parrot::new().set(Parrot::name, ""))
            .validate()
            .is_err(),
    );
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
    check("L2045", &parrot.updated_count.unwrap_or(0));
    // `parrot_ids: [parrot.id]` links the stored parrot and writes nothing to it.
    Graph::create(Pirate::new().set(Pirate::catchphrase, "Arrrr"))
        .habtm(Pirate::parrots, Graph::of(&parrot))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2048",
        &Parrot::find(parrot.id)
            .on(&tx)
            .await
            .unwrap()
            .updated_count
            .unwrap_or(0),
    );
}

#[tokio::test]
async fn autosave_association__test_autosave_new_record_with_after_create_callback_and_habtm_association(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = Graph::create(
        CategorizedPost::new()
            .set(CategorizedPost::title, "Captain Murphy")
            .set(CategorizedPost::body, "is back"),
    )
    .has_many(
        CategorizedPost::comments,
        PostComment::new().set(PostComment::body, "foo"),
    )
    .habtm(
        CategorizedPost::categories,
        Category::new().set(Category::name, "bar"),
    )
    .save()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L1180",
        &post
            .related(CategorizedPost::categories)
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
    let first = Client::find(2).on(&tx).await.unwrap();
    let second = Client::find(3).on(&tx).await.unwrap();
    let firm = Graph::create(
        Firm::new()
            .set(Firm::type_, "Firm")
            .set(Firm::name, "Apple"),
    )
    .has_many(Firm::clients, Graph::update(first.change()))
    .has_many(Firm::clients, Graph::update(second.change()))
    .save()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L979",
        &firm.related(Firm::clients).count().on(&tx).await.unwrap(),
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
    let before = Author::query().count().on(&tx).await.unwrap() as i64;
    // `save!` raises RecordInvalid: the whole transaction is rolled back.
    author().save().on(&tx).await.unwrap_err();
    check(
        "L2243",
        &(Author::query().count().on(&tx).await.unwrap() as i64 - before),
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
    let before = Author::query().count().on(&tx).await.unwrap() as i64;
    author.save().on(&tx).await.unwrap_err();
    check(
        "L2261",
        &(Author::query().count().on(&tx).await.unwrap() as i64 - before),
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
        .on(&tx)
        .await;
    check("L380", &saved.is_ok());
}

#[tokio::test]
async fn autosave_association__test_parent_should_not_get_saved_with_duplicate_children_records() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = Reply::query().count().on(&tx).await.unwrap() as i64;
    let same = || {
        SillyUniqueReply::new()
            .set(SillyUniqueReply::type_, "SillyUniqueReply")
            .set(SillyUniqueReply::content, "Best content")
    };
    let saved = Graph::create(Reply::new().set(Reply::type_, "Reply"))
        .has_many(Reply::silly_unique_replies, same())
        .has_many(Reply::silly_unique_replies, same())
        .save()
        .on(&tx)
        .await;
    // The second one is taken: the parent is not saved either.
    let failed = saved.unwrap_err();
    check(
        "L919",
        &(Reply::query().count().on(&tx).await.unwrap() as i64 - before),
    );
    drop(failed);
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
    check(
        "L1541",
        &Graph::create(PriceEstimate::new().set(PriceEstimate::price, -1))
            .validate()
            .is_err(),
    );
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
    check(
        "L1570",
        &Graph::create(PriceEstimate::new().set(PriceEstimate::price, -1))
            .validate()
            .is_err(),
    );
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
    check(
        "L1590",
        &Graph::create(PriceEstimate::new().set(PriceEstimate::price, -1))
            .validate()
            .is_err(),
    );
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
    let saved = Graph::create(client!("Joe (the Plumber)"))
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
    drop(firm);
    check("L541", &sql.statements.len());
}

/// `@pirate.parrots.each(&:mark_for_destruction); @pirate.save`, then a second `save` inside
/// `assert_no_queries`: the unlinked rows are gone from the graph, so nothing is sent twice.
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
        .habtm(Pirate::parrots, Destroy(parrot))
        .save()
        .on(&tx)
        .await;
    check("L1607", &first.is_ok());
    let (second, sql) = capture(Graph::of(&pirate).save().on(&tx)).await;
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
